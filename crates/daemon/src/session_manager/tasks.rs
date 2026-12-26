//! Background PTY reader and child-exit tasks.

use super::{Clock, SessionHandle};
use crate::{
    osc::{OscParser, ShellSignal},
    pty::PtyError,
    tracker::TrackerUpdate,
};
use protocol::{DaemonMessage, Event, EventKind, SessionId, SessionState};
use std::{
    io::{Read, Write},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};
use store::Store;

/// Compressed output log that the PTY reader appends to.
pub(super) struct OutputLog {
    /// Log path, for error messages.
    pub(super) path: PathBuf,
    /// Open owner-only log file.
    pub(super) file: std::fs::File,
    /// A keeper-held Session's offsets and checkpoints (T5).
    pub(super) kept: Option<super::kept::Kept>,
}

pub(super) fn spawn_reader(
    session_id: SessionId,
    mut reader: Box<dyn Read + Send>,
    handle: Arc<SessionHandle>,
    log: OutputLog,
    mut osc: OscParser,
    store: Option<Arc<Store>>,
    clock: Clock,
) {
    let OutputLog {
        path: log_path,
        file: log_file,
        kept,
    } = log;
    tokio::task::spawn_blocking(move || {
        // T5: independent zstd frames, so a crash loses at most the open one.
        let encoder = match super::kept::FramedLog::new(log_file) {
            Ok(encoder) => encoder,
            Err(error) => {
                tracing::error!(session = session_id.0, path = %log_path.display(), %error, "failed to start compressed session log");
                return;
            }
        };
        // The sizes the log is drawn at, so a replay can draw at them too.
        let sizes = super::size_log::SizeLog::open(&log_path);
        handle.recording.open(super::recording::Recording {
            encoder,
            budget: super::log_budget::LogBudget::new(super::log_budget::SESSION_LOG_CAP_BYTES),
            sizes,
            kept,
        });
        let mut buffer = [0_u8; 8192];
        // T1.5: viewers and the screen get whole sequences only.
        let mut boundary = super::sequence_boundary::SequenceBoundary::default();
        loop {
            let read = reader.read(&mut buffer);
            // Held while one read is handled, so a resume never falls inside it.
            let mut recording = handle.recording.lock();
            let Some(super::recording::Recording {
                encoder,
                budget,
                sizes,
                kept,
            }) = recording.as_mut()
            else {
                drop(recording);
                // A new shell has this Session now. Programs the old one left
                // running may still print; keep reading so they do not block.
                match read {
                    Ok(count) if count > 0 => continue,
                    _ => return,
                }
            };
            let count = match read {
                Ok(0) => {
                    let mut trailing = boundary.push(&osc.finish());
                    trailing.extend(boundary.finish());
                    if !trailing.is_empty() {
                        note_size(sizes, &handle);
                        match save(encoder, budget, &trailing) {
                            Ok(written) => sizes.wrote(written),
                            Err(error) => {
                                tracing::error!(session = session_id.0, path = %log_path.display(), %error, "failed to append trailing session log");
                            }
                        }
                        // Drawn, then published, by the screen thread (T2.2).
                        handle.screen.feed(trailing.clone());
                        apply_output(session_id, &handle, store.as_deref(), &trailing, clock());
                    }
                    finish_output(session_id, &handle, store.as_deref(), clock());
                    recording.close();
                    return;
                }
                Ok(count) => count,
                Err(error) => {
                    tracing::warn!(session = session_id.0, %error, "failed to read PTY output");
                    recording.close();
                    return;
                }
            };
            if let Some(kept) = kept.as_mut() {
                kept.read(count);
            }
            let parsed = osc.push(&buffer[..count]);
            let bytes = parsed.output.as_slice();
            if bytes.is_empty() {
                if let Some(kept) = kept.as_mut() {
                    kept.settle(encoder, &handle.screen, osc.is_idle(), boundary.is_empty());
                }
                continue;
            }
            note_size(sizes, &handle);
            match save(encoder, budget, bytes) {
                Ok(written) => sizes.wrote(written),
                Err(error) => {
                    crate::self_health::COUNTERS
                        .error(protocol::observability::HealthLabel::ErrorLogWrite);
                    tracing::error!(session = session_id.0, path = %log_path.display(), %error, "failed to append session log");
                }
            }
            // Drawn, then published, by the screen thread (T2.2). Only whole
            // sequences, so a snapshot never falls inside one.
            handle.screen.feed(boundary.push(bytes));
            let mut prompt_ready = false;
            // The Command's last lines often share a read with its end, so its
            // output is recorded in the order it was printed (6.6).
            let mut recorded = 0;
            for (signal, at_byte) in parsed.signals.into_iter().zip(parsed.offsets) {
                super::failures::output(session_id, &handle.failures, &bytes[recorded..at_byte]);
                recorded = at_byte;
                prompt_ready |= signal == ShellSignal::PromptStart;
                let _ = apply_signal(session_id, &handle, store.as_deref(), signal, clock());
            }
            super::failures::output(session_id, &handle.failures, &bytes[recorded..]);
            apply_output(session_id, &handle, store.as_deref(), bytes, clock());
            if prompt_ready {
                type_initial_command(session_id, &handle);
            }
            if let Some(kept) = kept.as_mut() {
                kept.settle(encoder, &handle.screen, osc.is_idle(), boundary.is_empty());
            }
        }
    });
}

/// Type the Watch initial Command at most once, after the first prompt.
fn type_initial_command(session_id: SessionId, handle: &SessionHandle) {
    let pending = match handle.initial_command.lock() {
        Ok(mut pending) => pending.take(),
        Err(_) => {
            tracing::error!(session = session_id.0, "initial command lock poisoned");
            return;
        }
    };
    let Some(line) = pending else {
        return;
    };
    match handle.writer.lock() {
        Ok(mut writer) => {
            if let Err(error) = writer.write_all(&line).and_then(|()| writer.flush()) {
                tracing::error!(session = session_id.0, %error, "failed to type initial command");
            }
        }
        Err(_) => tracing::error!(session = session_id.0, "PTY writer lock poisoned"),
    }
}

/// Apply one signal, persist and broadcast the result, and return it.
pub(super) fn apply_signal(
    session_id: SessionId,
    handle: &SessionHandle,
    store: Option<&Store>,
    signal: crate::osc::ShellSignal,
    at: protocol::Timestamp,
) -> Option<TrackerUpdate> {
    let update = match (handle.tracker.lock(), handle.session.lock()) {
        (Ok(mut tracker), Ok(mut session)) => {
            match tracker.handle(&mut session, signal.clone(), at) {
                Ok(update) => (update, session.clone()),
                Err(error) => {
                    tracing::warn!(session = session_id.0, %error, "failed to apply shell signal");
                    return None;
                }
            }
        }
        _ => {
            tracing::error!(session = session_id.0, "command tracking lock poisoned");
            return None;
        }
    };
    let (mut update, session) = update;
    super::failures::after_signal(handle, store, &signal, session.capture, &mut update);
    publish_tracker_update(session_id, handle, store, &update, session, at);
    Some(update)
}

fn publish_tracker_update(
    session_id: SessionId,
    handle: &SessionHandle,
    store: Option<&Store>,
    update: &TrackerUpdate,
    session: protocol::Session,
    at: protocol::Timestamp,
) {
    if let Some(store) = store {
        let result = if let Some(command) = &update.command {
            if command.finished_at.is_some() {
                store.finish_command(command)
            } else {
                store.insert_command(command)
            }
        } else {
            Ok(())
        }
        .and_then(|()| {
            update
                .event
                .as_ref()
                .map_or(Ok(()), |event| store.insert_event(event))
        })
        .and_then(|()| {
            if update.session_changed {
                store.update_session(&session)
            } else {
                Ok(())
            }
        });
        if let Err(error) = result {
            tracing::error!(session = session_id.0, %error, "failed to persist shell signal");
        }
    }
    let reduced = session.capture != protocol::CaptureLevel::Full;
    if let Some(command) = &update.command {
        let message = DaemonMessage::CommandUpdated {
            command: command.clone(),
        };
        let _ = handle.structured.send(message.clone());
        if reduced {
            let _ = handle.observations.send(message);
        }
    }
    if let Some(event) = &update.event {
        let _ = handle.events.send(event.clone());
        let message = DaemonMessage::Event {
            event: event.clone(),
        };
        let _ = handle.structured.send(message.clone());
        if reduced {
            let _ = handle.observations.send(message);
        }
    }
    if update.session_changed {
        let message = DaemonMessage::SessionUpdated { session };
        let _ = handle.structured.send(message.clone());
        if reduced {
            let _ = handle.observations.send(message);
        }
    }
    if let (Some(command), Some(event)) = (&update.command, &update.event) {
        let kind = match event.kind {
            EventKind::CommandStarted { .. } => {
                Some(watcher::ObservationKind::CommandStarted(command.clone()))
            }
            EventKind::CommandFinished { .. } => {
                Some(watcher::ObservationKind::CommandFinished(command.clone()))
            }
            _ => None,
        };
        if let Some(kind) = kind {
            apply_observation(session_id, handle, store, watcher::Observation { at, kind });
        }
    }
}

pub(super) fn apply_output(
    session_id: SessionId,
    handle: &SessionHandle,
    store: Option<&Store>,
    bytes: &[u8],
    at: protocol::Timestamp,
) {
    let (lines, prompt) = match handle.line_framer.lock() {
        Ok(mut framer) => {
            let lines = framer.push(bytes);
            (lines, framer.new_pending_prompt())
        }
        Err(_) => {
            tracing::error!(session = session_id.0, "watcher line-framer lock poisoned");
            return;
        }
    };
    for line in lines.into_iter().chain(prompt) {
        apply_observation(
            session_id,
            handle,
            store,
            watcher::Observation::output(at, line),
        );
    }
    sample_screen(session_id, handle, store, at, SCREEN_SAMPLE_MS);
}

/// Look at the screen at most this often while a program is printing.
const SCREEN_SAMPLE_MS: i64 = 250;

/// Show the watcher the parsed screen, for a Session whose program is running.
/// A full-screen program's output is not lines; its screen is what a person reads.
pub(super) fn sample_screen(
    session_id: SessionId,
    handle: &SessionHandle,
    store: Option<&Store>,
    at: protocol::Timestamp,
    at_most_every_ms: i64,
) {
    use std::sync::atomic::Ordering;
    let running = match handle.session.lock() {
        Ok(session) => session.capture == protocol::CaptureLevel::Full && session.state.is_busy(),
        Err(_) => false,
    };
    let last = handle.screen_sampled_at.load(Ordering::Relaxed);
    if !running || at.0.saturating_sub(last) < at_most_every_ms {
        return;
    }
    handle.screen_sampled_at.store(at.0, Ordering::Relaxed);
    let Some(screen) = handle.screen.rows() else {
        return;
    };
    let sample = watcher::Observation::screen(at, screen.rows, screen.alternate);
    apply_observation(session_id, handle, store, sample);
}

pub(super) fn finish_output(
    session_id: SessionId,
    handle: &SessionHandle,
    store: Option<&Store>,
    at: protocol::Timestamp,
) {
    let line = match handle.line_framer.lock() {
        Ok(mut framer) => framer.finish(),
        Err(_) => {
            tracing::error!(session = session_id.0, "watcher line-framer lock poisoned");
            return;
        }
    };
    if let Some(line) = line {
        apply_observation(
            session_id,
            handle,
            store,
            watcher::Observation::output(at, line),
        );
    }
}

/// The state a prompt (or its end) moves a Session to, if any.
pub(super) fn prompt_transition(
    state: protocol::SessionState,
    waiting: bool,
) -> Option<protocol::SessionState> {
    use protocol::SessionState::{Running, Waiting};
    match (state, waiting) {
        (Running, true) => Some(Waiting),
        (Waiting, false) => Some(Running),
        _ => None,
    }
}

/// Earlier successful runs used for "usually takes".
const HISTORY_RUNS: u32 = 7;

pub(super) fn apply_observation(
    session_id: SessionId,
    handle: &SessionHandle,
    store: Option<&Store>,
    observation: watcher::Observation,
) {
    super::agent_state::flush_due(handle, observation.at);
    // B1: how long this command usually takes, for a Command with no counts.
    let history = match (&observation.kind, store) {
        (watcher::ObservationKind::CommandStarted(command), Some(store)) => store
            .typical_durations(&command.text, &command.cwd, HISTORY_RUNS)
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let update = match handle.watcher.lock() {
        Ok(mut engine) => match guarded(session_id, &mut engine, |engine| {
            let update = engine.observe(&observation);
            if !history.is_empty() {
                engine.set_history(&history);
            }
            update
        }) {
            Some(update) => update,
            None => return,
        },
        Err(_) => {
            tracing::error!(session = session_id.0, "watcher engine lock poisoned");
            return;
        }
    };
    let training = match &update.adapter_state {
        Some(watcher::AdapterState::Training(state)) => state.summary(),
        _ => None,
    };
    // 6.1: the AI coding agent running here, gone once its Command ends.
    let coding_agent = match &update.adapter_state {
        Some(watcher::AdapterState::AgentCli(state)) => state.summary.clone().map(Box::new),
        _ => None,
    };
    let (session, command_id, session_changed, reduced) = match handle.session.lock() {
        Ok(mut session) => {
            let mut session_changed = session.health.as_ref() != Some(&update.health);
            if session_changed {
                session.health = Some(update.health);
            }
            // 6.1: a prompt makes a running Session WAITING; work resumes it.
            if let Some(target) = prompt_transition(session.state, update.waiting) {
                match session.transition(target, observation.at) {
                    Ok(()) => session_changed = true,
                    Err(error) => {
                        tracing::warn!(session = session_id.0, %error, "prompt state change refused")
                    }
                }
            }
            // Keep the last summary once the run stops printing training numbers.
            if training.is_some() && session.training != training {
                session.training = training;
                session_changed = true;
            }
            if session.coding_agent != coding_agent {
                session.coding_agent = coding_agent;
                session_changed = true;
            }
            // Rounded in the watcher, so this changes only every few seconds.
            let estimate = update.estimate.map(Box::new);
            if session.estimate != estimate {
                session.estimate = estimate;
                session_changed = true;
            }
            (
                session.clone(),
                session.current_command,
                session_changed,
                session.capture != protocol::CaptureLevel::Full,
            )
        }
        Err(_) => {
            tracing::error!(
                session = session_id.0,
                "Session lock poisoned during watcher update"
            );
            return;
        }
    };
    // 6.5: a `::sentinal task` / `state` line takes the same in-memory path
    // as `sentinal agent-state`; it is the Session's own output, so no caller
    // check, but only live FULL Sessions take it.
    if let Some(line) = update.agent_line {
        if !reduced && !session.state.is_finished() {
            let report = super::agent_state::AgentReport {
                status: line.status,
                detail: None,
                task: line.task,
                step: line.step,
                steps: line.steps,
                eta_secs: line.eta_secs,
            };
            if let Err(error) = super::agent_state::submit(handle, None, report, observation.at) {
                tracing::debug!(session = session_id.0, %error, "agent line ignored");
            }
        }
    }
    let events = update
        .events
        .into_iter()
        .map(|kind| Event {
            id: handle.watcher_ids.event(),
            session_id,
            command_id,
            at: observation.at,
            kind,
        })
        .collect::<Vec<_>>();
    // T3.4: the question a menu answer must still be on.
    if let Ok(mut asked) = handle.asked.lock() {
        if !update.waiting {
            *asked = None;
        }
        for event in &events {
            if let EventKind::WaitingForInput {
                prompt, options, ..
            } = &event.kind
            {
                *asked = Some(super::answer::Asked {
                    event_id: event.id,
                    prompt: prompt.clone(),
                    options: options.clone(),
                });
            }
        }
    }
    if let Some(store) = store {
        for event in &events {
            if let Err(error) = store.insert_event(event) {
                tracing::error!(session = session_id.0, %error, "failed to persist watcher Event");
            }
        }
        if session_changed {
            if let Err(error) = store.update_session(&session) {
                tracing::error!(session = session_id.0, %error, "failed to persist Session Health and training");
            }
        }
    }
    for event in events {
        let _ = handle.events.send(event.clone());
        let message = DaemonMessage::Event { event };
        let _ = handle.structured.send(message.clone());
        if reduced {
            let _ = handle.observations.send(message);
        }
    }
    if session_changed {
        let message = DaemonMessage::SessionUpdated { session };
        let _ = handle.structured.send(message.clone());
        if reduced {
            let _ = handle.observations.send(message);
        }
    }
}

/// Run the watcher, surviving a panic in it (T0.3): the PTY reader must keep
/// reading whatever one bad line does to an adapter. The engine is started
/// over with the same settings, the observation is dropped, and the first
/// panic for this Session is logged.
fn guarded<T>(
    session_id: SessionId,
    engine: &mut watcher::EventEngine,
    run: impl FnOnce(&mut watcher::EventEngine) -> T,
) -> Option<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(engine))) {
        Ok(value) => Some(value),
        Err(_) => {
            if engine.restarts() == 0 {
                tracing::error!(
                    session = session_id.0,
                    "watcher panicked; started it over and kept reading the terminal"
                );
            }
            *engine = engine.restarted();
            None
        }
    }
}

pub(super) fn apply_health_event(
    session_id: SessionId,
    handle: &SessionHandle,
    store: Option<&Store>,
    at: protocol::Timestamp,
    event: &EventKind,
) {
    let health = match handle.watcher.lock() {
        Ok(mut engine) => match guarded(session_id, &mut engine, |engine| {
            engine.observe_existing_event(at, event)
        }) {
            Some(health) => health,
            None => return,
        },
        Err(_) => {
            tracing::error!(session = session_id.0, "watcher engine lock poisoned");
            return;
        }
    };
    let (session, changed, reduced) = match handle.session.lock() {
        Ok(mut session) => {
            let changed = session.health.as_ref() != Some(&health);
            if changed {
                session.health = Some(health);
            }
            (
                session.clone(),
                changed,
                session.capture != protocol::CaptureLevel::Full,
            )
        }
        Err(_) => {
            tracing::error!(
                session = session_id.0,
                "Session lock poisoned during Health update"
            );
            return;
        }
    };
    if !changed {
        return;
    }
    if let Some(store) = store {
        if let Err(error) = store.update_session(&session) {
            tracing::error!(session = session_id.0, %error, "failed to persist Session Health and training");
        }
    }
    let message = DaemonMessage::SessionUpdated { session };
    let _ = handle.structured.send(message.clone());
    if reduced {
        let _ = handle.observations.send(message);
    }
}

pub(super) fn spawn_exit_monitor(
    session_id: SessionId,
    handle: Arc<SessionHandle>,
    try_wait: Arc<dyn Fn() -> Result<Option<i32>, PtyError> + Send + Sync>,
    clock: Clock,
    store: Option<Arc<Store>>,
) {
    tokio::spawn(async move {
        // Set however this ends: a resume waits until the old shell's last
        // word about the Session is stored.
        let _settled = super::recording::Settle(handle.clone());
        loop {
            match try_wait() {
                Ok(Some(code)) => {
                    handle
                        .pty_closed
                        .store(true, std::sync::atomic::Ordering::SeqCst);
                    let at = clock();
                    let tracker_update = match (handle.tracker.lock(), handle.session.lock()) {
                        (Ok(mut tracker), Ok(mut session)) => Some(
                            tracker
                                .finish_on_shell_exit(&mut session, code, at)
                                .map(|update| (update, session.clone())),
                        ),
                        _ => {
                            tracing::error!(
                                session = session_id.0,
                                "command tracking lock poisoned during child exit"
                            );
                            None
                        }
                    };
                    match tracker_update {
                        Some(Ok((update, session))) => publish_tracker_update(
                            session_id,
                            &handle,
                            store.as_deref(),
                            &update,
                            session,
                            at,
                        ),
                        Some(Err(error)) => {
                            tracing::warn!(session = session_id.0, %error, "failed to reconcile current Command on child exit");
                        }
                        None => {}
                    }
                    let target = if code == 0 {
                        SessionState::Completed
                    } else {
                        SessionState::Failed
                    };
                    match handle.session.lock() {
                        Ok(mut session) if !session.state.is_finished() => {
                            session.exit_code = Some(code);
                            if let Err(error) = session.transition(target, at) {
                                tracing::error!(session = session_id.0, %error, "failed to record child exit");
                            } else {
                                if let Some(store) = &store {
                                    if let Err(error) = store.update_session(&session) {
                                        tracing::error!(session = session_id.0, %error, "failed to persist child exit");
                                    }
                                    // T5: the keeper ends once it has handed over the exit.
                                    let _ = store.delete_keeper(session_id);
                                }
                                // Attached clients stop waiting once the shell is gone.
                                let _ = handle.structured.send(DaemonMessage::SessionUpdated {
                                    session: session.clone(),
                                });
                            }
                        }
                        Ok(_) => {}
                        Err(_) => tracing::error!(session = session_id.0, "session lock poisoned"),
                    }
                    return;
                }
                Ok(None) => tokio::time::sleep(Duration::from_millis(10)).await,
                Err(PtyError::KeeperLost(_)) => {
                    // T5: the shell lost its terminal with the keeper (the
                    // PTY closing hangs it up); the Session cannot go on.
                    handle
                        .pty_closed
                        .store(true, std::sync::atomic::Ordering::SeqCst);
                    interrupt(
                        session_id,
                        &handle,
                        store.as_deref(),
                        clock(),
                        KEEPER_EXITED,
                    );
                    return;
                }
                Err(error) => {
                    tracing::error!(session = session_id.0, %error, "failed to poll child");
                    return;
                }
            }
        }
    });
}

/// Save `bytes` within this Session's log budget (F9).
/// Append `bytes` within the budget; returns how many bytes the log gained.
fn save(
    encoder: &mut impl std::io::Write,
    budget: &mut super::log_budget::LogBudget,
    bytes: &[u8],
) -> std::io::Result<usize> {
    use super::log_budget::{Admit, CAP_MARKER};
    let written = match budget.admit(bytes.len()) {
        Admit::Write => {
            encoder.write_all(bytes)?;
            bytes.len()
        }
        Admit::Marker => {
            tracing::warn!("a Session reached its saved-output limit; live output continues");
            encoder.write_all(CAP_MARKER)?;
            CAP_MARKER.len()
        }
        Admit::Skip => return Ok(0),
    };
    encoder.flush()?;
    Ok(written)
}

/// Record the Session's current size before more output reaches the log.
fn note_size(sizes: &mut super::size_log::SizeLog, handle: &SessionHandle) {
    let size = *handle.size.borrow();
    sizes.note(size.cols, size.rows);
}

/// Why a keeper-held Session ended without its shell ending (T5, §8).
pub(super) const KEEPER_EXITED: &str =
    "Stopped: the process holding this terminal ended unexpectedly.";

/// Mark a live Session interrupted with `reason`, persist it, tell viewers.
pub(super) fn interrupt(
    session_id: SessionId,
    handle: &SessionHandle,
    store: Option<&Store>,
    at: protocol::Timestamp,
    reason: &str,
) {
    let session = match handle.session.lock() {
        Ok(mut session) if !session.state.is_finished() => {
            if let Err(error) = session.transition(SessionState::Interrupted, at) {
                tracing::error!(session = session_id.0, %error, "could not mark the Session interrupted");
                return;
            }
            session.clone()
        }
        _ => return,
    };
    let event = Event {
        id: handle.watcher_ids.event(),
        session_id,
        command_id: session.current_command,
        at,
        kind: EventKind::WarningDetected {
            message: reason.to_string(),
        },
    };
    if let Some(store) = store {
        if let Err(error) = store.update_session(&session) {
            tracing::error!(session = session_id.0, %error, "failed to persist an interruption");
        }
        if let Err(error) = store.insert_event(&event) {
            tracing::error!(session = session_id.0, %error, "failed to persist an interruption Event");
        }
        let _ = store.delete_keeper(session_id);
    }
    let _ = handle.events.send(event.clone());
    let _ = handle.structured.send(DaemonMessage::Event { event });
    let _ = handle
        .structured
        .send(DaemonMessage::SessionUpdated { session });
}

#[cfg(test)]
mod prompt_state_tests {
    use super::{guarded, prompt_transition};
    use protocol::{
        SessionId,
        SessionState::{self, *},
    };

    #[test]
    fn only_running_and_waiting_swap_on_prompts() {
        assert_eq!(prompt_transition(Running, true), Some(Waiting));
        assert_eq!(prompt_transition(Waiting, false), Some(Running));
        for state in SessionState::ALL {
            if !matches!(state, Running | Waiting) {
                assert_eq!(prompt_transition(state, true), None, "{state:?}");
                assert_eq!(prompt_transition(state, false), None, "{state:?}");
            }
        }
        assert_eq!(prompt_transition(Running, false), None);
        assert_eq!(prompt_transition(Waiting, true), None);
    }

    #[test]
    fn a_watcher_panic_starts_the_engine_over_instead_of_ending_the_reader() {
        let mut engine = watcher::EventEngine::new(None, Vec::new());
        let failed: Option<()> = guarded(SessionId(3), &mut engine, |_| panic!("bad line"));
        assert_eq!(failed, None);
        assert_eq!(engine.restarts(), 1);

        let next = guarded(SessionId(3), &mut engine, |engine| {
            engine.observe(&watcher::Observation {
                at: protocol::Timestamp(1),
                kind: watcher::ObservationKind::OutputLine("still reading".into()),
            })
        });
        assert!(
            next.is_some(),
            "the next line is watched by the fresh engine"
        );
    }
}
