//! Test questions the owner asks the local model from a browser. They live in
//! memory only, and never touch the history of Commands.

use super::ThinkingError;
use protocol::{CommandId, ModelTry, ModelTryState, UnexplainedFailure};
use std::collections::VecDeque;

/// Questions kept with their answers.
const MAX_KEPT: usize = 16;
const MAX_LINES: usize = 400;
const MAX_BYTES: usize = 32 * 1024;
/// Commands count up from 1, so numbers from here never name one.
const FIRST: u64 = 1 << 62;

/// A failed command to explain.
#[derive(Debug, Clone)]
pub struct Question {
    /// The command.
    pub command: String,
    /// Its exit code.
    pub exit_code: i32,
    /// Its output, oldest line first.
    pub lines: Vec<String>,
}

struct Kept {
    /// What the program that asks the model knows it by.
    number: CommandId,
    /// Until it is handed out.
    question: Option<Question>,
    shown: ModelTry,
}

#[derive(Default)]
pub(super) struct Tries {
    kept: VecDeque<Kept>,
    asked: u64,
}

impl Tries {
    pub(super) fn add(&mut self, id: u64, question: Question) -> Result<(), ThinkingError> {
        let refused = |why: &str| Err(ThinkingError::Refused(why.into()));
        let bytes = question.command.len() + question.lines.iter().map(String::len).sum::<usize>();
        if question.lines.iter().all(|line| line.trim().is_empty()) {
            return refused("there is no output to read");
        }
        if question.lines.len() > MAX_LINES || bytes > MAX_BYTES {
            return refused("that is too much output; use the last lines");
        }
        if self.kept.iter().any(|kept| kept.shown.id == id) {
            return refused("this question was already asked");
        }
        if self.kept.len() == MAX_KEPT {
            // An answered one gives way first.
            let Some(old) = self
                .kept
                .iter()
                .position(|kept| kept.shown.state != ModelTryState::Waiting)
            else {
                return refused("too many questions are waiting");
            };
            self.kept.remove(old);
        }
        self.asked += 1;
        self.kept.push_back(Kept {
            number: CommandId(FIRST + self.asked),
            question: Some(question),
            shown: ModelTry {
                id,
                state: ModelTryState::Waiting,
                line: None,
                took_ms: None,
            },
        });
        Ok(())
    }

    pub(super) fn list(&self) -> Vec<ModelTry> {
        self.kept.iter().map(|kept| kept.shown.clone()).collect()
    }

    /// Whether one was not handed out yet.
    pub(super) fn waiting(&self) -> bool {
        self.kept.iter().any(|kept| kept.question.is_some())
    }

    pub(super) fn next(&mut self) -> Option<UnexplainedFailure> {
        self.kept.iter_mut().find_map(|kept| {
            let question = kept.question.take()?;
            Some(UnexplainedFailure {
                command_id: kept.number,
                command: question.command,
                exit_code: question.exit_code,
                lines: question.lines,
            })
        })
    }

    /// One that was handed out and never answered will not be any more.
    pub(super) fn give_up_handed(&mut self) {
        for kept in &mut self.kept {
            if kept.question.is_none() && kept.shown.state == ModelTryState::Waiting {
                kept.shown.state = ModelTryState::Failed;
            }
        }
    }

    pub(super) fn fail_all(&mut self) {
        for kept in &mut self.kept {
            kept.question = None;
        }
        self.give_up_handed();
    }

    /// Whether `number` is a test question; its answer is then kept.
    pub(super) fn answer(
        &mut self,
        number: CommandId,
        line: Option<u32>,
        failed: bool,
        took_ms: Option<u64>,
    ) -> bool {
        if number.0 < FIRST {
            return false;
        }
        let asked = self.kept.iter_mut().find(|kept| {
            kept.number == number
                && kept.question.is_none()
                && kept.shown.state == ModelTryState::Waiting
        });
        if let Some(kept) = asked {
            kept.shown.state = if failed {
                ModelTryState::Failed
            } else {
                ModelTryState::Answered
            };
            kept.shown.line = line.filter(|_| !failed);
            kept.shown.took_ms = took_ms.filter(|_| !failed);
        }
        true
    }
}
