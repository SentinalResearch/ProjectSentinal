//! Local structured-state recorder for the durable projection outbox.

use crate::{control::ControlService, link::projection_epoch, session_manager::SessionManager};
use protocol::{
    DaemonMessage, MachineId, MachineMetrics, ProjectedEventSummary, ProjectedMetricScope,
    ProjectedMetrics, ProjectedSession, ProjectionBatch, ProjectionChange, Session, SessionId,
    SessionMetrics, Timestamp,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};
use store::{ProjectionOutboxLimits, Store, StoredSessionChanges};

/// Record Session, Event, and coalescible Metrics summaries outside hot paths.
pub fn spawn_projection_recorder(
    sessions: SessionManager,
    store: Arc<Store>,
    machine_id: MachineId,
    control: Option<ControlService>,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) {
    tokio::spawn(async move {
        let epoch = projection_epoch(&machine_id);
        let mut events = sessions.subscribe_events();
        let mut observations = sessions.observe_projection();
        // Session create/kill/continue have no dedicated broadcast into this
        // recorder (unlike Metrics, which pushes through `observe_projection`);
        // this scan is how they reach the projection outbox at all. A newly
        // created Session must be visible to an owner who never attached to
        // it — including one who never had the browser open — well under a
        // second, not the old 10s, which a real-browser acceptance run
        // (`e2e/session-smoke.spec.ts`) showed left recently created Sessions
        // "missing" for several seconds after creation.
        let mut scan = tokio::time::interval(Duration::from_millis(500));
        // Start from what was last recorded, so a restart records again
        // only the Sessions whose projection changed (X17).
        let mut known_sessions = store
            .worker_projected_sessions(&machine_id, &epoch)
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "cannot read the last projected Sessions; recording all");
                Vec::new()
            })
            .into_iter()
            .map(|session| (session.id, session))
            .collect::<HashMap<_, _>>();
        let mut scanner = SessionScanner::default();
        loop {
            tokio::select! {
                _ = shutdown.changed() => break,
                _ = scan.tick() => {
                    match scanner.scan(&sessions, &store) {
                        Ok(SessionScan { candidates, present }) => {
                            for session_id in removed_sessions(&known_sessions, &present) {
                                known_sessions.remove(&session_id);
                                let removed_at = sessions.now();
                                record(
                                    &store,
                                    &machine_id,
                                    &epoch,
                                    &control,
                                    |cursor| ProjectionChange::SessionTombstone { cursor, session_id, removed_at },
                                    removed_at,
                                );
                            }
                            for session in candidates {
                                let projected = ProjectedSession::from_session(&session);
                                if known_sessions.get(&session.id) != Some(&projected) {
                                    known_sessions.insert(session.id, projected.clone());
                                    record(
                                        &store,
                                        &machine_id,
                                        &epoch,
                                        &control,
                                        |cursor| ProjectionChange::SessionUpsert { cursor, session: projected },
                                        session.updated_at,
                                    );
                                }
                            }
                        }
                        Err(error) => tracing::warn!(%error, "projection Session scan failed"),
                    }
                }
                received = events.recv() => match received {
                    Ok(event) => {
                        let at = event.at;
                        let projected = ProjectedEventSummary::from_event(&event);
                        record(
                            &store,
                            &machine_id,
                            &epoch,
                            &control,
                            |cursor| ProjectionChange::EventAppend { cursor, event: projected },
                            at,
                        );
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                        tracing::warn!(skipped, "projection Event receiver lagged; Session scan continues");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                },
                received = observations.recv() => match received {
                    Ok(DaemonMessage::MachineMetrics { metrics }) => {
                        let at = metrics.at;
                        let projected = project_machine_metrics(&metrics);
                        record(
                            &store,
                            &machine_id,
                            &epoch,
                            &control,
                            |cursor| ProjectionChange::MetricsReplace { cursor, metrics: projected },
                            at,
                        );
                    }
                    Ok(DaemonMessage::SessionMetrics { metrics }) => {
                        let at = metrics.at;
                        let projected = project_session_metrics(&metrics);
                        record(
                            &store,
                            &machine_id,
                            &epoch,
                            &control,
                            |cursor| ProjectionChange::MetricsReplace { cursor, metrics: projected },
                            at,
                        );
                    }
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                        tracing::warn!(skipped, "projection Metrics receiver lagged; latest sample will replace it");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    });
}

/// Sessions the control still knows about that no longer exist here.
fn removed_sessions(
    known: &HashMap<SessionId, ProjectedSession>,
    present: &HashSet<SessionId>,
) -> Vec<SessionId> {
    let mut removed: Vec<_> = known
        .keys()
        .copied()
        .filter(|id| !present.contains(id))
        .collect();
    removed.sort();
    removed
}

/// One look at the Sessions.
struct SessionScan {
    /// Sessions that may have changed since the last look, oldest first.
    candidates: Vec<Session>,
    /// Every Session that exists.
    present: HashSet<SessionId>,
}

/// Keeps the stored Sessions current from the rows the store reports as
/// written, instead of decoding every one twice a second (X17). Live
/// Sessions come from memory and are always looked at.
#[derive(Default)]
struct SessionScanner {
    stored: HashMap<SessionId, Session>,
    live: HashSet<SessionId>,
}

impl SessionScanner {
    fn scan(&mut self, sessions: &SessionManager, store: &Store) -> Result<SessionScan, String> {
        let mut candidates = HashMap::new();
        match store
            .stored_session_changes()
            .map_err(|error| error.to_string())?
        {
            StoredSessionChanges::Everything(all) => {
                self.stored = all
                    .into_iter()
                    .map(|session| (session.id, session))
                    .collect();
                candidates.extend(
                    self.stored
                        .iter()
                        .map(|(id, session)| (*id, session.clone())),
                );
            }
            StoredSessionChanges::Some { changed, removed } => {
                for id in removed {
                    self.stored.remove(&id);
                }
                for session in changed {
                    candidates.insert(session.id, session.clone());
                    self.stored.insert(session.id, session);
                }
            }
        }
        let live = sessions.in_memory().map_err(|error| error.to_string())?;
        let live_ids: HashSet<_> = live.iter().map(|session| session.id).collect();
        // A Session that just left memory is shown as stored again.
        for id in self.live.difference(&live_ids) {
            if let Some(session) = self.stored.get(id) {
                candidates.insert(*id, session.clone());
            }
        }
        let mut present: HashSet<_> = self.stored.keys().copied().collect();
        present.extend(live_ids.iter().copied());
        self.live = live_ids;
        for session in live {
            candidates.insert(session.id, session);
        }
        let mut candidates: Vec<_> = candidates.into_values().collect();
        candidates.sort_by_key(|session| session.id);
        Ok(SessionScan {
            candidates,
            present,
        })
    }
}

fn record(
    store: &Store,
    machine_id: &MachineId,
    epoch: &str,
    control: &Option<ControlService>,
    make: impl FnOnce(u64) -> ProjectionChange,
    at: Timestamp,
) {
    let report = match store.projection_sync_report(machine_id, epoch) {
        Ok(report) => report,
        Err(error) => {
            tracing::warn!(%error, "projection cursor could not be read");
            return;
        }
    };
    let cursor = report.current_cursor.saturating_add(1);
    let change = make(cursor);
    if let Err(error) = store.record_projection_change(
        machine_id,
        epoch,
        &change,
        at,
        ProjectionOutboxLimits::default(),
    ) {
        tracing::warn!(%error, "projection change could not be queued");
        return;
    }
    if let Some(control) = control {
        let batch = ProjectionBatch::Delta {
            schema_version: protocol::PROJECTION_SCHEMA_VERSION,
            machine_id: machine_id.clone(),
            source_epoch: epoch.into(),
            base_cursor: cursor.saturating_sub(1),
            through_cursor: cursor,
            sent_at: at,
            changes: vec![change],
        };
        match control.accept_local_projection(batch) {
            Err(error) => {
                tracing::warn!(message = %error.failure.message, "local control projection update failed");
            }
            Ok(acknowledgement)
                if acknowledgement.status
                    == protocol::ProjectionAcknowledgementStatus::ResyncRequired =>
            {
                tracing::warn!(
                    "the control refused its own projection; it will retry with the next change"
                );
            }
            Ok(_) => {
                if let Err(error) = store.acknowledge_projection_cursor(machine_id, epoch, cursor) {
                    tracing::warn!(%error, "local projection acknowledgement was not persisted");
                }
            }
        }
    }
}

fn project_machine_metrics(metrics: &MachineMetrics) -> ProjectedMetrics {
    let gpu_percent = metrics
        .gpus
        .iter()
        .map(|gpu| gpu.util_percent)
        .reduce(f32::max);
    let vram_used_bytes = (!metrics.gpus.is_empty()).then(|| {
        metrics.gpus.iter().fold(0_u64, |total, gpu| {
            total.saturating_add(gpu.vram_used_bytes)
        })
    });
    let vram_total_bytes = (!metrics.gpus.is_empty()).then(|| {
        metrics.gpus.iter().fold(0_u64, |total, gpu| {
            total.saturating_add(gpu.vram_total_bytes)
        })
    });
    ProjectedMetrics {
        scope: ProjectedMetricScope::Machine,
        session_id: None,
        at: metrics.at,
        cpu_percent: metrics.cpu_percent,
        ram_used_bytes: metrics.ram_used_bytes,
        ram_total_bytes: Some(metrics.ram_total_bytes),
        gpu_percent,
        vram_used_bytes,
        vram_total_bytes,
    }
}

fn project_session_metrics(metrics: &SessionMetrics) -> ProjectedMetrics {
    ProjectedMetrics {
        scope: ProjectedMetricScope::Session,
        session_id: Some(metrics.session_id),
        at: metrics.at,
        cpu_percent: metrics.totals.cpu_percent,
        ram_used_bytes: metrics.totals.rss_bytes,
        ram_total_bytes: None,
        gpu_percent: None,
        vram_used_bytes: Some(metrics.totals.gpu_mem_bytes),
        vram_total_bytes: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::{GpuMetrics, ProcessTotals};

    #[test]
    fn a_session_gone_from_the_list_is_reported_as_removed() {
        let session = |id| {
            protocol::Session::new(
                protocol::SessionId(id),
                MachineId("m".into()),
                "/bin/sh",
                "/",
                Timestamp(1),
            )
        };
        let known: HashMap<_, _> = [session(1), session(2)]
            .iter()
            .map(|s| (s.id, ProjectedSession::from_session(s)))
            .collect();
        let present = |ids: &[u64]| ids.iter().copied().map(SessionId).collect::<HashSet<_>>();
        assert_eq!(
            removed_sessions(&known, &present(&[2, 3])),
            vec![protocol::SessionId(1)]
        );
        assert!(removed_sessions(&HashMap::new(), &present(&[1])).is_empty());
    }

    fn scanner_fixture() -> (SessionManager, Arc<Store>) {
        let data_dir = std::env::temp_dir().join(format!(
            "sentinal-projection-scan-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let store = Arc::new(Store::open_in_memory().unwrap());
        let manager = SessionManager::with_store(
            Arc::new(crate::pty::FakePty::new()),
            crate::session_manager::SessionManagerConfig {
                machine_id: MachineId("m".into()),
                data_dir: data_dir.clone(),
                scrollback_lines: 10,
                clock: Arc::new(|| Timestamp(1_790_000_000_000)),
            },
            crate::audit::AuditLog::new(&data_dir),
            store.clone(),
        )
        .unwrap();
        (manager, store)
    }

    fn stored(id: u64) -> Session {
        let mut session = Session::new(
            SessionId(id),
            MachineId("m".into()),
            "/bin/sh",
            "/",
            Timestamp(1),
        );
        session.state = protocol::SessionState::Completed;
        session
    }

    /// X17: after the first look, a scan decodes and offers only the stored
    /// Sessions that were written, not every one.
    #[test]
    fn a_scan_looks_only_at_stored_sessions_that_were_written() {
        let (manager, store) = scanner_fixture();
        for id in 1..=3 {
            store.insert_session(&stored(id)).unwrap();
        }
        let mut scanner = SessionScanner::default();
        let ids = |scan: &SessionScan| scan.candidates.iter().map(|s| s.id.0).collect::<Vec<_>>();

        let first = scanner.scan(&manager, &store).unwrap();
        assert_eq!(
            ids(&first),
            vec![1, 2, 3],
            "the first look reads everything"
        );

        let quiet = scanner.scan(&manager, &store).unwrap();
        assert!(
            quiet.candidates.is_empty(),
            "nothing written, nothing decoded"
        );
        assert_eq!(quiet.present.len(), 3);

        let mut renamed = stored(2);
        renamed.title = Some("renamed".into());
        store.update_session(&renamed).unwrap();
        let after_write = scanner.scan(&manager, &store).unwrap();
        assert_eq!(ids(&after_write), vec![2]);
        assert_eq!(after_write.candidates[0].title.as_deref(), Some("renamed"));

        store.delete_sessions(&[SessionId(3)]).unwrap();
        let after_delete = scanner.scan(&manager, &store).unwrap();
        assert!(after_delete.candidates.is_empty());
        assert!(!after_delete.present.contains(&SessionId(3)));
        assert_eq!(
            removed_sessions(
                &[1, 2, 3]
                    .map(|id| (SessionId(id), ProjectedSession::from_session(&stored(id))))
                    .into_iter()
                    .collect(),
                &after_delete.present
            ),
            vec![SessionId(3)]
        );
    }

    #[test]
    fn metrics_projection_is_numeric_and_coalescible() {
        let machine = project_machine_metrics(&MachineMetrics {
            at: Timestamp(1),
            cpu_percent: 20.0,
            ram_used_bytes: 4,
            ram_total_bytes: 8,
            gpus: vec![GpuMetrics {
                index: 0,
                util_percent: 96.0,
                vram_used_bytes: 3,
                vram_total_bytes: 4,
                temp_c: Some(60.0),
            }],
        });
        assert_eq!(machine.gpu_percent, Some(96.0));
        assert_eq!(machine.vram_used_bytes, Some(3));

        let session = project_session_metrics(&SessionMetrics {
            session_id: protocol::SessionId(7),
            at: Timestamp(2),
            totals: ProcessTotals {
                cpu_percent: 40.0,
                rss_bytes: 10,
                gpu_mem_bytes: 11,
            },
        });
        assert_eq!(session.ram_total_bytes, None);
        assert_eq!(session.vram_used_bytes, Some(11));
    }
}
