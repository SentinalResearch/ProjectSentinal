//! Jobs: work waiting for its turn on one Machine (J2, `docs/JOB_QUEUE_DESIGN.md`).

use crate::{JobId, ProtocolError, SessionId, Timestamp};
use serde::{Deserialize, Serialize};

/// Longest Job name, in characters.
pub const MAX_JOB_NAME_CHARS: usize = 80;
/// Longest Job command, in bytes. It must fit, quoted, in one line of shell input.
pub const MAX_JOB_COMMAND_BYTES: usize = 800;
/// Most inputs, and most Jobs waited for, that one Job may name.
pub const MAX_JOB_LIST: usize = 32;
const MAX_JOB_PATH_BYTES: usize = 4_096;

/// What the owner asked for. Once added it stays as it is, except that
/// accepting a Job drops the Jobs it waited for that failed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct JobSpec {
    /// Name shown in the list, and the title of its Session.
    pub name: String,
    /// Folder the command starts in; `~/` is the owner's home.
    pub cwd: String,
    /// One line of shell, e.g. `python train.py --epochs 3`.
    pub command: String,
    /// Files and folders that must exist first, relative to `cwd`.
    #[serde(default)]
    pub inputs: Vec<String>,
    /// Jobs that must be `DONE` first.
    #[serde(default)]
    pub after: Vec<JobId>,
    /// GPU memory it needs, in bytes; `None` when it uses no GPU.
    #[serde(default)]
    pub gpu_memory_bytes: Option<u64>,
    /// A file that must exist when it ends for the Job to count as done.
    #[serde(default)]
    pub proof: Option<String>,
}

/// Where a Job is. There is no paused state until Sentinal can pause (J4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JobState {
    /// Its checks passed; waiting for the owner to start it.
    Queued,
    /// Something must be put right first; `Job::reasons` says what.
    Blocked,
    /// Sentinal is opening its terminal.
    Starting,
    /// Its Session has a live process.
    Running,
    /// The command ended; processes it started are still running.
    Finishing,
    /// It exited with 0, left nothing running, and its proof file exists.
    Done,
    /// It ended any other way; `Job::reasons` says how.
    Failed,
    /// The owner cancelled it.
    Cancelled,
}

impl JobState {
    /// Every state, in the order a Job goes through them.
    pub const ALL: [JobState; 8] = [
        JobState::Queued,
        JobState::Blocked,
        JobState::Starting,
        JobState::Running,
        JobState::Finishing,
        JobState::Done,
        JobState::Failed,
        JobState::Cancelled,
    ];

    /// Not started yet.
    pub const fn is_waiting(self) -> bool {
        matches!(self, JobState::Queued | JobState::Blocked)
    }

    /// Started and not over.
    pub const fn is_active(self) -> bool {
        matches!(
            self,
            JobState::Starting | JobState::Running | JobState::Finishing
        )
    }

    /// Over for good.
    pub const fn is_finished(self) -> bool {
        matches!(
            self,
            JobState::Done | JobState::Failed | JobState::Cancelled
        )
    }
}

/// The code in a Job's folder: a git commit, and whether tracked files differ from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct CodeVersion {
    /// Full commit hash.
    pub commit: String,
    /// Tracked files had changes that were not committed.
    pub dirty: bool,
}

/// One piece of work in a Machine's list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Job {
    /// Identity on its Machine; never used again.
    pub id: JobId,
    /// What the owner asked for.
    pub spec: JobSpec,
    /// Where it is.
    pub state: JobState,
    /// Why it cannot start, or how it failed. A `QUEUED` Job may carry what
    /// it waits for, such as GPU memory or another Job.
    #[serde(default)]
    pub reasons: Vec<String>,
    /// What Sentinal could not check, or noticed; never stops a Job.
    #[serde(default)]
    pub notes: Vec<String>,
    /// The code when the owner added or last accepted it; `None` outside git.
    #[serde(default)]
    pub code: Option<CodeVersion>,
    /// It starts only after `ACCEPT_JOB`: the code changed, or Sentinal
    /// stopped while starting it.
    #[serde(default)]
    pub needs_accept: bool,
    /// The Session it ran in.
    #[serde(default)]
    pub session_id: Option<SessionId>,
    /// Exit code of its command.
    #[serde(default)]
    pub exit_code: Option<i32>,
    /// When it was added.
    pub added_at: Timestamp,
    /// When it started.
    #[serde(default)]
    pub started_at: Option<Timestamp>,
    /// When it was over.
    #[serde(default)]
    pub ended_at: Option<Timestamp>,
    /// How long the same command last took here, in milliseconds.
    #[serde(default)]
    pub usual_ms: Option<i64>,
}

impl JobSpec {
    /// Check what the types cannot: lengths, empty fields, control characters.
    pub fn validate(&self) -> Result<(), ProtocolError> {
        text("job name", &self.name, MAX_JOB_NAME_CHARS * 4)?;
        if self.name.chars().count() > MAX_JOB_NAME_CHARS {
            return Err(ProtocolError::FieldTooLong {
                field: "job name",
                actual: self.name.chars().count(),
                maximum: MAX_JOB_NAME_CHARS,
            });
        }
        text("job folder", &self.cwd, MAX_JOB_PATH_BYTES)?;
        text("job command", &self.command, MAX_JOB_COMMAND_BYTES)?;
        for (field, length) in [
            ("job inputs", self.inputs.len()),
            ("jobs to wait for", self.after.len()),
        ] {
            if length > MAX_JOB_LIST {
                return Err(ProtocolError::FieldTooLong {
                    field,
                    actual: length,
                    maximum: MAX_JOB_LIST,
                });
            }
        }
        for input in &self.inputs {
            text("job input", input, MAX_JOB_PATH_BYTES)?;
        }
        if let Some(proof) = &self.proof {
            text("job proof file", proof, MAX_JOB_PATH_BYTES)?;
        }
        if self.gpu_memory_bytes == Some(0) {
            return Err(ProtocolError::InvalidJob(
                "GPU memory is more than zero, or left out",
            ));
        }
        self.after.iter().try_for_each(|id| validate_id(*id))
    }
}

/// Refuse the ID no Job has.
pub(crate) fn validate_id(id: JobId) -> Result<(), ProtocolError> {
    if id.0 == 0 {
        return Err(ProtocolError::InvalidIdentifier { field: "job_id" });
    }
    Ok(())
}

fn text(field: &'static str, value: &str, maximum: usize) -> Result<(), ProtocolError> {
    if value.trim().is_empty() {
        return Err(ProtocolError::EmptyField { field });
    }
    if value.len() > maximum {
        return Err(ProtocolError::FieldTooLong {
            field,
            actual: value.len(),
            maximum,
        });
    }
    if value.chars().any(char::is_control) {
        return Err(ProtocolError::InvalidJob(
            "names, folders and commands are one line, with no control characters",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> JobSpec {
        JobSpec {
            name: "train-qwen".into(),
            cwd: "~/work/qwen".into(),
            command: "python train.py | tee log.txt".into(),
            inputs: vec!["data".into()],
            after: vec![JobId(3)],
            gpu_memory_bytes: Some(20 << 30),
            proof: Some("out/model.safetensors".into()),
        }
    }

    #[test]
    fn a_complete_job_is_accepted() {
        assert!(spec().validate().is_ok());
    }

    #[test]
    fn a_job_that_could_not_run_or_be_shown_is_refused() {
        let broken: Vec<fn(&mut JobSpec)> = vec![
            |job| job.name = "  ".into(),
            |job| job.name = "é".repeat(MAX_JOB_NAME_CHARS + 1),
            |job| job.cwd = String::new(),
            |job| job.command = String::new(),
            |job| job.command = "x".repeat(MAX_JOB_COMMAND_BYTES + 1),
            |job| job.command = "true\nrm -rf data".into(),
            |job| job.command = "true \u{3}".into(),
            |job| job.inputs = vec!["a".into(); MAX_JOB_LIST + 1],
            |job| job.inputs = vec![String::new()],
            |job| job.after = vec![JobId(0)],
            |job| job.gpu_memory_bytes = Some(0),
            |job| job.proof = Some(String::new()),
        ];
        for (index, change) in broken.into_iter().enumerate() {
            let mut job = spec();
            change(&mut job);
            assert!(job.validate().is_err(), "case {index}: {job:?}");
        }
    }

    #[test]
    fn every_state_is_waiting_active_or_finished_and_only_one() {
        for state in JobState::ALL {
            let kinds = [state.is_waiting(), state.is_active(), state.is_finished()];
            assert_eq!(kinds.iter().filter(|kind| **kind).count(), 1, "{state:?}");
        }
    }
}
