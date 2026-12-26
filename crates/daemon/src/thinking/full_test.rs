//! The full test: every labelled failure of `eval/assistant`, asked one after
//! another. Only its numbers are kept, never a question or an answer.

use super::{program, save, Thinking, ThinkingError};
use protocol::{
    CommandId, ModelEngine, ModelTestProgress, ModelTestResult, Timestamp, UnexplainedFailure,
};
use std::path::Path;

const RESULTS_FILE: &str = "model-tests.json";
/// Results kept; the oldest gives way.
const MAX_RESULTS: usize = 30;
/// Above the numbers of the owner's own test questions.
pub(super) const FIRST: u64 = (1 << 62) + (1 << 61);
/// Measured with these since round 4, and never trained on (`eval/README.md`).
const FILES: [&str; 3] = [
    include_str!("../../../../eval/assistant/real_failures.jsonl"),
    include_str!("../../../../eval/assistant/fresh_failures.jsonl"),
    include_str!("../../../../eval/assistant/nocause_failures.jsonl"),
];

struct Case {
    command: String,
    exit_code: i32,
    lines: Vec<String>,
    /// The lines that show the cause, from 1; empty when none does.
    right: Vec<u32>,
}

#[derive(serde::Deserialize)]
struct Labelled {
    user: String,
    accept: Vec<u32>,
}

/// A question is worded as in training: `question` in `crates/cli/src/think_model.rs`.
fn case(line: &str) -> Option<Case> {
    let Labelled { user, accept } = serde_json::from_str(line).ok()?;
    let (head, output) = user.split_once("\nOutput:\n")?;
    let (command, exit_code) = head
        .strip_prefix("Command: ")?
        .rsplit_once("\nExit code: ")?;
    let lines = output
        .split('\n')
        .map(|line| Some(line.split_once(": ")?.1.to_owned()))
        .collect::<Option<_>>()?;
    Some(Case {
        command: command.to_owned(),
        exit_code: exit_code.parse().ok()?,
        lines,
        right: accept,
    })
}

/// Every case with output; without any, Sentinal never asks the model.
fn cases() -> Vec<Case> {
    FILES
        .iter()
        .flat_map(|file| file.lines())
        .filter_map(case)
        .collect()
}

pub(super) struct FullTest {
    /// The number of its first question; no other test has it.
    first: u64,
    cases: Vec<Case>,
    /// A question is with the model.
    asking: bool,
    took: Vec<u64>,
    result: ModelTestResult,
}

impl FullTest {
    fn new(model: String, engine: ModelEngine, first: u64) -> Self {
        let cases = cases();
        FullTest {
            result: ModelTestResult {
                at: Timestamp(0),
                model,
                engine,
                release: crate::DAEMON_VERSION.into(),
                total: count(cases.len()),
                right: 0,
                wrong_line: 0,
                made_up: 0,
                missed: 0,
                failed: 0,
                typical_ms: None,
                slowest_ms: None,
                load_ms: None,
                memory_bytes: None,
            },
            first,
            cases,
            asking: false,
            took: Vec::new(),
        }
    }

    pub(super) fn is_asking(&self) -> bool {
        self.asking
    }

    fn done(&self) -> u32 {
        let r = &self.result;
        r.right + r.wrong_line + r.made_up + r.missed + r.failed
    }

    pub(super) fn progress(&self) -> ModelTestProgress {
        ModelTestProgress {
            done: self.done(),
            total: self.result.total,
        }
    }

    /// The next question; the same one until it is answered.
    pub(super) fn next(&mut self) -> Option<UnexplainedFailure> {
        let done = self.done();
        let case = self.cases.get(usize::try_from(done).ok()?)?;
        self.asking = true;
        Some(UnexplainedFailure {
            command_id: CommandId(self.first + u64::from(done)),
            command: case.command.clone(),
            exit_code: case.exit_code,
            lines: case.lines.clone(),
        })
    }

    fn answer(&mut self, number: CommandId, answer: Answer) {
        let done = self.done();
        if !self.asking || number.0 != self.first + u64::from(done) {
            return;
        }
        let Some(case) = usize::try_from(done).ok().and_then(|at| self.cases.get(at)) else {
            return;
        };
        self.asking = false;
        let result = &mut self.result;
        *match answer.line {
            _ if answer.failed => &mut result.failed,
            Some(line) if case.right.contains(&line) => &mut result.right,
            Some(_) if case.right.is_empty() => &mut result.made_up,
            Some(_) => &mut result.wrong_line,
            None if case.right.is_empty() => &mut result.right,
            None => &mut result.missed,
        } += 1;
        result.load_ms = result.load_ms.or(answer.load_ms);
        self.took.extend(answer.took_ms.filter(|_| !answer.failed));
    }

    fn finish(mut self, at: Timestamp, memory_bytes: Option<u64>) -> ModelTestResult {
        self.took.sort_unstable();
        ModelTestResult {
            at,
            memory_bytes,
            typical_ms: self.took.get(self.took.len() / 2).copied(),
            slowest_ms: self.took.last().copied(),
            ..self.result
        }
    }
}

/// What the program that asks the model says about one question.
#[derive(Debug, Clone, Copy, Default)]
pub struct Answer {
    /// The line that shows the cause, from 1; `None` when no line does.
    pub line: Option<u32>,
    /// It could not answer, so `line` says nothing.
    pub failed: bool,
    /// How long it took, without loading.
    pub took_ms: Option<u64>,
    /// How long the model took to load.
    pub load_ms: Option<u64>,
}

impl Thinking {
    /// Start a full test of the model in use, or stop the one that runs.
    pub(super) fn test(&self, run: bool) -> Result<(), ThinkingError> {
        let refused = |why: &str| Err(ThinkingError::Refused(why.into()));
        if !run {
            self.lock().ok_or(ThinkingError::Lock)?.test = None;
            return Ok(());
        }
        let now = self.local_model().ok_or(ThinkingError::Lock)?;
        let (Some(model), Some(engine)) = (now.model, now.engine) else {
            return refused("turn the local model on first");
        };
        let mut state = self.lock().ok_or(ThinkingError::Lock)?;
        if state.test.is_some() {
            return refused("a full test runs already");
        }
        state.tests += 1;
        let first = FIRST + state.tests * 1_000_000;
        state.test = Some(FullTest::new(model, engine, first));
        drop(state);
        self.changed.notify_one();
        Ok(())
    }

    /// Take the answer to a question of the full test. The last one ends it.
    pub(super) fn answered_test(&self, number: CommandId, answer: Answer) {
        let program = {
            let Some(mut state) = self.lock() else { return };
            let program = state.program;
            let Some(test) = state.test.as_mut() else {
                return;
            };
            test.answer(number, answer);
            if test.done() < test.result.total {
                return;
            }
            program
        };
        // Reading every process takes a moment, so nothing waits for it.
        let memory = program.and_then(program::memory_of_children);
        let results = {
            let Some(mut state) = self.lock() else { return };
            // Stopped, or another one started meanwhile.
            let Some(test) = state.test.take_if(|test| test.done() == test.result.total) else {
                return;
            };
            state.results.push(test.finish(super::now(), memory));
            let extra = state.results.len().saturating_sub(MAX_RESULTS);
            state.results.drain(..extra);
            state.results.clone()
        };
        if let Err(error) = save(&self.data_dir.join(RESULTS_FILE), &results) {
            tracing::warn!(%error, "the results of model tests could not be saved");
        }
    }
}

/// The saved results; none when there is no file or it is unreadable.
pub(super) fn load(data_dir: &Path) -> Vec<ModelTestResult> {
    let Ok(bytes) = std::fs::read(data_dir.join(RESULTS_FILE)) else {
        return Vec::new();
    };
    serde_json::from_slice(&bytes)
        .map_err(|error| tracing::warn!(%error, "the results of model tests cannot be read"))
        .unwrap_or_default()
}

fn count(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn every_labelled_failure_with_output_is_a_question() {
        let labelled: usize = FILES.iter().map(|file| file.lines().count()).sum();
        let all = cases();
        assert_eq!(labelled, 124);
        assert_eq!(all.len(), 120, "four have no output");
        for case in &all {
            let lines = count(case.lines.len());
            assert!(lines > 0 && !case.command.is_empty() && case.exit_code != 0);
            assert!(case.right.iter().all(|line| (1..=lines).contains(line)));
        }
        assert_eq!(all[0].command, "swiftc a.swift");
        assert!(all[0].lines[0].starts_with("a.swift:1:14: error:"));
        let without = all.iter().filter(|case| case.right.is_empty()).count();
        assert!((40..60).contains(&without), "{without}");
    }
}
