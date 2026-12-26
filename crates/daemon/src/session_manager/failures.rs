//! Why a Command failed (6.6): kept lines, what changed, and the owner's answer.

use super::{SessionHandle, SessionManager, SessionManagerError};
use crate::{osc::ShellSignal, private_fs, tracker::TrackerUpdate};
use protocol::{
    CaptureLevel, Command, CommandFailure, CommandId, EventKind, FailureReason, FailureSource,
    SessionId,
};
use serde::Serialize;
use std::sync::Mutex;
use store::Store;

/// Successful Commands in the same folder that are compared.
const COMPARED: u32 = 200;
/// The owner's answers, in the data directory.
const ANSWERS_FILE: &str = "failure-answers.jsonl";
/// Largest the answers file grows before it is rotated once.
const ANSWERS_MAX_BYTES: u64 = 8 * 1024 * 1024;

/// What one Session remembers for explaining its failures, in memory only.
#[derive(Default)]
pub(super) struct Failures {
    recorder: watcher::FailureRecorder,
    /// The newest explained failure's lines, until the next one, for an answer.
    last: Option<(CommandId, Vec<String>)>,
}

/// One saved answer. Text comes from the terminal and is only data.
#[derive(Serialize)]
struct Answer<'a> {
    at: i64,
    command: String,
    exit_code: Option<i32>,
    /// Empty when the output was no longer kept.
    lines: Vec<String>,
    reason: FailureReason,
    proof: Option<&'a str>,
    right: bool,
}

/// Take output of the running Command.
pub(super) fn output(session_id: SessionId, failures: &Mutex<Failures>, bytes: &[u8]) {
    with(session_id, failures, |failures| {
        failures.recorder.output(bytes)
    });
}

/// Memory runs high; a kill that follows can say so.
pub(super) fn memory_high(session_id: SessionId, failures: &Mutex<Failures>, percent: f32) {
    with(session_id, failures, |failures| {
        failures.recorder.memory_high(percent)
    });
}

/// Record from now on: a Command that was already running (T5).
pub(super) fn start(session_id: SessionId, failures: &Mutex<Failures>) {
    with(session_id, failures, |failures| failures.recorder.start());
}

/// A shell signal was applied: start recording, or explain what just failed.
/// Runs before the update is stored and sent.
pub(super) fn after_signal(
    handle: &SessionHandle,
    store: Option<&Store>,
    signal: &ShellSignal,
    capture: CaptureLevel,
    update: &mut TrackerUpdate,
) {
    match signal {
        ShellSignal::CommandStart if update.command.is_some() => {
            start(handle.id, &handle.failures);
        }
        ShellSignal::CommandEnd(_) => {
            if let Some(command) = update.command.as_mut() {
                explain(handle, store, capture, command);
                if let Some(event) = update.event.as_mut() {
                    name_reason(&mut event.kind, command);
                }
            }
        }
        _ => {}
    }
}

/// Fill in `command.failure` for a Command that ended with an error.
pub(super) fn explain(
    handle: &SessionHandle,
    store: Option<&Store>,
    capture: CaptureLevel,
    command: &mut Command,
) {
    let Some(exit_code) = command.exit_code else {
        return;
    };
    let sees_output = capture == CaptureLevel::Full;
    let found = with(handle.id, &handle.failures, |failures| {
        // Always, so that recording stops with the Command.
        let found = failures.recorder.finish(&command.text, exit_code);
        if found.is_some() && sees_output {
            failures.last = Some((command.id, failures.recorder.saved_lines()));
        }
        found
    })
    .flatten()
    // Nothing is explained where Sentinal cannot see the output.
    .filter(|_| sees_output);
    if !watcher::failure::worth_explaining(&command.text, exit_code) {
        return;
    }
    let changed = store
        .and_then(|store| {
            store
                .successes_in(&command.cwd, command.id, COMPARED)
                .map_err(|error| {
                    tracing::warn!(session = handle.id.0, %error, "failed to look up earlier Commands");
                })
                .ok()
        })
        .map(|earlier| watcher::changed::changed(&command.text, &earlier))
        .unwrap_or_default();
    command.failure = match found {
        Some(failure) => Some(CommandFailure { changed, ..failure }),
        None if !changed.is_empty() => Some(CommandFailure {
            reason: FailureReason::Unknown,
            source: FailureSource::Rule,
            proof: None,
            memory_percent: None,
            changed,
        }),
        None => None,
    };
}

/// Put the reason, never the output, on the Command's last Event.
pub(super) fn name_reason(kind: &mut EventKind, command: &Command) {
    if let EventKind::CommandFinished { reason, .. } = kind {
        *reason = command
            .failure
            .as_ref()
            .map(|failure| failure.reason)
            .filter(|reason| *reason != FailureReason::Unknown);
    }
}

fn with<T>(
    session_id: SessionId,
    failures: &Mutex<Failures>,
    run: impl FnOnce(&mut Failures) -> T,
) -> Option<T> {
    match failures.lock() {
        Ok(mut failures) => Some(run(&mut failures)),
        Err(_) => {
            tracing::error!(session = session_id.0, "failure recorder lock poisoned");
            None
        }
    }
}

impl SessionManager {
    /// Save the owner's answer to "Was this right?" with the failure's last
    /// lines, secrets hidden, to an owner-only file on this Machine.
    pub fn rate_failure(
        &self,
        command_id: CommandId,
        right: bool,
    ) -> Result<(), SessionManagerError> {
        let command = self
            .store()?
            .command(command_id)?
            .ok_or(SessionManagerError::NoFailure(command_id))?;
        let failure = command
            .failure
            .as_ref()
            .ok_or(SessionManagerError::NoFailure(command_id))?;
        let lines = self
            .handle(command.session_id)
            .ok()
            .and_then(|handle| {
                with(handle.id, &handle.failures, |failures| {
                    failures
                        .last
                        .as_ref()
                        .filter(|(id, _)| *id == command_id)
                        .map(|(_, lines)| lines.clone())
                })
                .flatten()
            })
            .unwrap_or_default();
        let answer = Answer {
            at: self.now().0,
            command: watcher::redact::redact_secrets(&command.text),
            exit_code: command.exit_code,
            lines,
            reason: failure.reason,
            proof: failure.proof.as_deref(),
            right,
        };
        let path = self.inner.config.data_dir.join(ANSWERS_FILE);
        serde_json::to_vec(&answer)
            .map_err(std::io::Error::other)
            .and_then(|mut line| {
                line.push(b'\n');
                private_fs::append_bounded(&path, &line, ANSWERS_MAX_BYTES, 1)
            })
            .map_err(|source| SessionManagerError::File {
                operation: "save the answer to",
                path,
                source,
            })
    }
}
