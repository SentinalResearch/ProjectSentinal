//! What a Job's checks and the Jobs around it mean for it. No I/O.

use super::checks::Checked;
use protocol::{Job, JobSpec, JobState};

/// Why a Job is held when the daemon stopped between "start it" and "it runs".
const UNSURE: &str = "Sentinal stopped while starting this Job, so it may have run. \
                      Look in Sessions before you start it again.";

/// Hold a Job whose start was cut short.
pub(super) fn hold(job: &mut Job) {
    job.state = JobState::Blocked;
    job.needs_accept = true;
    job.reasons = vec![UNSURE.into()];
}

/// Whether nobody knows if this Job ran: only a start that was cut short
/// leaves a start time on a waiting Job.
pub(super) fn unsure(job: &Job) -> bool {
    job.state.is_waiting() && job.started_at.is_some()
}

/// Set a waiting Job's state from its checks and the code it was added with.
pub(super) fn judge(job: &mut Job, checked: Checked) {
    job.reasons = checked.problems;
    job.notes = checked.notes;
    let unsure = unsure(job);
    // Code that could not be read just now is a note, not a change.
    let changed = match (&job.code, &checked.code) {
        (Some(then), Some(now)) if then != now => Some(format!(
            "The code changed since you added this Job: {} is now {}.",
            code_text(then),
            code_text(now)
        )),
        _ => None,
    };
    job.needs_accept = unsure || changed.is_some();
    job.reasons.extend(unsure.then(|| UNSURE.to_string()));
    job.reasons.extend(changed);
    job.state = if job.reasons.is_empty() {
        JobState::Queued
    } else {
        JobState::Blocked
    };
}

fn code_text(code: &protocol::CodeVersion) -> String {
    let commit: String = code.commit.chars().take(7).collect();
    if code.dirty {
        format!("{commit} with uncommitted changes")
    } else {
        commit
    }
}

/// It is over and was not done.
pub(super) fn ended_badly(job: &Job) -> bool {
    matches!(job.state, JobState::Failed | JobState::Cancelled)
}

/// Jobs `spec` waits for that will never be done.
pub(super) fn failed_before(spec: &JobSpec, all: &[Job]) -> Vec<String> {
    all.iter()
        .filter(|job| spec.after.contains(&job.id) && ended_badly(job))
        .map(|job| {
            let how = if job.state == JobState::Failed {
                "failed"
            } else {
                "was cancelled"
            };
            format!("\"{}\", which goes first, {how}.", job.spec.name)
        })
        .collect()
}

/// Jobs `job` waits for that are not over yet. One that is not in the list was
/// written by a newer release, and nobody knows here whether it is done: a Job
/// that another one needs cannot be removed.
pub(super) fn waits_for(job: &Job, all: &[Job]) -> Vec<String> {
    job.spec
        .after
        .iter()
        .filter_map(|id| match all.iter().find(|other| other.id == *id) {
            Some(other) if other.state.is_finished() => None,
            Some(other) => Some(format!("Waits for \"{}\".", other.spec.name)),
            None => Some(format!(
                "Waits for Job {}, which this version of Sentinal cannot read.",
                id.0
            )),
        })
        .collect()
}

/// How long the same command in the same folder last took.
pub(super) fn usual_ms(spec: &JobSpec, all: &[Job]) -> Option<i64> {
    all.iter()
        .filter(|job| {
            job.state == JobState::Done
                && job.spec.command == spec.command
                && job.spec.cwd == spec.cwd
        })
        .max_by_key(|job| job.ended_at)
        .and_then(|job| Some(job.ended_at?.0 - job.started_at?.0))
}
