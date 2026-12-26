//! Why a Command failed: fixed rules over its last output lines (6.6).
//!
//! The output is untrusted. It is only matched and copied, never followed, and
//! no answer is better than a wrong one (`docs/EXPLAIN_FAILURES_DESIGN.md`).

use crate::{failure_rules as rules, redact::redact_secrets, LineFramer};
use protocol::{CommandFailure, FailureReason, FailureSource};
use std::collections::VecDeque;

/// Output lines kept while a Command runs.
pub const MAX_LINES: usize = 80;
/// Longest kept line, in characters.
pub const MAX_LINE_CHARS: usize = 300;
/// Early lines that look like errors, kept after they left the last lines.
const MAX_EARLY: usize = 5;
/// Longest kept line in bytes before it is cut to [`MAX_LINE_CHARS`].
const MAX_LINE_BYTES: usize = MAX_LINE_CHARS * 4;

/// The last output lines of the running Command, in memory only.
pub struct FailureRecorder {
    framer: LineFramer,
    lines: VecDeque<String>,
    /// The first compiler error, once it left `lines` in a long build.
    first_error: Option<String>,
    /// The first lines that look like any error, once they left `lines`. Not
    /// for the rules: only for the local model and saved answers.
    early: Vec<String>,
    /// A full-screen program had the terminal, so its output is not lines.
    full_screen: bool,
    /// Memory in use when it last ran high, 0 to 100.
    memory_percent: Option<u8>,
    recording: bool,
}

impl Default for FailureRecorder {
    fn default() -> Self {
        FailureRecorder {
            framer: LineFramer::new(MAX_LINE_BYTES),
            lines: VecDeque::new(),
            first_error: None,
            early: Vec::new(),
            full_screen: false,
            memory_percent: None,
            recording: false,
        }
    }
}

impl FailureRecorder {
    /// Forget the last Command and record the one that starts now.
    pub fn start(&mut self) {
        *self = FailureRecorder {
            recording: true,
            ..FailureRecorder::default()
        };
    }

    /// Take terminal output of the running Command.
    pub fn output(&mut self, bytes: &[u8]) {
        if !self.recording {
            return;
        }
        if has_alternate_screen(bytes) {
            self.full_screen = true;
        }
        for line in self.framer.push(bytes) {
            self.keep(&line);
        }
    }

    /// The Machine's memory runs high.
    pub fn memory_high(&mut self, percent: f32) {
        if self.recording && percent.is_finite() {
            // In range, so the cast keeps the value.
            self.memory_percent = Some(percent.clamp(0.0, 100.0).round() as u8);
        }
    }

    /// Stop recording and say why the Command failed. `None` when there is
    /// nothing to explain: it succeeded, or a person stopped it.
    pub fn finish(&mut self, command: &str, exit_code: i32) -> Option<CommandFailure> {
        if let Some(line) = self.framer.finish() {
            self.keep(&line);
        }
        self.recording = false;
        let lines = self.kept_lines();
        let shown: &[String] = if self.full_screen { &[] } else { &lines };
        let mut failure = explain(command, exit_code, shown)?;
        if self.full_screen && failure.reason == FailureReason::Unknown {
            return None;
        }
        if failure.reason == FailureReason::Killed {
            failure.memory_percent = self.memory_percent;
        }
        Some(failure)
    }

    /// Early lines that look like errors, then the last lines, oldest first,
    /// secrets hidden.
    pub fn saved_lines(&self) -> Vec<String> {
        let first = self.first_error.iter();
        self.early
            .iter()
            .chain(first.filter(|line| !self.early.contains(line)))
            .chain(self.lines.iter())
            .map(|line| redact_secrets(line))
            .collect()
    }

    fn kept_lines(&self) -> Vec<String> {
        self.first_error
            .iter()
            .chain(self.lines.iter())
            .cloned()
            .collect()
    }

    fn keep(&mut self, line: &str) {
        let line: String = line
            .trim_end()
            .chars()
            .filter(|character| *character == '\t' || !character.is_control())
            .take(MAX_LINE_CHARS)
            .collect();
        if line.trim().is_empty() {
            return;
        }
        self.lines.push_back(line);
        if self.lines.len() > MAX_LINES {
            if let Some(gone) = self.lines.pop_front() {
                if self.first_error.is_none() && rules::is_compiler_error(&gone) {
                    self.first_error = Some(gone.clone());
                }
                if self.early.len() < MAX_EARLY && rules::may_be_an_error(&gone) {
                    self.early.push(gone);
                }
            }
        }
    }
}

/// Whether this exit code is a failure at all: not success, not a person's
/// Ctrl-C, and not an answer such as `grep` finding nothing.
pub fn worth_explaining(command: &str, exit_code: i32) -> bool {
    exit_code != 0
        && !rules::ended_by_a_person(exit_code)
        && !rules::answers_with_its_exit_code(command, exit_code)
}

/// Why `command` failed, from its exit code and last output lines. `None`
/// when a non-zero code is not a failure worth explaining.
pub fn explain(command: &str, exit_code: i32, lines: &[String]) -> Option<CommandFailure> {
    if exit_code == 0 || rules::ended_by_a_person(exit_code) {
        return None;
    }
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let (reason, proof) = rules::find(command, exit_code, &lines);
    if reason == FailureReason::Unknown && rules::answers_with_its_exit_code(command, exit_code) {
        return None;
    }
    Some(CommandFailure {
        reason,
        source: FailureSource::Rule,
        proof: proof
            .and_then(|index| lines.get(index))
            .map(|line| redact_secrets(line.trim())),
        memory_percent: None,
        changed: Vec::new(),
    })
}

/// The sequence with which a full-screen program takes the terminal.
fn has_alternate_screen(bytes: &[u8]) -> bool {
    bytes.contains(&0x1b)
        && [&b"\x1b[?1049h"[..], b"\x1b[?47h", b"\x1b[?1047h"]
            .iter()
            .any(|wanted| bytes.windows(wanted.len()).any(|window| window == *wanted))
}
