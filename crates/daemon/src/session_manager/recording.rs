//! The saved output of one shell, shared between its PTY reader and a resume.
//!
//! A resumed Session (`resume.rs`) gives its number, log and stored record to
//! a new shell. The old shell's reader may still be there: programs it left
//! running can keep the old terminal open. Closing this slot is how the old
//! reader learns that nothing it reads belongs to the Session any more.

use super::{kept, log_budget::LogBudget, size_log::SizeLog, SessionHandle};
use std::sync::{atomic::Ordering, Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Where one shell's output is saved.
pub(super) struct Recording {
    pub(super) encoder: kept::FramedLog,
    pub(super) budget: LogBudget,
    pub(super) sizes: SizeLog,
    /// A keeper-held Session's offsets and checkpoints (T5).
    pub(super) kept: Option<kept::Kept>,
}

#[derive(Default)]
enum State {
    /// The reader has not started.
    #[default]
    Waiting,
    Open(Box<Recording>),
    /// The reader ended, or another shell has the Session.
    Closed,
}

/// Holds the [`Recording`] while it is open.
#[derive(Default)]
pub(super) struct RecordingSlot {
    state: Mutex<State>,
    closed: Condvar,
}

/// The slot, locked.
pub(super) struct Locked<'a> {
    state: MutexGuard<'a, State>,
    closed: &'a Condvar,
}

impl Locked<'_> {
    /// The open recording, or `None` once closed.
    pub(super) fn as_mut(&mut self) -> Option<&mut Recording> {
        match &mut *self.state {
            State::Open(recording) => Some(recording),
            State::Waiting | State::Closed => None,
        }
    }

    /// Finish the log's open frame and save nothing more.
    pub(super) fn close(mut self) {
        *self.state = State::Closed;
        self.closed.notify_all();
    }
}

impl RecordingSlot {
    /// Start saving, unless the slot was closed first.
    pub(super) fn open(&self, recording: Recording) {
        let mut locked = self.lock();
        if matches!(*locked.state, State::Waiting) {
            *locked.state = State::Open(Box::new(recording));
        }
    }

    pub(super) fn lock(&self) -> Locked<'_> {
        Locked {
            state: self.state.lock().unwrap_or_else(PoisonError::into_inner),
            closed: &self.closed,
        }
    }

    /// Give the reader up to `patience` to save the last output, then close
    /// the slot whether it did or not. Blocks.
    pub(super) fn retire(&self, patience: Duration) {
        let guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let (state, _) = self
            .closed
            .wait_timeout_while(guard, patience, |state| !matches!(state, State::Closed))
            .unwrap_or_else(PoisonError::into_inner);
        Locked {
            state,
            closed: &self.closed,
        }
        .close();
    }
}

/// Marks a Session's exit monitor done when dropped.
pub(super) struct Settle(pub(super) Arc<SessionHandle>);

impl Drop for Settle {
    fn drop(&mut self) {
        self.0.settled.store(true, Ordering::SeqCst);
    }
}
