//! Why a Job request was refused.

use protocol::JobId;

/// Errors changing the list or starting a Job.
#[derive(Debug, thiserror::Error)]
pub enum JobError {
    /// No Job has this ID.
    #[error("there is no Job {0} on this Machine")]
    Unknown(JobId),
    /// The Job cannot start now; the text says why.
    #[error("{0}")]
    NotReady(String),
    /// Only a waiting Job can be changed.
    #[error("\"{0}\" has already started")]
    Started(String),
    /// The Job is over.
    #[error("\"{0}\" is already over")]
    Over(String),
    /// Only a finished Job can be taken off the list.
    #[error("\"{0}\" is not over; cancel it first")]
    NotOver(String),
    /// Another Job still waits for this one.
    #[error("\"{by}\" still waits for \"{name}\"")]
    Needed {
        /// The Job to remove.
        name: String,
        /// The Job that waits for it.
        by: String,
    },
    /// The owner approved something other than what is in the list now.
    #[error("the Jobs changed since you saw them, so nothing was approved. Look again")]
    OutOfDate,
    /// The question was answered, or is about something that is over.
    #[error("that question is no longer open; nothing was changed")]
    OldQuestion,
    /// The list is as long as it may be.
    #[error("the list holds {0} Jobs already; remove finished ones first")]
    Full(usize),
    /// Reading or writing the list failed.
    #[error(transparent)]
    Store(#[from] store::StoreError),
    /// The Job's terminal could not be opened or ended.
    #[error(transparent)]
    Session(#[from] crate::session_manager::SessionManagerError),
    /// A background step stopped.
    #[error("checking Jobs stopped unexpectedly: {0}")]
    Step(#[from] tokio::task::JoinError),
}
