//! The Jobs an owner approved together, and what a Machine's queue does (J3,
//! `docs/JOB_QUEUE_J3_J5_DESIGN.md`).

use crate::{
    job::{text, validate_id},
    JobId, JobMessages, MachineUse, MachineUseSettings, ProtocolError, Timestamp,
};
use serde::{Deserialize, Serialize};

/// Most Jobs in one approved list.
const MAX_LISTED_JOBS: usize = 500;

/// One Job of an approved list, exactly as the owner saw it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ListedJob {
    /// The Job.
    pub job_id: JobId,
    /// Its [`Job::fingerprint`] then.
    pub fingerprint: String,
}

/// Jobs the owner approved together (J3, `docs/JOB_QUEUE_J3_J5_DESIGN.md`).
/// Sentinal starts them one at a time without asking again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct JobList {
    /// Identity on its Machine; never used again.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub id: u64,
    /// The Jobs, in the approved order.
    pub jobs: Vec<ListedJob>,
    /// When the owner approved it.
    pub approved_at: Timestamp,
    /// Nothing starts from it after this time.
    pub ends_at: Timestamp,
    /// When and why it was over; `None` while it runs.
    #[serde(default)]
    pub ended: Option<JobListEnd>,
}

/// The end of an approved list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct JobListEnd {
    /// When.
    pub at: Timestamp,
    /// Why.
    pub reason: JobListEndReason,
}

/// Why nothing more starts from a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JobListEndReason {
    /// None of its Jobs is left that could run.
    Finished,
    /// Its time was over.
    Time,
    /// The owner ended or replaced it.
    Stopped,
    /// Sentinal stopped while starting a Job, which may therefore be running.
    Unsure,
}

/// What a Machine's queue does by itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct JobQueue {
    /// The list approved last, also when it is over.
    #[serde(default)]
    pub list: Option<JobList>,
    /// The owner told the queue to start nothing.
    #[serde(default)]
    pub hands_off: bool,
    /// What the owner should know about the queue now.
    #[serde(default)]
    pub notes: Vec<String>,
    /// The owner has this Machine, or is getting it (J4).
    #[serde(default)]
    pub in_use: Option<MachineUse>,
    /// What happens when the owner takes it; absent from a daemon that cannot
    /// pause a Job.
    #[serde(default)]
    pub use_settings: Option<MachineUseSettings>,
    /// When it writes to the owner; absent from a daemon that never does (J3.3).
    #[serde(default)]
    pub messages: Option<JobMessages>,
    /// Whether a message can leave this Machine now.
    #[serde(default)]
    pub messages_reach: bool,
}

/// Check an approval: some Jobs, each named once, each with what the owner saw.
pub(crate) fn validate_approval(
    jobs: &[ListedJob],
    ends_at: Timestamp,
) -> Result<(), ProtocolError> {
    if jobs.is_empty() || jobs.len() > MAX_LISTED_JOBS {
        return Err(ProtocolError::InvalidJob("a list has 1 to 500 Jobs"));
    }
    if ends_at.0 <= 0 {
        return Err(ProtocolError::InvalidJob("a list needs an end time"));
    }
    let mut seen = std::collections::HashSet::new();
    for job in jobs {
        validate_id(job.job_id)?;
        text("job fingerprint", &job.fingerprint, 128)?;
        if !seen.insert(job.job_id) {
            return Err(ProtocolError::InvalidJob("a list names each Job once"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_approval_names_each_job_once_with_what_was_seen() {
        let listed = |id, fingerprint: &str| ListedJob {
            job_id: JobId(id),
            fingerprint: fingerprint.into(),
        };
        let end = Timestamp(9);
        assert!(validate_approval(&[listed(1, "a"), listed(2, "b")], end).is_ok());
        for (jobs, end) in [
            (vec![], end),
            (vec![listed(1, "a"), listed(1, "a")], end),
            (vec![listed(0, "a")], end),
            (vec![listed(1, "")], end),
            (vec![listed(1, "a")], Timestamp(0)),
        ] {
            assert!(validate_approval(&jobs, end).is_err(), "{jobs:?}");
        }
    }
}
