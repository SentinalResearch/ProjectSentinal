//! Persisted command queries and structured metric/event publication.

use super::{lock_session, tasks, SessionManager, SessionManagerError};
use protocol::{
    CaptureLevel, Command, DaemonMessage, Event, EventId, EventKind, MachineMetrics, Process,
    Resource, SessionId, SessionMetrics, Timestamp,
};
use store::{RawMetricSample, Store};
use tokio::sync::broadcast;

impl SessionManager {
    /// Return recent persisted command history.
    pub fn history(
        &self,
        session_id: Option<SessionId>,
        limit: u32,
    ) -> Result<Vec<Command>, SessionManagerError> {
        self.store()?.history(session_id, limit).map_err(Into::into)
    }

    /// Search persisted command text through SQLite FTS5.
    pub fn search_commands(
        &self,
        query: &str,
        limit: u32,
    ) -> Result<Vec<Command>, SessionManagerError> {
        self.store()?
            .search_commands(query, limit)
            .map_err(Into::into)
    }

    /// Search this Machine's Sessions, Commands, Events, and `recipes` (5.S).
    pub fn search(
        &self,
        recipes: &[protocol::Recipe],
        request: &crate::search::SearchRequest<'_>,
    ) -> Result<Vec<protocol::search::SearchHit>, SessionManagerError> {
        let now = (self.inner.config.clock)();
        let mut hits = crate::search::search(self.store()?, recipes, request, now)?;
        // 5.S: saved output, only of FULL Sessions the owner opted in, and
        // only unfiltered (output lines have no outcome).
        if request.wants(protocol::search::SearchScope::Output) && request.filters.outcome.is_none()
        {
            let logs = self.inner.config.data_dir.join("sessions");
            for session in self.list()? {
                let opted_in = session.output_search && session.capture == CaptureLevel::Full;
                let recent = request
                    .filters
                    .since
                    .is_none_or(|since| session.updated_at.0 >= since.0);
                if opted_in && recent {
                    let path = logs.join(format!("{}.log.zst", session.id.0));
                    hits.extend(crate::search_output::output_hits(
                        &session,
                        &path,
                        request.query,
                        now,
                    ));
                }
            }
        }
        Ok(crate::search::best_first(hits, request.limit))
    }

    /// Let search read a FULL Session's saved output, or stop (5.S).
    pub fn set_output_search(
        &self,
        session_id: SessionId,
        enabled: bool,
    ) -> Result<protocol::Session, SessionManagerError> {
        let session = self.known_session(session_id)?;
        if session.capture != CaptureLevel::Full {
            return Err(SessionManagerError::OutputUnavailable {
                session_id,
                capture: session.capture,
            });
        }
        self.update_known_session(session_id, |session| session.output_search = enabled)
    }

    /// This manager's current time.
    pub fn now(&self) -> Timestamp {
        (self.inner.config.clock)()
    }

    /// Hide a finished Session and its continuation chain on every device.
    /// Its history stays searchable, and [`Self::restore`] brings it back.
    pub fn dismiss(&self, session_id: SessionId) -> Result<protocol::Session, SessionManagerError> {
        let now = (self.inner.config.clock)();
        self.set_hidden(session_id, Some(now))
    }

    /// Put a Session in a group (`layout-tests/gemma`), or take it out.
    pub fn set_group(
        &self,
        session_id: SessionId,
        group: Option<String>,
    ) -> Result<protocol::Session, SessionManagerError> {
        if let Some(group) = group.as_deref() {
            protocol::session::validate_group(group)?;
        }
        self.update_known_session(session_id, |session| session.group = group)
    }

    /// Show a hidden Session and its continuation chain again.
    pub fn restore(&self, session_id: SessionId) -> Result<protocol::Session, SessionManagerError> {
        self.set_hidden(session_id, None)
    }

    fn set_hidden(
        &self,
        session_id: SessionId,
        at: Option<Timestamp>,
    ) -> Result<protocol::Session, SessionManagerError> {
        let mut requested = self.known_session(session_id)?;
        for session in self.finished_chain(session_id)? {
            // Hiding again keeps the original time.
            if session.dismissed_at.is_some() != at.is_some() {
                let updated =
                    self.update_known_session(session.id, |session| session.dismissed_at = at)?;
                if updated.id == session_id {
                    requested = updated;
                }
            }
        }
        Ok(requested)
    }

    /// Permanently erase a finished Session and its continuation chain: stored
    /// rows and saved output. Returns every erased ID, newest generation first.
    pub fn delete(&self, session_id: SessionId) -> Result<Vec<SessionId>, SessionManagerError> {
        let ids: Vec<SessionId> = self
            .finished_chain(session_id)?
            .iter()
            .rev()
            .map(|session| session.id)
            .collect();
        self.store()?.delete_sessions(&ids)?;
        let log_dir = self.inner.config.data_dir.join("sessions");
        for id in &ids {
            if let Ok(mut sessions) = self.inner.sessions.write() {
                sessions.remove(id);
            }
            let path = log_dir.join(format!("{}.log.zst", id.0));
            let _ = std::fs::remove_file(super::size_log::sizes_path(&path));
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(source) => {
                    return Err(SessionManagerError::File {
                        operation: "delete saved output",
                        path,
                        source,
                    })
                }
            }
            tracing::info!(session = id.0, "Session permanently deleted by the owner");
        }
        Ok(ids)
    }

    /// Every generation of a Session's chain, oldest first; refused while any
    /// of them is still live.
    fn finished_chain(
        &self,
        session_id: SessionId,
    ) -> Result<Vec<protocol::Session>, SessionManagerError> {
        self.known_session(session_id)?;
        let chain = self
            .store()?
            .ordered_lineage(session_id)?
            .into_iter()
            .map(|session| self.known_session(session.id))
            .collect::<Result<Vec<_>, _>>()?;
        match chain.iter().find(|session| !session.state.is_finished()) {
            Some(live) => Err(SessionManagerError::NotDismissable {
                session_id: live.id,
                state: live.state,
            }),
            None => Ok(chain),
        }
    }

    /// Change an owner-facing field of a live or finished Session, persist it,
    /// and tell live viewers.
    fn update_known_session(
        &self,
        session_id: SessionId,
        change: impl FnOnce(&mut protocol::Session),
    ) -> Result<protocol::Session, SessionManagerError> {
        let session = match self.handle(session_id) {
            Ok(handle) => {
                let mut live = lock_session(&handle)?;
                change(&mut live);
                let session = live.clone();
                drop(live);
                let _ = handle.structured.send(DaemonMessage::SessionUpdated {
                    session: session.clone(),
                });
                session
            }
            Err(_) => {
                let mut session = self.known_session(session_id)?;
                change(&mut session);
                session
            }
        };
        self.store()?.update_session(&session)?;
        Ok(session)
    }

    /// Rank completions for a Command line from this Machine's history (5.A).
    pub fn complete(
        &self,
        recipes: &[protocol::Recipe],
        weights: &protocol::complete::CompletionWeights,
        request: &crate::complete::CompleteRequest<'_>,
    ) -> Result<Vec<protocol::complete::Completion>, SessionManagerError> {
        let now = (self.inner.config.clock)();
        crate::complete::complete(self.store()?, recipes, weights, request, now).map_err(Into::into)
    }

    /// Return a bounded persisted Event page.
    pub fn events(
        &self,
        session_id: Option<SessionId>,
        after: Option<EventId>,
        limit: u32,
    ) -> Result<Vec<Event>, SessionManagerError> {
        self.store()?
            .events(session_id, after, limit)
            .map_err(Into::into)
    }

    /// The Command running in each live Session (J1). An adopted process is
    /// one Command, from its own start.
    pub fn running_commands(
        &self,
    ) -> Result<Vec<crate::checkpoints::RunningCommand>, SessionManagerError> {
        let sessions = self
            .inner
            .sessions
            .read()
            .map_err(|_| SessionManagerError::Lock {
                resource: "session map",
                session_id: SessionId(0),
            })?;
        let mut running = Vec::new();
        for handle in sessions.values() {
            let command = handle
                .tracker
                .lock()
                .ok()
                .and_then(|tracker| tracker.current().cloned());
            let session = lock_session(handle)?;
            if session.state.is_finished() {
                continue;
            }
            let training = session.training.is_some();
            let (text, cwd, started_at) = match command {
                Some(command) => (Some(command.text), command.cwd, command.started_at),
                None if session.origin == protocol::SessionOrigin::Adopted => {
                    let Some(started_at) = session.process_started_at else {
                        continue;
                    };
                    (None, session.cwd.clone(), started_at)
                }
                None => continue,
            };
            running.push(crate::checkpoints::RunningCommand {
                session_id: handle.id,
                text,
                cwd,
                started_at,
                training,
            });
        }
        Ok(running)
    }

    /// Return live Session root PIDs for process-tree aggregation.
    pub fn process_roots(&self) -> Result<Vec<(SessionId, u32)>, SessionManagerError> {
        let sessions = self
            .inner
            .sessions
            .read()
            .map_err(|_| SessionManagerError::Lock {
                resource: "session map",
                session_id: SessionId(0),
            })?;
        let mut roots = Vec::new();
        for handle in sessions.values() {
            if let Some(pid) = handle.root_pid {
                if !lock_session(handle)?.state.is_finished() {
                    // An adopted root that exited is sampled through a survivor.
                    let sampled = handle
                        .adopted_tree
                        .lock()
                        .ok()
                        .and_then(|tree| tree.sampling_root)
                        .unwrap_or(pid);
                    roots.push((handle.id, sampled));
                }
            }
        }
        Ok(roots)
    }

    /// Feed one Session process tree into its deterministic Event engine.
    pub fn publish_processes(
        &self,
        session_id: SessionId,
        at: Timestamp,
        processes: Vec<Process>,
    ) -> Result<(), SessionManagerError> {
        let handle = self.handle(session_id)?;
        if lock_session(&handle)?.origin == protocol::SessionOrigin::Adopted {
            self.record_descendants(&handle, &processes)?;
        }
        tasks::apply_observation(
            session_id,
            &handle,
            self.inner.store.as_deref(),
            watcher::Observation {
                at,
                kind: watcher::ObservationKind::ProcessSample(watcher::ProcessObservation {
                    processes,
                }),
            },
        );
        Ok(())
    }

    /// Persist and broadcast current metrics to clients attached to the Session.
    pub fn publish_metrics(&self, metrics: SessionMetrics) -> Result<(), SessionManagerError> {
        let observation = watcher::MetricsObservation {
            cpu_percent: metrics.totals.cpu_percent,
            cpu_machine_percent: None,
            gpu_percent: None,
            ram_percent: None,
            vram_percent: None,
        };
        self.publish_metrics_with_resources(metrics, observation)
    }

    /// Persist metrics and feed complete resource percentages to the Event engine.
    pub fn publish_metrics_with_resources(
        &self,
        metrics: SessionMetrics,
        resources: watcher::MetricsObservation,
    ) -> Result<(), SessionManagerError> {
        let session_id = metrics.session_id;
        let handle = self.handle(session_id)?;
        if let Some(store) = &self.inner.store {
            store.insert_raw_metric(&RawMetricSample {
                session_id: Some(metrics.session_id),
                at: metrics.at,
                cpu_percent: metrics.totals.cpu_percent,
                ram_used_bytes: metrics.totals.rss_bytes,
                ram_total_bytes: 0,
                gpu_percent: None,
                vram_used_bytes: Some(metrics.totals.gpu_mem_bytes),
                vram_total_bytes: None,
            })?;
        }
        let reduced = lock_session(&handle)?.capture != CaptureLevel::Full;
        super::kept::catch_up(&handle, false);
        // A quiet screen still needs looking at: a question draws once, then waits.
        tasks::sample_screen(
            session_id,
            &handle,
            self.inner.store.as_deref(),
            metrics.at,
            0,
        );
        let observation = watcher::Observation {
            at: metrics.at,
            kind: watcher::ObservationKind::MetricsSample(resources),
        };
        let message = DaemonMessage::SessionMetrics { metrics };
        let _ = self.inner.projection_observations.send(message.clone());
        if reduced {
            self.observe_reduced(message.clone());
        }
        let _ = handle.structured.send(message);
        tasks::apply_observation(
            session_id,
            &handle,
            self.inner.store.as_deref(),
            observation,
        );
        Ok(())
    }

    /// Subscribe to Metrics and state changes of reduced-capture Sessions.
    ///
    /// Every WebSocket client receives these without attaching: reading
    /// Metrics is observation, allowed for every capture level.
    pub fn observe(&self) -> broadcast::Receiver<DaemonMessage> {
        self.inner.observations.subscribe()
    }

    /// Subscribe to every local Metrics update for control projection.
    pub fn observe_projection(&self) -> broadcast::Receiver<DaemonMessage> {
        self.inner.projection_observations.subscribe()
    }

    pub(super) fn observe_reduced(&self, message: DaemonMessage) {
        let _ = self.inner.observations.send(message);
    }

    /// Persist machine metrics and broadcast them to every connected client.
    pub fn publish_machine_metrics(
        &self,
        metrics: MachineMetrics,
    ) -> Result<(), SessionManagerError> {
        if let Some(store) = &self.inner.store {
            let has_gpus = !metrics.gpus.is_empty();
            let gpu_percent = metrics
                .gpus
                .iter()
                .map(|gpu| gpu.util_percent)
                .reduce(f32::max);
            store.insert_raw_metric(&RawMetricSample {
                session_id: None,
                at: metrics.at,
                cpu_percent: metrics.cpu_percent,
                ram_used_bytes: metrics.ram_used_bytes,
                ram_total_bytes: metrics.ram_total_bytes,
                gpu_percent,
                vram_used_bytes: has_gpus.then(|| {
                    metrics.gpus.iter().fold(0_u64, |total, gpu| {
                        total.saturating_add(gpu.vram_used_bytes)
                    })
                }),
                vram_total_bytes: has_gpus.then(|| {
                    metrics.gpus.iter().fold(0_u64, |total, gpu| {
                        total.saturating_add(gpu.vram_total_bytes)
                    })
                }),
            })?;
        }
        let message = DaemonMessage::MachineMetrics { metrics };
        let _ = self.inner.projection_observations.send(message.clone());
        let _ = self.inner.observations.send(message);
        Ok(())
    }

    /// Persist and broadcast a debounced high-resource Event.
    pub fn publish_resource_high(
        &self,
        session_id: SessionId,
        resource: Resource,
        percent: f32,
        at: Timestamp,
    ) -> Result<Event, SessionManagerError> {
        let handle = self.handle(session_id)?;
        let session = lock_session(&handle)?.clone();
        let command_id = session.current_command;
        let event = Event {
            id: self.inner.tracker_ids.event(),
            session_id,
            command_id,
            at,
            kind: EventKind::ResourceHigh { resource, percent },
        };
        if let Some(store) = &self.inner.store {
            store.insert_event(&event)?;
        }
        if resource == Resource::Ram {
            super::failures::memory_high(session_id, &handle.failures, percent);
        }
        let _ = handle.events.send(event.clone());
        let message = DaemonMessage::Event {
            event: event.clone(),
        };
        let _ = handle.structured.send(message.clone());
        if session.capture != CaptureLevel::Full {
            self.observe_reduced(message);
        }
        tasks::apply_health_event(
            session_id,
            &handle,
            self.inner.store.as_deref(),
            at,
            &event.kind,
        );
        Ok(event)
    }

    pub(super) fn store(&self) -> Result<&Store, SessionManagerError> {
        self.inner
            .store
            .as_deref()
            .ok_or(SessionManagerError::StoreUnavailable)
    }
}
