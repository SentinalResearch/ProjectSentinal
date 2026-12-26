//! Pausing a Job, and the questions it raises (J4,
//! `docs/JOB_QUEUE_J3_J5_DESIGN.md`).

use crate::{CheckpointSeen, Timestamp};
use serde::{Deserialize, Serialize};

/// How a Job is paused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PauseHow {
    /// Stop it after its next checkpoint; later its `resume` command goes on.
    AfterCheckpoint,
    /// Stop it now. What it did since its last checkpoint is lost.
    Now,
    /// Hold its processes still. They keep their memory, also the GPU's.
    Freeze,
}

/// One process of a Job. Its start time tells it from a later one with its PID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct JobProcess {
    /// Operating system process ID.
    pub pid: u32,
    /// When it started.
    pub started_at: Timestamp,
    /// Its name.
    pub name: String,
}

/// A pause that was asked for, and how far it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct JobPause {
    /// How.
    pub how: PauseHow,
    /// When it was asked for.
    pub asked_at: Timestamp,
    /// When the Job was told to stop; not for a freeze.
    #[serde(default)]
    pub signalled_at: Option<Timestamp>,
    /// Since when it is paused.
    #[serde(default)]
    pub paused_at: Option<Timestamp>,
    /// The newest checkpoint it can go on from, if one was found.
    #[serde(default)]
    pub checkpoint: Option<CheckpointSeen>,
    /// The processes held still, parents first.
    #[serde(default)]
    pub processes: Vec<JobProcess>,
    /// GPU memory a frozen Job still holds, if the driver reports it.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub holds_bytes: Option<u64>,
    /// The last count it showed, such as step 1200, before it was paused.
    #[serde(default)]
    pub progress: Option<JobProgress>,
    /// The owner wants to wait; nothing is asked again before this time.
    #[serde(default)]
    pub wait_until: Option<Timestamp>,
}

impl JobPause {
    /// A pause asked for now.
    pub fn new(how: PauseHow, asked_at: Timestamp) -> Self {
        JobPause {
            how,
            asked_at,
            signalled_at: None,
            paused_at: None,
            checkpoint: None,
            processes: Vec::new(),
            holds_bytes: None,
            progress: None,
            wait_until: None,
        }
    }
}

/// A count a program showed, e.g. 1200 `step`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct JobProgress {
    /// How far.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub current: u64,
    /// Of what.
    pub unit: String,
}

/// One way a running Job can be paused now, and what it costs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct PauseOption {
    /// How.
    pub how: PauseHow,
    /// Work lost, in milliseconds; `None` when it is not known.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub loses_ms: Option<i64>,
    /// How long until it stops, in milliseconds; `None` when it is not known.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub ready_in_ms: Option<i64>,
    /// GPU memory it keeps, in bytes; `None` when it is not known.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub keeps_bytes: Option<u64>,
}

/// Something only the owner can decide. Until then nothing changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct JobQuestion {
    /// An answer names it, so that a late one to an old question does nothing.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub id: u64,
    /// What it is about.
    pub kind: JobQuestionKind,
    /// The question and what is at risk, one sentence each.
    pub text: Vec<String>,
    /// The possible answers, the safest first.
    pub answers: Vec<JobAnswer>,
}

/// What a question is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JobQuestionKind {
    /// Whether its newest checkpoint is complete is not known.
    CheckpointUnknown,
    /// It was told to stop and still runs.
    DoesNotStop,
    /// The owner wants the Machine, and this Job uses the GPU.
    MakeRoom,
    /// It reached its time limit, and the owner wanted to be asked (J3.3).
    TimeLimit,
}

/// An answer to a [`JobQuestion`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JobAnswer {
    /// Wait longer: for a checkpoint, or for the program to end.
    Wait,
    /// Stop it now, to go on later from its last checkpoint.
    StopNow,
    /// Hold it still.
    Freeze,
    /// End it with force. A file it is writing may be damaged.
    End,
    /// Do not pause it.
    KeepRunning,
}
