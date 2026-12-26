//! The approved list (J3): it runs in order, by itself, and nothing else does.

#![allow(clippy::unwrap_used)]

mod job_support;

use daemon::jobs::{JobError, Jobs};
use job_support::*;
use protocol::{
    JobId, JobListEndReason, JobSpec, JobState, ListedJob, SessionId, SessionState, Timestamp,
};
use std::sync::atomic::Ordering;

const HOUR: i64 = 3_600_000;

impl Setup {
    fn seen(&self, ids: &[JobId]) -> Vec<ListedJob> {
        ids.iter()
            .map(|id| ListedJob {
                job_id: *id,
                fingerprint: self.shown(*id).fingerprint.unwrap(),
            })
            .collect()
    }

    fn at(&self, after: i64) -> Timestamp {
        Timestamp(self.now.load(Ordering::SeqCst) + after)
    }

    async fn approve(&self, ids: &[JobId]) -> Result<(), JobError> {
        self.jobs
            .approve_list(self.seen(ids), self.at(HOUR), &owner())
            .await
    }

    fn state(&self, id: JobId) -> JobState {
        self.shown(id).state
    }

    fn ended(&self) -> Option<JobListEndReason> {
        let list = self.jobs.queue().unwrap().list.unwrap();
        list.ended.map(|end| end.reason)
    }

    /// Time passes and the queue looks.
    async fn later(&self, ms: i64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
        self.jobs.tick().await.unwrap();
    }

    /// The queue started this Job: its command begins and ends.
    async fn run_through(&self, id: JobId, code: i32) {
        let session = self.shown(id).session_id.unwrap();
        self.report_started(id, session).await;
        self.end(session, code).await;
    }
}

#[tokio::test]
async fn an_approved_list_runs_in_order_past_a_failure() {
    let s = setup("list");
    let a = s.add(spec("a")).await;
    let b = s.add(spec("b")).await;
    let c = s.add(spec("c")).await;
    let other = s.add(spec("not approved")).await;
    s.jobs.tick().await.unwrap();
    assert_eq!(s.state(a), JobState::Queued, "nothing starts unasked");
    assert_eq!(s.awake.load(Ordering::SeqCst), 0);

    s.approve(&[b, a, c]).await.unwrap();
    s.jobs.tick().await.unwrap();
    assert_eq!(s.state(b), JobState::Starting);
    assert_eq!(s.awake.load(Ordering::SeqCst), 1, "it stays awake");
    s.later(60_000).await;
    assert_eq!(s.state(a), JobState::Queued, "one at a time");

    s.run_through(b, 1).await;
    assert_eq!(s.state(b), JobState::Failed);
    s.later(9_000).await;
    assert_eq!(s.state(a), JobState::Queued, "the GPU gets time to clear");
    s.later(1_000).await;
    assert_eq!(s.state(a), JobState::Starting);
    s.run_through(a, 0).await;
    s.later(10_000).await;
    s.run_through(c, 0).await;
    s.later(10_000).await;

    assert_eq!(s.ended(), Some(JobListEndReason::Finished));
    assert_eq!(s.state(other), JobState::Queued);
    assert_eq!(s.awake.load(Ordering::SeqCst), 0, "and may sleep again");
    let audit = std::fs::read_to_string(s.dir.join("job-audit.jsonl")).unwrap();
    let starts: Vec<serde_json::Value> = audit
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|line: &serde_json::Value| line["kind"] == "STARTED")
        .collect();
    assert_eq!(starts.len(), 3);
    assert!(starts.iter().all(|line| line["list_id"] == 1));
    assert!(starts.iter().all(|line| line.get("client_addr").is_none()));
    assert!(audit.contains("LIST_APPROVED") && audit.contains("LIST_ENDED"));
    assert!(!audit.contains("private-flag"));
}

#[tokio::test]
async fn a_list_that_is_not_what_the_owner_saw_is_refused_whole() {
    let s = setup("stale");
    let a = s.add(spec("a")).await;
    let b = s.add(spec("b")).await;
    let mut seen = s.seen(&[a, b]);
    seen[1].fingerprint = "something else".into();
    let end = s.at(HOUR);
    let refused = s.jobs.approve_list(seen, end, &owner()).await;
    assert!(matches!(refused, Err(JobError::OutOfDate)));

    let seen = s.seen(&[a, b]);
    s.jobs.cancel(b, &owner()).await.unwrap();
    let refused = s.jobs.approve_list(seen, end, &owner()).await;
    assert!(matches!(refused, Err(JobError::OutOfDate)));

    for end in [s.at(0), s.at(8 * 24 * HOUR)] {
        let refused = s.jobs.approve_list(s.seen(&[a]), end, &owner()).await;
        assert!(matches!(refused, Err(JobError::NotReady(_))));
    }
    s.jobs.tick().await.unwrap();
    assert_eq!(s.state(a), JobState::Queued);
    assert_eq!(s.jobs.queue().unwrap().list, None);
}

#[tokio::test]
async fn a_job_that_cannot_run_is_named_when_the_list_is_approved() {
    let s = setup("held");
    let input = s.dir.join("work/data.txt");
    std::fs::write(&input, "x").unwrap();
    let a = s
        .add(JobSpec {
            inputs: vec!["data.txt".into()],
            ..spec("train")
        })
        .await;
    std::fs::remove_file(&input).unwrap();
    let refused = s.approve(&[a]).await.unwrap_err().to_string();
    assert!(
        refused.contains("\"train\" cannot run") && refused.contains("data.txt"),
        "{refused}"
    );
}

#[tokio::test]
async fn busy_gpu_memory_is_waited_for_and_a_job_that_fits_goes_first() {
    let s = setup("gpu");
    let gpu = |name: &str, gb: u64| JobSpec {
        gpu_memory_bytes: Some(gb * GB),
        ..spec(name)
    };
    let big = s.add(gpu("big", 20)).await;
    let small = s.add(gpu("small", 4)).await;
    *s.used.lock().unwrap() = 14 * GB;
    s.approve(&[big, small]).await.unwrap();
    s.jobs.tick().await.unwrap();
    assert_eq!(
        (s.state(big), s.state(small)),
        (JobState::Queued, JobState::Starting)
    );
    s.run_through(small, 0).await;
    s.later(10_000).await;
    assert_eq!(s.state(big), JobState::Queued);
    assert!(s.shown(big).reasons[0].contains("llama-server"));

    *s.used.lock().unwrap() = 0;
    s.later(29_000).await;
    assert_eq!(s.state(big), JobState::Queued, "it looks every 30 seconds");
    s.later(1_000).await;
    assert_eq!(s.state(big), JobState::Starting);
}

#[tokio::test]
async fn an_input_that_goes_missing_holds_one_job_until_it_is_back() {
    let s = setup("missing");
    let input = s.dir.join("work/data.txt");
    std::fs::write(&input, "x").unwrap();
    let a = s
        .add(JobSpec {
            inputs: vec!["data.txt".into()],
            ..spec("a")
        })
        .await;
    let b = s.add(spec("b")).await;
    s.approve(&[a, b]).await.unwrap();
    std::fs::remove_file(&input).unwrap();
    s.jobs.tick().await.unwrap();
    assert_eq!(
        (s.state(a), s.state(b)),
        (JobState::Blocked, JobState::Starting)
    );
    s.run_through(b, 0).await;
    std::fs::write(&input, "x").unwrap();
    s.later(30_000).await;
    assert_eq!(s.state(a), JobState::Starting);
}

#[tokio::test]
async fn hands_off_starts_nothing_but_the_owner_still_can() {
    let s = setup("hands-off");
    let a = s.add(spec("a")).await;
    let b = s.add(spec("b")).await;
    s.jobs.set_hands_off(true, &owner()).await.unwrap();
    s.approve(&[a, b]).await.unwrap();
    s.later(60_000).await;
    assert_eq!(s.state(a), JobState::Queued);
    assert_eq!(s.awake.load(Ordering::SeqCst), 0);
    // It is still on after a restart.
    let again = s.jobs_again();
    again.recover().unwrap();
    again.tick().await.unwrap();
    assert!(again.queue().unwrap().hands_off);
    assert_eq!(s.state(a), JobState::Queued);

    let session = s.start(b).await;
    s.end(session, 0).await;
    s.jobs.set_hands_off(false, &owner()).await.unwrap();
    s.later(10_000).await;
    assert_eq!(s.state(a), JobState::Starting);
}

#[tokio::test]
async fn ending_the_list_leaves_the_running_job_alone() {
    let s = setup("end");
    let a = s.add(spec("a")).await;
    let b = s.add(spec("b")).await;
    s.approve(&[a, b]).await.unwrap();
    s.jobs.tick().await.unwrap();
    s.jobs.end_list(&owner()).await.unwrap();
    assert_eq!(s.ended(), Some(JobListEndReason::Stopped));
    assert_eq!(s.state(a), JobState::Starting);
    s.run_through(a, 0).await;
    s.later(60_000).await;
    assert_eq!(s.state(b), JobState::Queued);
    s.jobs.end_list(&owner()).await.unwrap();
}

#[tokio::test]
async fn the_end_time_passes_during_a_job() {
    let s = setup("time");
    let a = s.add(spec("a")).await;
    let b = s.add(spec("b")).await;
    s.approve(&[a, b]).await.unwrap();
    s.jobs.tick().await.unwrap();
    s.later(HOUR).await;
    assert_eq!(s.ended(), Some(JobListEndReason::Time));
    assert_eq!(s.state(a), JobState::Starting, "it goes on");
    s.run_through(a, 0).await;
    s.later(60_000).await;
    assert_eq!(s.state(b), JobState::Queued);
}

/// A daemon that starts now, on what the last one left behind.
async fn restarted(s: &Setup) -> Jobs {
    let jobs = s.jobs_again();
    jobs.recover().unwrap();
    jobs.tick().await.unwrap();
    jobs
}

fn sessions(s: &Setup) -> usize {
    s.sessions.list().unwrap().len()
}

#[tokio::test]
async fn a_restart_at_any_step_starts_nothing_twice() {
    // Before the first start: the list goes on.
    let s = setup("restart-before");
    let a = s.add(spec("a")).await;
    let b = s.add(spec("b")).await;
    s.approve(&[a, b]).await.unwrap();
    let jobs = restarted(&s).await;
    assert_eq!((s.state(a), sessions(&s)), (JobState::Starting, 1));

    // While it runs: it is followed, not started again.
    let session = s.shown(a).session_id.unwrap();
    s.report_started(a, session).await;
    drop(jobs);
    restarted(&s).await;
    assert_eq!((s.state(a), sessions(&s)), (JobState::Running, 1));

    // After it ended: the next one, once.
    s.end(session, 0).await;
    s.now.fetch_add(10_000, Ordering::SeqCst);
    restarted(&s).await;
    restarted(&s).await;
    assert_eq!((s.state(b), sessions(&s)), (JobState::Starting, 2));
}

#[tokio::test]
async fn a_start_cut_short_ends_the_list() {
    let s = setup("restart-unsure");
    let a = s.add(spec("a")).await;
    let b = s.add(spec("b")).await;
    s.approve(&[a, b]).await.unwrap();
    // The daemon stopped between "start it" and its terminal.
    let mut cut_short = s.store.job(a).unwrap().unwrap();
    cut_short.state = JobState::Starting;
    cut_short.started_at = Some(s.at(0));
    s.store.update_job(&cut_short).unwrap();
    restarted(&s).await;
    assert_eq!(s.ended(), Some(JobListEndReason::Unsure));
    assert_eq!(
        (s.state(a), s.state(b), sessions(&s)),
        (JobState::Blocked, JobState::Queued, 0)
    );
}

#[tokio::test]
async fn two_looks_at_once_start_one_job() {
    let s = setup("race");
    let a = s.add(spec("a")).await;
    let b = s.add(spec("b")).await;
    s.approve(&[a, b]).await.unwrap();
    let by = owner();
    let _ = tokio::join!(s.jobs.tick(), s.jobs.start(b, &by), s.jobs.tick());
    let running = [a, b].iter().filter(|id| s.state(**id).is_active()).count();
    assert_eq!((running, sessions(&s)), (1, 1));
}

#[tokio::test]
async fn a_new_approval_replaces_the_old_one() {
    let s = setup("replace");
    let a = s.add(spec("a")).await;
    let b = s.add(spec("b")).await;
    s.approve(&[a]).await.unwrap();
    s.approve(&[b]).await.unwrap();
    s.jobs.tick().await.unwrap();
    assert_eq!(
        (s.state(a), s.state(b)),
        (JobState::Queued, JobState::Starting)
    );
    let session: SessionId = s.shown(b).session_id.unwrap();
    assert_ne!(
        s.sessions.session(session).unwrap().state,
        SessionState::Failed
    );
}
