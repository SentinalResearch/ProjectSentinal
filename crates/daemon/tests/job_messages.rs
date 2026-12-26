//! What a Machine writes to the owner about its Jobs (J3.3).

#![allow(clippy::unwrap_used)]

mod job_support;

use job_support::*;
use protocol::{
    ClientRequest, JobAnswer, JobId, JobMessages, JobQuestionKind, JobSpec, JobState, ListedJob,
    NotificationFacts, Timestamp,
};
use std::sync::atomic::Ordering;

const MIN: i64 = 60_000;
const HOUR: i64 = 60 * MIN;
const DAY: i64 = 24 * HOUR;

fn waits(ready: u32, attention: u32) -> NotificationFacts {
    NotificationFacts::JobsWaiting { ready, attention }
}

fn ended(done: u32, failed: u32) -> NotificationFacts {
    NotificationFacts::JobsReport {
        done,
        failed,
        running: 0,
        unfinished: 0,
        waiting: Vec::new(),
        more_waiting: 0,
    }
}

impl Setup {
    /// This Machine's clock shows this time of this day.
    async fn clock(&self, day: i64, time: i64) {
        self.now.store(day * DAY + time, Ordering::SeqCst);
        self.jobs.tick().await.unwrap();
    }

    async fn later(&self, ms: i64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
        self.jobs.tick().await.unwrap();
    }

    fn said(&self) -> Vec<NotificationFacts> {
        let said = std::mem::take(&mut *self.messages.lock().unwrap());
        said.into_iter().map(|message| message.facts).collect()
    }

    async fn ask(&self, request: ClientRequest) {
        self.jobs.answer(request, &owner()).await.unwrap();
    }

    async fn approve(&self, ids: &[JobId], hours: i64) {
        let jobs = ids
            .iter()
            .map(|id| ListedJob {
                job_id: *id,
                fingerprint: self.shown(*id).fingerprint.unwrap(),
            })
            .collect();
        let ends_at = Timestamp(self.now.load(Ordering::SeqCst) + hours * HOUR);
        self.ask(ClientRequest::ApproveJobList { jobs, ends_at })
            .await;
        self.jobs.tick().await.unwrap();
    }

    async fn run_through(&self, id: JobId, code: i32) {
        let session = self.shown(id).session_id.unwrap();
        self.report_started(id, session).await;
        self.end(session, code).await;
        self.later(10_000).await;
    }

    async fn times(&self, messages: JobMessages) {
        self.ask(ClientRequest::SetJobMessages { messages }).await;
    }
}

#[tokio::test]
async fn the_evening_word_comes_once_and_only_when_jobs_wait() {
    let s = setup("evening");
    s.clock(1, 21 * HOUR).await;
    assert_eq!(s.said(), [], "an empty queue sends nothing");
    s.add(spec("a")).await;
    let gone = s
        .add(JobSpec {
            inputs: vec!["not-there".into()],
            ..spec("b")
        })
        .await;
    s.clock(1, 21 * HOUR + MIN).await;
    assert_eq!(s.said(), [], "that evening was dealt with");
    s.clock(2, 21 * HOUR - 1).await;
    assert_eq!(s.said(), []);
    s.clock(2, 21 * HOUR + 1).await;
    s.later(MIN).await;
    assert_eq!(s.said(), [waits(1, 1)]);
    let again = s.jobs_again();
    again.tick().await.unwrap();
    assert_eq!(s.said(), [], "nor again after a restart");

    s.clock(3, 22 * HOUR).await;
    assert_eq!(s.said(), [], "a missed evening is not caught up on");
    s.jobs.cancel(gone, &owner()).await.unwrap();
    s.times(JobMessages {
        evening: Some(20 * 60),
        ..JobMessages::default()
    })
    .await;
    s.clock(4, 20 * HOUR).await;
    assert_eq!(s.said(), [waits(1, 0)]);
    s.times(JobMessages {
        evening: None,
        ..JobMessages::default()
    })
    .await;
    s.clock(5, 21 * HOUR).await;
    assert_eq!(s.said(), []);
}

#[tokio::test]
async fn an_approved_list_is_reported_in_the_morning_and_not_before() {
    let s = setup("morning");
    s.clock(1, 20 * HOUR).await;
    let a = s.add(spec("a")).await;
    let b = s.add(spec("b")).await;
    let held = s.add(spec("train-vision")).await;
    s.approve(&[a, b, held], 12).await;
    s.clock(1, 21 * HOUR).await;
    assert_eq!(s.said(), [], "a list is approved, so nothing is asked");
    s.run_through(a, 0).await;
    s.run_through(b, 1).await;
    // The third began, and Sentinal stopped before it knew.
    let mut job = s.store.job(held).unwrap().unwrap();
    s.sessions.kill(job.session_id.unwrap()).unwrap();
    (job.state, job.needs_accept) = (JobState::Blocked, true);
    job.session_id = None;
    s.store.update_job(&job).unwrap();
    s.clock(2, 7 * HOUR).await;
    assert_eq!(s.said(), []);
    // It slept at eight.
    s.clock(2, 10 * HOUR).await;
    assert_eq!(
        s.said(),
        [NotificationFacts::JobsReport {
            done: 1,
            failed: 1,
            running: 0,
            unfinished: 0,
            waiting: vec!["train-vision".into()],
            more_waiting: 0,
        }]
    );
    s.later(MIN).await;
    s.clock(3, 8 * HOUR).await;
    assert_eq!(s.said(), [], "the next morning has no news");
}

#[tokio::test]
async fn a_list_over_several_days_reports_each_morning_what_is_new() {
    let s = setup("days");
    s.clock(1, 20 * HOUR).await;
    let a = s.add(spec("a")).await;
    let b = s.add(spec("b")).await;
    s.approve(&[a, b], 48).await;
    s.run_through(a, 0).await;
    let session = s.shown(b).session_id.unwrap();
    s.report_started(b, session).await;
    s.clock(2, 8 * HOUR).await;
    let NotificationFacts::JobsReport { done, running, .. } = s.said().remove(0) else {
        panic!("no summary");
    };
    assert_eq!((done, running), (1, 1));
    s.later(MIN).await;
    s.end(session, 0).await;
    s.clock(3, 8 * HOUR).await;
    assert_eq!(s.said(), [ended(1, 0)]);
}

#[tokio::test]
async fn a_job_the_owner_started_by_hand_is_not_in_the_summary() {
    let s = setup("by-hand");
    s.clock(1, 20 * HOUR).await;
    let a = s.add(spec("a")).await;
    let session = s.start(a).await;
    s.end(session, 0).await;
    s.clock(2, 8 * HOUR).await;
    assert_eq!(s.said(), []);
}

#[tokio::test]
async fn at_its_limit_a_job_that_asks_first_waits_for_the_answer() {
    for answer in [JobAnswer::KeepRunning, JobAnswer::StopNow] {
        let s = setup(&format!("limit-{answer:?}"));
        s.clock(1, 12 * HOUR).await;
        let id = s
            .add(JobSpec {
                ask_first: true,
                time_limit_ms: Some(HOUR),
                ..spec("train")
            })
            .await;
        let session = s.start(id).await;
        s.later(HOUR).await;
        let question = s.shown(id).question.unwrap();
        assert_eq!(question.kind, JobQuestionKind::TimeLimit);
        assert!(question.text[0].contains("1 h"), "{:?}", question.text);
        assert_eq!(s.said(), [], "the owner may be looking at it");
        s.later(30_000).await;
        s.later(30_000).await;
        let told = std::mem::take(&mut *s.messages.lock().unwrap());
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].label.as_deref(), Some("train"));
        assert!(s.told.lock().unwrap().is_empty(), "nothing was stopped");

        s.ask(ClientRequest::AnswerJob {
            job_id: id,
            question_id: question.id,
            answer,
        })
        .await;
        s.later(HOUR).await;
        assert!(s.shown(id).question.is_none());
        let stopped = !s.told.lock().unwrap().is_empty();
        assert_eq!(stopped, answer == JobAnswer::StopNow);
        s.end(session, 0).await;
        let expected = if stopped {
            JobState::Failed
        } else {
            JobState::Done
        };
        assert_eq!(s.shown(id).state, expected);
    }
}

#[tokio::test]
async fn a_question_is_gone_with_its_run() {
    let s = setup("gone");
    s.clock(1, 12 * HOUR).await;
    let id = s
        .add(JobSpec {
            ask_first: true,
            time_limit_ms: Some(HOUR),
            ..spec("train")
        })
        .await;
    let session = s.start(id).await;
    s.later(HOUR).await;
    assert!(s.shown(id).question.is_some());
    s.end(session, 0).await;
    let job = s.shown(id);
    assert_eq!((job.state, job.question), (JobState::Done, None));
    s.later(MIN).await;
    assert_eq!(s.said(), []);
}

#[tokio::test]
async fn a_machine_that_stays_taken_is_mentioned_once() {
    let s = setup("still");
    s.clock(1, 12 * HOUR).await;
    s.times(JobMessages {
        remind_after: Some(90),
        ..JobMessages::default()
    })
    .await;
    s.ask(ClientRequest::TakeMachine).await;
    s.later(MIN).await;
    s.later(89 * MIN).await;
    assert_eq!(s.said(), []);
    s.later(MIN).await;
    s.later(MIN).await;
    assert_eq!(
        s.said(),
        [NotificationFacts::MachineStillTaken { minutes: 90 }]
    );
    let notes = s.jobs.queue().unwrap().in_use.unwrap().notes;
    assert!(notes[0].contains("1 h 30 min"), "{notes:?}");
}
