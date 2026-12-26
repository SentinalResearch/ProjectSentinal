//! The runs of a Job (J3): when one is over, whether it is tried again, and
//! what happens at its time limit. No I/O and no clock.

use super::rules::unsure;
use protocol::{Job, JobList, JobRun, JobState, Timestamp};

/// A failed Job is tried again after this long.
pub(super) const RETRY_AFTER_MS: i64 = 60_000;
/// A Job that fails sooner than this would make the same mistake at once.
const TOO_SOON_MS: i64 = 30_000;
/// A retry the owner's own Start allowed is not kept longer than this.
const RETRY_KEPT_MS: i64 = 12 * 60 * 60 * 1_000;
/// After asking a Job to stop (INT), Sentinal waits this long and insists (TERM).
const INSIST_MS: i64 = 30_000;
/// Then this long until it ends the Job (KILL).
const FORCE_MS: i64 = INSIST_MS + 10_000;

/// How firmly a Job is told to stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stop {
    /// As Ctrl-C does; a program may save its work.
    Ask,
    /// The usual signal to end.
    Insist,
    /// It cannot be ignored.
    Force,
}

/// What a Job that is starting to stop, or already stopping, is told now.
pub(super) fn stop(job: &Job, now: Timestamp) -> Option<Stop> {
    if !matches!(job.state, JobState::Running | JobState::Finishing) {
        return None;
    }
    if let Some(since) = job.stopping_at {
        return Some(match now.0 - since.0 {
            waited if waited >= FORCE_MS => Stop::Force,
            waited if waited >= INSIST_MS => Stop::Insist,
            _ => Stop::Ask,
        });
    }
    let limit = job.spec.time_limit_ms.filter(|_| !job.past_limit)?;
    (elapsed(job, now)? >= limit).then_some(Stop::Ask)
}

/// How long the Job has worked, without the time it was paused.
pub(super) fn elapsed(job: &Job, now: Timestamp) -> Option<i64> {
    Some(now.0 - job.started_at?.0 - job.paused_ms)
}

/// Why a Job that Sentinal stopped has failed.
pub(super) fn at_limit(job: &Job) -> String {
    match job.spec.time_limit_ms {
        Some(limit) => format!("It was stopped at its limit of {}.", span(limit)),
        None => "It was stopped at its limit.".into(),
    }
}

/// Write down the run that has just ended with the Job.
pub(super) fn over(job: &mut Job, now: Timestamp) {
    job.ended_at = Some(now);
    job.stopping_at = None;
    let Some(started_at) = job.resumed_at.or(job.started_at) else {
        return;
    };
    let reason = match job.state {
        JobState::Done => None,
        JobState::Cancelled => Some("You cancelled it.".into()),
        _ => Some(job.reasons.join(" ")),
    };
    job.runs.push(JobRun {
        session_id: job.session_id,
        started_at,
        ended_at: now,
        exit_code: job.exit_code,
        reason,
        paused: false,
    });
}

/// Whether the failed Job's last run may be followed by another. What a list
/// started needs that list: once it is over or replaced, nothing more starts.
pub(super) fn may_retry(job: &Job, open: Option<&JobList>) -> bool {
    let Some(run) = job.runs.last() else {
        return false;
    };
    let allowed = job.spec.retries.unwrap_or(0) as usize;
    let approved = job
        .list_id
        .is_none_or(|id| open.is_some_and(|list| list.id == id));
    job.state == JobState::Failed
        && job.runs.iter().filter(|run| !run.paused).count() <= allowed
        && run.ended_at.0 - run.started_at.0 >= TOO_SOON_MS
        && approved
}

/// Let the failed Job wait for its next run.
pub(super) fn retry(job: &mut Job, now: Timestamp) {
    job.state = JobState::Queued;
    job.retry_at = Some(Timestamp(now.0 + RETRY_AFTER_MS));
    // On a waiting Job a start time means a start that was cut short.
    job.started_at = None;
    job.ended_at = None;
    job.exit_code = None;
    (job.resumed_at, job.paused_ms) = (None, 0);
    job.past_limit = false;
}

/// The Job is not tried again after all: it is what its last run made of it.
/// One that is held for the owner stays held.
pub(super) fn give_up(job: &mut Job) {
    job.retry_at = None;
    let Some(run) = job.runs.last().filter(|_| !job.needs_accept) else {
        return;
    };
    job.state = JobState::Failed;
    job.started_at = Some(run.started_at);
    job.ended_at = Some(run.ended_at);
    job.exit_code = run.exit_code;
    job.reasons = run.reason.iter().cloned().collect();
    job.reasons.push("It was not tried again.".into());
}

/// It is too early for the next run. A clock that was set back must not hold it.
pub(super) fn resting(job: &Job, now: Timestamp) -> bool {
    job.retry_at
        .is_some_and(|at| (1..=RETRY_AFTER_MS).contains(&(at.0 - now.0)))
}

/// A retry outside the approved list that has waited too long to still be what
/// the owner meant when pressing Start.
pub(super) fn forgotten(job: &Job, open: Option<&JobList>, now: Timestamp) -> bool {
    !listed(job, open) && job.retry_at.is_some_and(|at| now.0 - at.0 >= RETRY_KEPT_MS)
}

/// Jobs the owner started without a list whose next run is due. After a start
/// that was cut short none is: that Job may be running.
pub(super) fn due<'a>(all: &'a [Job], open: Option<&JobList>, now: Timestamp) -> Vec<&'a Job> {
    if all.iter().any(unsure) {
        return Vec::new();
    }
    all.iter()
        .filter(|job| job.state.is_waiting() && !job.needs_accept)
        .filter(|job| job.retry_at.is_some() && !resting(job, now))
        .filter(|job| !listed(job, open))
        .collect()
}

/// What a waiting Job says about its last run.
pub(super) fn retry_text(job: &Job) -> Option<String> {
    job.retry_at?;
    let run = job.runs.last()?;
    Some(format!(
        "{} It is tried again ({} of {}) after a minute, when nothing else runs.",
        run.reason.as_deref().unwrap_or_default(),
        job.runs.iter().filter(|run| !run.paused).count(),
        job.spec.retries.unwrap_or(0)
    ))
}

/// A run without a limit that takes unusually long.
pub(super) fn long_text(job: &Job, now: Timestamp) -> Option<String> {
    let usual = job.usual_ms?;
    (job.state.is_active()
        && job.state != JobState::Paused
        && job.spec.time_limit_ms.is_none()
        && usual > 0
        && elapsed(job, now)? > usual.saturating_mul(3))
    .then(|| "It takes more than three times its usual time.".into())
}

fn listed(job: &Job, open: Option<&JobList>) -> bool {
    open.is_some_and(|list| names(list, job))
}

fn names(list: &JobList, job: &Job) -> bool {
    list.jobs.iter().any(|listed| listed.job_id == job.id)
}

/// A limit as the owner set it.
pub(super) fn span(ms: i64) -> String {
    let minutes = ms / 60_000;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::plan::tests::{job, list};
    use protocol::JobId;

    const HOUR: i64 = 3_600_000;

    fn running(limit: Option<i64>) -> Job {
        let mut job = job(1, JobState::Running);
        job.started_at = Some(Timestamp(1_000));
        job.spec.time_limit_ms = limit;
        job
    }

    /// A Job whose run of `took` milliseconds failed.
    fn failed(retries: u32, took: i64) -> Job {
        let mut job = running(None);
        job.spec.retries = Some(retries);
        job.state = JobState::Failed;
        job.exit_code = Some(3);
        job.reasons = vec!["It exited with code 3.".into()];
        over(&mut job, Timestamp(1_000 + took));
        job
    }

    #[test]
    fn a_job_is_asked_then_told_then_ended_at_its_limit() {
        let mut job = running(Some(HOUR));
        assert_eq!(stop(&job, Timestamp(1_000 + HOUR - 1)), None);
        assert_eq!(stop(&job, Timestamp(1_000 + HOUR)), Some(Stop::Ask));
        job.stopping_at = Some(Timestamp(5 * HOUR));
        for (waited, told) in [
            (0, Stop::Ask),
            (29_999, Stop::Ask),
            (30_000, Stop::Insist),
            (39_999, Stop::Insist),
            (40_000, Stop::Force),
        ] {
            assert_eq!(stop(&job, Timestamp(5 * HOUR + waited)), Some(told));
        }
        job.state = JobState::Queued;
        assert_eq!(stop(&job, Timestamp(9 * HOUR)), None);
        assert_eq!(stop(&running(None), Timestamp(i64::MAX)), None);
        assert_eq!(
            at_limit(&running(Some(HOUR * 3 / 2))),
            "It was stopped at its limit of 1 h 30 min."
        );
    }

    #[test]
    fn a_retry_needs_a_failure_that_was_not_immediate_and_a_retry_left() {
        assert!(may_retry(&failed(1, 30_000), None));
        assert!(!may_retry(&failed(1, 29_999), None), "too soon");
        assert!(!may_retry(&failed(0, HOUR), None), "none allowed");
        let mut twice = failed(1, HOUR);
        twice.runs.push(twice.runs[0].clone());
        assert!(!may_retry(&twice, None), "used up");
        let mut done = failed(1, HOUR);
        done.state = JobState::Done;
        assert!(!may_retry(&done, None));
    }

    #[test]
    fn only_the_list_that_started_a_job_allows_its_retry() {
        let mut job = failed(1, HOUR);
        let open = list(&[&job]);
        assert!(may_retry(&job, None), "started by hand");
        job.list_id = Some(open.id);
        assert!(may_retry(&job, Some(&open)));
        assert!(!may_retry(&job, None), "it is over");
        job.list_id = Some(open.id + 1);
        assert!(!may_retry(&job, Some(&open)), "it was replaced");
    }

    #[test]
    fn a_waiting_retry_can_be_given_up_and_then_is_the_failure_it_was() {
        let before = failed(1, HOUR);
        let mut job = before.clone();
        retry(&mut job, Timestamp(HOUR));
        assert_eq!(job.state, JobState::Queued);
        assert!(!unsure(&job), "it is no start that was cut short");
        assert!(retry_text(&job)
            .is_some_and(|text| text.contains("code 3. It is tried again (1 of 1)")));
        give_up(&mut job);
        assert_eq!(
            job.reasons.pop().as_deref(),
            Some("It was not tried again.")
        );
        assert_eq!(job, before);

        retry(&mut job, Timestamp(HOUR));
        job.state = JobState::Blocked;
        job.needs_accept = true;
        give_up(&mut job);
        assert_eq!((job.state, job.retry_at), (JobState::Blocked, None));
    }

    #[test]
    fn only_a_due_retry_outside_the_list_runs_on_the_owners_start() {
        let mut waiting = failed(1, HOUR);
        retry(&mut waiting, Timestamp(HOUR));
        let at = |after| Timestamp(HOUR + RETRY_AFTER_MS + after);
        let all = [waiting.clone(), job(2, JobState::Queued)];
        let ids = |jobs: Vec<&Job>| jobs.iter().map(|job| job.id).collect::<Vec<_>>();
        assert!(due(&all, None, at(-1)).is_empty());
        assert_eq!(ids(due(&all, None, at(0))), [JobId(1)]);
        assert_eq!(
            ids(due(&all, None, Timestamp(0))),
            [JobId(1)],
            "clock set back"
        );
        assert!(due(&all, Some(&list(&[&waiting])), at(0)).is_empty());
        let mut held = job(3, JobState::Blocked);
        held.started_at = Some(Timestamp(1));
        assert!(due(&[waiting.clone(), held], None, at(0)).is_empty());

        assert!(!forgotten(&waiting, None, at(RETRY_KEPT_MS - 1)));
        assert!(forgotten(&waiting, None, at(RETRY_KEPT_MS)));
        assert!(!forgotten(
            &waiting,
            Some(&list(&[&waiting])),
            at(RETRY_KEPT_MS)
        ));
    }

    #[test]
    fn a_run_far_over_its_usual_time_is_mentioned() {
        let mut job = running(None);
        assert_eq!(long_text(&job, Timestamp(9 * HOUR)), None);
        job.usual_ms = Some(HOUR);
        assert_eq!(long_text(&job, Timestamp(1_000 + 3 * HOUR)), None);
        assert!(long_text(&job, Timestamp(1_001 + 3 * HOUR)).is_some());
        job.spec.time_limit_ms = Some(9 * HOUR);
        assert_eq!(long_text(&job, Timestamp(1_001 + 3 * HOUR)), None);
    }
}
