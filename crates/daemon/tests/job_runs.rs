//! Retries, the time limit and the choice of GPU (J3).

#![allow(clippy::unwrap_used)]

mod job_support;

use daemon::jobs::Stop;
use job_support::*;
use protocol::{Job, JobId, JobSpec, JobState, ListedJob, Timestamp};
use std::sync::atomic::Ordering;

const HOUR: i64 = 3_600_000;

fn again(name: &str, retries: u32) -> JobSpec {
    JobSpec {
        retries: Some(retries),
        ..spec(name)
    }
}

fn limited(name: &str, limit: i64) -> JobSpec {
    JobSpec {
        time_limit_ms: Some(limit),
        retries: Some(3),
        ..spec(name)
    }
}

impl Setup {
    async fn later(&self, ms: i64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
        self.jobs.tick().await.unwrap();
    }

    async fn approve(&self, ids: &[JobId], hours: i64) {
        let listed = ids
            .iter()
            .map(|id| ListedJob {
                job_id: *id,
                fingerprint: self.shown(*id).fingerprint.unwrap(),
            })
            .collect();
        let end = Timestamp(self.now.load(Ordering::SeqCst) + hours * HOUR);
        self.jobs.approve_list(listed, end, &owner()).await.unwrap();
        self.jobs.tick().await.unwrap();
    }

    /// The queue started this Job; its command begins, takes `ms` and ends.
    async fn run_for(&self, id: JobId, ms: i64, code: i32) -> Job {
        assert_eq!(self.shown(id).state, JobState::Starting);
        let session = self.shown(id).session_id.unwrap();
        self.report_started(id, session).await;
        self.now.fetch_add(ms, Ordering::SeqCst);
        self.end(session, code).await;
        self.shown(id)
    }

    /// The shell shows its first prompt, and gets the Job's line typed.
    async fn typed(&self, id: JobId) -> String {
        let session = self.shown(id).session_id.unwrap();
        let request = self.fake.spawn_request(session).unwrap();
        let nonce = &request
            .env
            .iter()
            .find(|(key, _)| key == "SENTINAL_OSC_NONCE")
            .unwrap()
            .1;
        let prompt = format!("\x1b]133;A;sentinal={nonce}\x07");
        self.fake.output(session, prompt.as_bytes()).unwrap();
        for _ in 0..200 {
            let typed = self.fake.input(session).unwrap();
            if typed.ends_with(b"\n") || typed.ends_with(b"\r") {
                return String::from_utf8(typed).unwrap();
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        panic!("nothing was typed");
    }

    fn audit(&self) -> String {
        std::fs::read_to_string(self.dir.join("job-audit.jsonl")).unwrap()
    }
}

#[tokio::test]
async fn a_failed_job_of_a_list_is_tried_again_while_the_others_go_on() {
    let s = setup("retry-list");
    let a = s.add(again("a", 1)).await;
    let b = s.add(spec("b")).await;
    let mut last = spec("after a");
    last.after = vec![a];
    let c = s.add(last).await;
    s.approve(&[a, b, c], 12).await;

    let job = s.run_for(a, HOUR, 3).await;
    assert_eq!(job.state, JobState::Queued);
    assert!(job.reasons[0].contains("code 3"), "{:?}", job.reasons);
    assert_eq!(job.runs.len(), 1);
    assert_eq!(s.shown(c).state, JobState::Queued, "it still waits for a");
    s.later(9_999).await;
    assert_eq!(
        s.shown(b).state,
        JobState::Queued,
        "the GPU gets time to clear"
    );
    s.later(1).await;
    s.run_for(b, HOUR, 0).await;
    s.later(10_000).await;

    let first = s.shown(a).runs[0].session_id;
    let job = s.run_for(a, HOUR, 0).await;
    assert_eq!(job.state, JobState::Done);
    assert_eq!(job.runs.len(), 2);
    assert_eq!(job.runs[0].session_id, first);
    assert_eq!(job.runs[0].exit_code, Some(3));
    assert_ne!(job.session_id, first, "a new Session for each run");
    assert_eq!(job.runs[1].reason, None);
    s.later(10_000).await;
    assert_eq!(s.shown(c).state, JobState::Starting);
    assert!(s.audit().contains("WILL_RETRY"));
}

#[tokio::test]
async fn retries_run_out_and_an_immediate_failure_gets_none() {
    let s = setup("retry-out");
    let a = s.add(again("a", 1)).await;
    let quick = s.add(again("quick", 5)).await;
    s.approve(&[a, quick], 12).await;
    s.run_for(a, HOUR, 1).await;
    s.later(10_000).await;
    assert_eq!(s.run_for(quick, 29_999, 1).await.state, JobState::Failed);
    s.later(60_000).await;
    let job = s.run_for(a, HOUR, 1).await;
    assert_eq!((job.state, job.runs.len()), (JobState::Failed, 2));
    s.later(2 * HOUR).await;
    assert_eq!(s.shown(a).state, JobState::Failed);
}

#[tokio::test]
async fn the_end_of_the_list_is_the_end_of_its_retries() {
    let s = setup("retry-end");
    let a = s.add(again("a", 3)).await;
    s.approve(&[a], 2).await;
    s.run_for(a, HOUR, 1).await;
    s.later(HOUR).await;
    let job = s.shown(a);
    assert_eq!(job.state, JobState::Failed, "its time is over");
    assert_eq!(job.exit_code, Some(1));
    assert!(job
        .reasons
        .iter()
        .any(|reason| reason.contains("not tried again")));

    let b = s.add(again("b", 3)).await;
    s.approve(&[b], 2).await;
    let session = s.shown(b).session_id.unwrap();
    s.report_started(b, session).await;
    s.later(3 * HOUR).await;
    s.end(session, 1).await;
    assert_eq!(
        s.shown(b).state,
        JobState::Failed,
        "it ended after the list"
    );

    // Another list replaces the one that started c.
    let c = s.add(again("c", 3)).await;
    let d = s.add(spec("d")).await;
    s.later(10_000).await;
    s.approve(&[c], 12).await;
    let session = s.shown(c).session_id.unwrap();
    s.report_started(c, session).await;
    s.approve(&[d], 12).await;
    s.now.fetch_add(HOUR, Ordering::SeqCst);
    s.end(session, 1).await;
    let job = s.shown(c);
    assert_eq!(job.state, JobState::Failed, "its approval is over");
}

#[tokio::test]
async fn a_job_started_by_hand_is_tried_again_unless_hands_off_or_forgotten() {
    let s = setup("retry-hand");
    let a = s.add(again("a", 2)).await;
    let session = s.start(a).await;
    s.now.fetch_add(HOUR, Ordering::SeqCst);
    s.end(session, 1).await;
    assert_eq!(s.awake.load(Ordering::SeqCst), 1, "it waits, awake");
    s.later(59_999).await;
    assert_eq!(s.shown(a).state, JobState::Queued);

    s.jobs.set_hands_off(true, &owner()).await.unwrap();
    s.later(HOUR).await;
    assert_eq!(s.shown(a).state, JobState::Queued, "hands off");
    s.jobs.set_hands_off(false, &owner()).await.unwrap();
    s.later(1).await;
    s.run_for(a, HOUR, 1).await;

    // The Machine was off for a day: nobody expects that start any more.
    s.now.fetch_add(24 * HOUR, Ordering::SeqCst);
    let later = s.jobs_again();
    later.tick().await.unwrap();
    assert_eq!(s.shown(a).state, JobState::Failed);
}

#[tokio::test]
async fn a_run_somebody_ended_is_not_tried_again() {
    let s = setup("retry-killed");
    let a = s.add(again("a", 3)).await;
    let session = s.start(a).await;
    s.now.fetch_add(HOUR, Ordering::SeqCst);
    s.sessions.kill(session).unwrap();
    s.jobs.tick().await.unwrap();
    assert_eq!(s.shown(a).state, JobState::Failed);

    let b = s.add(again("b", 3)).await;
    let session = s.start(b).await;
    s.now.fetch_add(HOUR, Ordering::SeqCst);
    s.end(session, 1).await;
    s.jobs.cancel(b, &owner()).await.unwrap();
    s.later(2 * HOUR).await;
    assert_eq!(s.shown(b).state, JobState::Cancelled);
}

#[tokio::test]
async fn changed_code_holds_a_retry_and_accepting_starts_nothing() {
    let s = setup("retry-code");
    let work = s.dir.join("work");
    let git = |args: &[&str]| {
        let done = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(&work)
            .output()
            .unwrap();
        assert!(done.status.success());
    };
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "one"]);
    let a = s.add(again("a", 3)).await;
    let session = s.start(a).await;
    s.now.fetch_add(HOUR, Ordering::SeqCst);
    s.end(session, 1).await;
    git(&["commit", "-q", "--allow-empty", "-m", "two"]);
    s.later(60_000).await;
    assert_eq!(s.shown(a).state, JobState::Blocked);
    s.jobs.accept(a, &owner()).await.unwrap();
    s.later(HOUR).await;
    assert_eq!(s.shown(a).state, JobState::Queued);
}

#[tokio::test]
async fn a_job_is_stopped_at_its_limit_step_by_step_also_after_a_restart() {
    let s = setup("limit");
    let a = s.add(limited("a", 2 * HOUR)).await;
    let session = s.start(a).await;
    s.later(2 * HOUR - 1).await;
    assert!(s.told.lock().unwrap().is_empty());
    s.jobs.set_hands_off(true, &owner()).await.unwrap();
    s.later(1).await;
    assert!(s.told.lock().unwrap().is_empty(), "hands off stops nothing");
    s.jobs.set_hands_off(false, &owner()).await.unwrap();
    s.later(2_000).await;
    s.later(2_000).await;
    assert_eq!(*s.told.lock().unwrap(), [Stop::Ask], "asked once");
    assert!(s.shown(a).stopping_at.is_some());

    let after_restart = s.jobs_again();
    s.now.fetch_add(28_000, Ordering::SeqCst);
    after_restart.tick().await.unwrap();
    after_restart.tick().await.unwrap();
    assert_eq!(*s.told.lock().unwrap(), [Stop::Ask, Stop::Insist]);
    s.now.fetch_add(10_000, Ordering::SeqCst);
    after_restart.tick().await.unwrap();
    assert_eq!(s.told.lock().unwrap().last(), Some(&Stop::Force));

    // It saved its work and said all was well; a worker of it is still there.
    s.left.lock().unwrap().push("python (PID 9)".into());
    s.end(session, 0).await;
    assert_eq!(s.shown(a).state, JobState::Finishing);
    s.left.lock().unwrap().clear();
    s.later(2_000).await;
    let job = s.shown(a);
    assert_eq!(job.state, JobState::Failed, "and it is not tried again");
    assert_eq!(job.reasons, ["It was stopped at its limit of 2 h."]);
    assert_eq!(job.stopping_at, None);
    assert_eq!(s.audit().matches("TIME_LIMIT").count(), 1);
}

#[tokio::test]
async fn a_process_left_behind_is_stopped_at_the_limit_too() {
    let s = setup("limit-left");
    let a = s.add(limited("a", HOUR)).await;
    let session = s.start(a).await;
    s.left.lock().unwrap().push("python (PID 9)".into());
    s.end(session, 0).await;
    assert_eq!(s.shown(a).state, JobState::Finishing);
    s.later(HOUR).await;
    assert_eq!(*s.told.lock().unwrap(), [Stop::Ask]);
}

#[tokio::test]
async fn a_job_gets_the_gpu_with_room_where_there_are_two() {
    let s = setup("gpu");
    let needs = |name: &str| JobSpec {
        gpu_memory_bytes: Some(20 * GB),
        ..spec(name)
    };
    let one = s.add(needs("one")).await;
    let session = s.press_start(one).await;
    let line = s.typed(one).await;
    assert!(
        line.contains("private-flag") && !line.contains("CUDA"),
        "{line}"
    );
    s.report_started(one, session).await;
    s.end(session, 0).await;

    *s.used.lock().unwrap() = 20 * GB;
    *s.second.lock().unwrap() = Some(GB);
    let two = s.add(needs("two")).await;
    s.approve(&[two], 1).await;
    s.later(10_000).await;
    let line = s.typed(two).await;
    assert!(line.contains("CUDA_DEVICE_ORDER=PCI_BUS_ID"), "{line}");
    assert!(line.contains("CUDA_VISIBLE_DEVICES=1"), "{line}");
    assert_eq!(s.shown(two).notes, ["Uses GPU 1."]);
}
