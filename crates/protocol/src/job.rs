//! Jobs: work waiting for its turn on one Machine (J2, `docs/JOB_QUEUE_DESIGN.md`).

use crate::{JobId, JobPause, JobQuestion, PauseOption, ProtocolError, SessionId, Timestamp};
use serde::{Deserialize, Serialize};

/// Longest Job name, in characters.
pub const MAX_JOB_NAME_CHARS: usize = 80;
/// Longest Job command, in bytes. It must fit, quoted, in one line of shell input.
pub const MAX_JOB_COMMAND_BYTES: usize = 800;
/// Most inputs, and most Jobs waited for, that one Job may name.
pub const MAX_JOB_LIST: usize = 32;
const MAX_JOB_PATH_BYTES: usize = 4_096;
/// Most times a failed Job is tried again.
pub const MAX_JOB_RETRIES: u32 = 5;
/// Shortest and longest time limit of a Job, in milliseconds: a minute and 30 days.
pub const JOB_TIME_LIMIT_MS: std::ops::RangeInclusive<i64> = 60_000..=30 * 24 * 60 * 60 * 1_000;

/// What the owner asked for. Once added it stays as it is, except that
/// accepting a Job drops the Jobs it waited for that failed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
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
    /// How many times it is tried again when it fails; left out for never.
    /// This and later fields are absent when unset: an approval stands for
    /// this JSON, so a new `null` would void every approved list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub retries: Option<u32>,
    /// Sentinal stops it after this many milliseconds; left out for no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional, type = "number"))]
    pub time_limit_ms: Option<i64>,
    /// The command that goes on from its last checkpoint. Without it the Job
    /// can be frozen, but not stopped and resumed (J4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub resume: Option<String>,
    /// The folder it saves checkpoints to; left out to search `cwd`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub checkpoints: Option<String>,
    /// Stop it with TERM; INT, as Ctrl-C sends, when left out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub stop_with_term: bool,
    /// Ask before stopping or pausing it, and say at once how it ended (J3.3).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub ask_first: bool,
}

/// One time a Job ran, once it is over (J3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct JobRun {
    /// The Session it ran in.
    pub session_id: Option<SessionId>,
    /// When it started.
    pub started_at: Timestamp,
    /// When it was over.
    pub ended_at: Timestamp,
    /// Exit code of its command, if it is known.
    pub exit_code: Option<i32>,
    /// Why it did not count as done; `None` when it did.
    pub reason: Option<String>,
    /// It was stopped to go on later, which is no failure (J4).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub paused: bool,
}

/// Where a Job is.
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
    /// It is being paused (J4); `Job::pause` says how.
    Pausing,
    /// Frozen, or stopped to go on from a checkpoint.
    Paused,
    /// It goes on, and has not shown yet from where.
    Resuming,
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
    pub const ALL: [JobState; 11] = [
        JobState::Queued,
        JobState::Blocked,
        JobState::Starting,
        JobState::Running,
        JobState::Pausing,
        JobState::Paused,
        JobState::Resuming,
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
            JobState::Starting
                | JobState::Running
                | JobState::Pausing
                | JobState::Paused
                | JobState::Resuming
                | JobState::Finishing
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
    /// Stands for the command, folder, inputs and code shown here. An approval
    /// sends it back, so that nothing else can be started in its name (J3).
    /// `None` from a daemon without a queue.
    #[serde(default)]
    pub fingerprint: Option<String>,
    /// Every time it ran and is over, oldest first. `session_id`, `exit_code`
    /// and the times above are those of the newest.
    #[serde(default)]
    pub runs: Vec<JobRun>,
    /// The approved list that started its newest run; `None` when the owner
    /// pressed Start. A run is followed by another only while that list is open.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub list_id: Option<u64>,
    /// It failed and is tried again, not before this time. It waits like any
    /// `QUEUED` Job until then.
    #[serde(default)]
    pub retry_at: Option<Timestamp>,
    /// It reached its time limit, and Sentinal is stopping it since then.
    #[serde(default)]
    pub stopping_at: Option<Timestamp>,
    /// The owner let this run go on past its time limit.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub past_limit: bool,
    /// The pause it is in, or going into (J4).
    #[serde(default)]
    pub pause: Option<JobPause>,
    /// The ways it can be paused now.
    #[serde(default)]
    pub pause_options: Vec<PauseOption>,
    /// Something only the owner can decide.
    #[serde(default)]
    pub question: Option<JobQuestion>,
    /// How long it was paused since `started_at`, in milliseconds. That is no
    /// part of its usual time or its time limit.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub paused_ms: i64,
    /// When it went on after its last stop.
    #[serde(default)]
    pub resumed_at: Option<Timestamp>,
    /// It has a checkpoint from before: it starts with its `resume` command.
    #[serde(default)]
    pub resumes: bool,
}

impl Job {
    /// A Job that was just added and has not been checked or stored.
    pub fn new(spec: JobSpec, added_at: Timestamp) -> Self {
        Job {
            id: JobId(0),
            spec,
            state: JobState::Queued,
            reasons: Vec::new(),
            notes: Vec::new(),
            code: None,
            needs_accept: false,
            session_id: None,
            exit_code: None,
            added_at,
            started_at: None,
            ended_at: None,
            usual_ms: None,
            fingerprint: None,
            runs: Vec::new(),
            list_id: None,
            retry_at: None,
            stopping_at: None,
            past_limit: false,
            pause: None,
            pause_options: Vec::new(),
            question: None,
            paused_ms: 0,
            resumed_at: None,
            resumes: false,
        }
    }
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
        if let Some(resume) = &self.resume {
            text("job resume command", resume, MAX_JOB_COMMAND_BYTES)?;
        }
        if let Some(folder) = &self.checkpoints {
            text("job checkpoint folder", folder, MAX_JOB_PATH_BYTES)?;
        }
        if self.ask_first && self.retries.is_some_and(|retries| retries > 0) {
            return Err(ProtocolError::InvalidJob(
                "a Job that asks first is not tried again by itself: leave out one of the two",
            ));
        }
        if self.gpu_memory_bytes == Some(0) {
            return Err(ProtocolError::InvalidJob(
                "GPU memory is more than zero, or left out",
            ));
        }
        // Zero would be a second way to say "never", with another fingerprint.
        if self
            .retries
            .is_some_and(|retries| !(1..=MAX_JOB_RETRIES).contains(&retries))
        {
            return Err(ProtocolError::InvalidJob(
                "a Job is tried again 1 to 5 times, or leave it out",
            ));
        }
        if self
            .time_limit_ms
            .is_some_and(|limit| !JOB_TIME_LIMIT_MS.contains(&limit))
        {
            return Err(ProtocolError::InvalidJob(
                "a time limit is 1 minute to 30 days, or left out",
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

pub(crate) fn text(field: &'static str, value: &str, maximum: usize) -> Result<(), ProtocolError> {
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
            retries: Some(2),
            time_limit_ms: Some(12 * 3_600_000),
            resume: Some("python train.py --resume".into()),
            checkpoints: Some("out".into()),
            stop_with_term: true,
            ask_first: false,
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
            |job| job.retries = Some(0),
            |job| job.retries = Some(MAX_JOB_RETRIES + 1),
            |job| job.time_limit_ms = Some(59_999),
            |job| job.time_limit_ms = Some(i64::MAX),
            |job| job.resume = Some(" ".into()),
            |job| job.resume = Some("a\nb".into()),
            |job| job.checkpoints = Some(String::new()),
        ];
        for (index, change) in broken.into_iter().enumerate() {
            let mut job = spec();
            change(&mut job);
            assert!(job.validate().is_err(), "case {index}: {job:?}");
        }
    }

    #[test]
    fn a_job_without_the_new_fields_keeps_its_json_and_so_its_approval() {
        let mut job = spec();
        (job.retries, job.time_limit_ms) = (None, None);
        (job.resume, job.checkpoints, job.stop_with_term) = (None, None, false);
        assert_eq!(
            serde_json::to_string(&job).ok().as_deref(),
            Some(
                r#"{"name":"train-qwen","cwd":"~/work/qwen","command":"python train.py | tee log.txt","inputs":["data"],"after":[3],"gpu_memory_bytes":21474836480,"proof":"out/model.safetensors"}"#
            )
        );
    }

    #[test]
    fn every_state_is_waiting_active_or_finished_and_only_one() {
        for state in JobState::ALL {
            let kinds = [state.is_waiting(), state.is_active(), state.is_finished()];
            assert_eq!(kinds.iter().filter(|kind| **kind).count(), 1, "{state:?}");
        }
    }
}
