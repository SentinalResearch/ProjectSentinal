//! What the queue does next with an approved list (J3). No I/O and no clock:
//! the Jobs, the list and the time go in, one step comes out.

use super::{
    rules::{failed_before, unsure, waits_for},
    runs::resting,
};
use protocol::{Job, JobId, JobList, JobListEndReason, Timestamp};
use sha2::{Digest, Sha256};

/// After a Job ends, its GPU memory gets this long to become free.
pub(super) const SETTLE_MS: i64 = 10_000;

/// The next step.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// Nothing to do now.
    Wait,
    /// Nothing more starts from this list.
    End(JobListEndReason),
    /// Check these, in this order, and start the first one that can start.
    Try(Vec<JobId>),
}

/// Stands for what the owner saw of a Job. A field added to `JobSpec` later must
/// be left out of its JSON when unset, or an update would void approved lists.
pub(super) fn fingerprint(job: &Job) -> String {
    let seen = serde_json::to_vec(&(&job.spec, &job.code)).unwrap_or_default();
    let hash = Sha256::digest(seen);
    hash.iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Decide the next step of `list`, which is not over yet.
pub(super) fn next(list: &JobList, all: &[Job], now: Timestamp, hands_off: bool) -> Step {
    if now >= list.ends_at {
        return Step::End(JobListEndReason::Time);
    }
    // Two copies of a training run are worse than a lost night.
    if all
        .iter()
        .any(|job| unsure(job) && job.started_at >= Some(list.approved_at))
    {
        return Step::End(JobListEndReason::Unsure);
    }
    let left: Vec<&Job> = list
        .jobs
        .iter()
        .filter_map(|listed| {
            all.iter()
                .find(|job| job.id == listed.job_id && fingerprint(job) == listed.fingerprint)
        })
        .filter(|job| job.state.is_active() || can_still_run(job, all))
        .collect();
    if left.is_empty() {
        return Step::End(JobListEndReason::Finished);
    }
    if hands_off || !quiet(all, now) {
        return Step::Wait;
    }
    let ready: Vec<JobId> = left
        .iter()
        .filter(|job| waits_for(job, all).is_empty() && !resting(job, now))
        .map(|job| job.id)
        .collect();
    if ready.is_empty() {
        Step::Wait
    } else {
        Step::Try(ready)
    }
}

/// Nothing runs, and what ran last had time to leave the GPU.
pub(super) fn quiet(all: &[Job], now: Timestamp) -> bool {
    !all.iter().any(|job| {
        // A Job that waits to be tried again has no end of its own.
        let ended = job.ended_at.or(job.runs.last().map(|run| run.ended_at));
        job.state.is_active()
            || ended.is_some_and(|ended| (0..SETTLE_MS).contains(&(now.0 - ended.0)))
    })
}

/// It waits, and not for the owner. A missing input may still appear.
fn can_still_run(job: &Job, all: &[Job]) -> bool {
    job.state.is_waiting() && !job.needs_accept && failed_before(&job.spec, all).is_empty()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use protocol::{CodeVersion, JobSpec, JobState, ListedJob};

    const NOW: Timestamp = Timestamp(1_000_000);

    pub(in crate::jobs) fn job(id: u64, state: JobState) -> Job {
        Job {
            id: JobId(id),
            spec: JobSpec {
                name: format!("job {id}"),
                cwd: "~/work".into(),
                command: "true".into(),
                inputs: Vec::new(),
                after: Vec::new(),
                gpu_memory_bytes: None,
                proof: None,
                retries: None,
                time_limit_ms: None,
            },
            state,
            reasons: Vec::new(),
            notes: Vec::new(),
            code: None,
            needs_accept: false,
            session_id: None,
            exit_code: None,
            added_at: Timestamp(1),
            started_at: None,
            ended_at: None,
            usual_ms: None,
            fingerprint: None,
            runs: Vec::new(),
            list_id: None,
            retry_at: None,
            stopping_at: None,
        }
    }

    pub(in crate::jobs) fn list(jobs: &[&Job]) -> JobList {
        JobList {
            id: 1,
            jobs: jobs
                .iter()
                .map(|job| ListedJob {
                    job_id: job.id,
                    fingerprint: fingerprint(job),
                })
                .collect(),
            approved_at: Timestamp(500_000),
            ends_at: Timestamp(2_000_000),
            ended: None,
        }
    }

    fn ids(ids: &[u64]) -> Step {
        Step::Try(ids.iter().map(|id| JobId(*id)).collect())
    }

    #[test]
    fn it_tries_the_approved_jobs_in_the_approved_order_and_no_other() {
        let (a, b, c) = (
            job(1, JobState::Queued),
            job(2, JobState::Blocked),
            job(3, JobState::Queued),
        );
        let approved = list(&[&b, &a]);
        let all = [a, b, c];
        assert_eq!(next(&approved, &all, NOW, false), ids(&[2, 1]));
        assert_eq!(next(&approved, &all, NOW, true), Step::Wait, "hands off");
    }

    #[test]
    fn a_job_changed_after_the_approval_is_never_tried() {
        let seen = job(1, JobState::Queued);
        let approved = list(&[&seen]);
        let changes: [fn(&mut Job); 4] = [
            |job| job.spec.command = "false".into(),
            |job| job.spec.after = vec![JobId(9)],
            |job| {
                job.code = Some(CodeVersion {
                    commit: "a".into(),
                    dirty: false,
                });
            },
            |job| job.needs_accept = true,
        ];
        for change in changes {
            let mut now_is = seen.clone();
            change(&mut now_is);
            assert_eq!(
                next(&approved, &[now_is], NOW, false),
                Step::End(JobListEndReason::Finished)
            );
        }
    }

    #[test]
    fn one_job_at_a_time_and_a_pause_after_each() {
        let a = job(1, JobState::Queued);
        let approved = list(&[&a]);
        for state in [JobState::Starting, JobState::Running, JobState::Finishing] {
            let other = job(9, state);
            assert_eq!(
                next(&approved, &[a.clone(), other], NOW, false),
                Step::Wait,
                "{state:?}"
            );
        }
        let mut over = job(9, JobState::Done);
        over.ended_at = Some(Timestamp(NOW.0 - SETTLE_MS + 1));
        assert_eq!(
            next(&approved, &[a.clone(), over.clone()], NOW, false),
            Step::Wait
        );
        over.ended_at = Some(Timestamp(NOW.0 - SETTLE_MS));
        assert_eq!(
            next(&approved, &[a.clone(), over.clone()], NOW, false),
            ids(&[1])
        );
        // The clock was set back: an end in the future must not hold the night.
        over.ended_at = Some(Timestamp(NOW.0 + 1));
        assert_eq!(next(&approved, &[a, over], NOW, false), ids(&[1]));
    }

    #[test]
    fn a_failed_job_holds_only_what_waits_for_it() {
        let failed = job(1, JobState::Failed);
        let mut after = job(2, JobState::Queued);
        after.spec.after = vec![JobId(1)];
        let free = job(3, JobState::Queued);
        let approved = list(&[&failed, &after, &free]);
        let mut all = [failed, after, free];
        assert_eq!(next(&approved, &all, NOW, false), ids(&[3]));
        all[2].state = JobState::Done;
        assert_eq!(
            next(&approved, &all, NOW, false),
            Step::End(JobListEndReason::Finished)
        );
    }

    #[test]
    fn a_job_waits_for_the_one_before_it() {
        let first = job(1, JobState::Queued);
        let mut second = job(2, JobState::Queued);
        second.spec.after = vec![JobId(1)];
        let approved = list(&[&second, &first]);
        assert_eq!(next(&approved, &[first, second], NOW, false), ids(&[1]));
    }

    #[test]
    fn a_job_that_failed_rests_while_the_others_go_on() {
        let mut again = job(1, JobState::Queued);
        let other = job(2, JobState::Queued);
        let approved = list(&[&again, &other]);
        again.retry_at = Some(Timestamp(NOW.0 + 1));
        assert_eq!(
            next(&approved, &[again.clone(), other.clone()], NOW, false),
            ids(&[2])
        );
        assert_eq!(next(&approved, &[again.clone()], NOW, false), Step::Wait);
        again.retry_at = Some(NOW);
        assert_eq!(next(&approved, &[again, other], NOW, false), ids(&[1, 2]));
    }

    #[test]
    fn it_ends_at_its_time_also_with_hands_off_or_a_running_job() {
        let approved = list(&[&job(1, JobState::Running)]);
        let all = [job(1, JobState::Running)];
        let before = Timestamp(approved.ends_at.0 - 1);
        assert_eq!(next(&approved, &all, before, false), Step::Wait);
        for hands_off in [true, false] {
            assert_eq!(
                next(&approved, &all, approved.ends_at, hands_off),
                Step::End(JobListEndReason::Time)
            );
        }
    }

    #[test]
    fn a_start_that_was_cut_short_ends_the_list_but_an_old_one_does_not() {
        let a = job(1, JobState::Queued);
        let approved = list(&[&a]);
        let mut held = job(2, JobState::Blocked);
        held.needs_accept = true;
        held.started_at = Some(Timestamp(600_000));
        assert_eq!(
            next(&approved, &[a.clone(), held.clone()], NOW, false),
            Step::End(JobListEndReason::Unsure)
        );
        held.started_at = Some(Timestamp(400_000));
        assert_eq!(next(&approved, &[a, held], NOW, false), ids(&[1]));
    }
}
