//! Pausing a Job and letting it go on (J4).

#![allow(clippy::unwrap_used)]

mod job_support;

use daemon::jobs::{JobError, Stop, Tell};
use job_support::*;
use protocol::{
    EventId, EventKind, Job, JobAnswer, JobId, JobListEndReason, JobQuestionKind, JobSpec,
    JobState, ListedJob, PauseHow, SessionId, Timestamp,
};
use std::{
    sync::atomic::Ordering,
    time::{Duration, SystemTime},
};

const MIN: i64 = 60_000;

fn resumable(name: &str) -> JobSpec {
    JobSpec {
        resume: Some("ls --resume".into()),
        checkpoints: Some("out".into()),
        ..spec(name)
    }
}

impl Setup {
    async fn later(&self, ms: i64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
        self.jobs.tick().await.unwrap();
    }

    fn at(&self) -> i64 {
        self.now.load(Ordering::SeqCst)
    }

    /// The program saves a checkpoint now.
    fn save(&self, name: &str) {
        self.save_as(name, 4);
    }

    fn save_as(&self, name: &str, bytes: usize) {
        let folder = self.dir.join("work/out");
        std::fs::create_dir_all(&folder).unwrap();
        let file = std::fs::File::create(folder.join(name)).unwrap();
        file.set_len(bytes as u64).unwrap();
        let at = SystemTime::UNIX_EPOCH + Duration::from_millis(self.at() as u64);
        file.set_modified(at).unwrap();
    }

    async fn pause(&self, id: JobId, how: PauseHow) -> Result<Job, JobError> {
        self.jobs.pause(id, how, &owner()).await?;
        Ok(self.shown(id))
    }

    async fn resume(&self, id: JobId) -> Result<Job, JobError> {
        self.jobs.resume(id, &owner()).await?;
        Ok(self.shown(id))
    }

    async fn answer(&self, id: JobId, answer: JobAnswer) -> Result<Job, JobError> {
        let question = self.shown(id).question.unwrap().id;
        self.jobs
            .answer_question(id, question, answer, &owner())
            .await?;
        Ok(self.shown(id))
    }

    /// Its output shows this step.
    fn shows(&self, session: SessionId, current: u64) {
        let id = self.store.next_event_id().unwrap();
        self.store
            .insert_event(&protocol::Event {
                id: EventId(id + 1_000_000),
                session_id: session,
                command_id: None,
                at: Timestamp(self.at()),
                kind: EventKind::ProgressUpdated {
                    current,
                    total: None,
                    unit: "step".into(),
                },
            })
            .unwrap();
    }

    fn told(&self) -> Vec<Stop> {
        std::mem::take(&mut *self.told.lock().unwrap())
    }

    /// A resumable Job that runs, saved, and was stopped to go on later.
    async fn paused(&self, spec: JobSpec) -> JobId {
        let id = self.add(spec).await;
        let session = self.start(id).await;
        self.now.fetch_add(30 * MIN, Ordering::SeqCst);
        self.save("a.pt");
        self.shows(session, 1_000);
        self.pause(id, PauseHow::Now).await.unwrap();
        self.end(session, 130).await;
        assert_eq!(self.shown(id).state, JobState::Paused);
        assert_eq!(self.told(), [Stop::Ask]);
        id
    }

    /// The command of a resumed Job begins.
    async fn goes_on(&self, id: JobId) -> SessionId {
        let session = self.shown(id).session_id.unwrap();
        let request = self.fake.spawn_request(session).unwrap();
        let nonce = &request
            .env
            .iter()
            .find(|(key, _)| key == "SENTINAL_OSC_NONCE")
            .unwrap()
            .1;
        let marks =
            format!("\x1b]7420;cmd=bHM=;sentinal={nonce}\x07\x1b]133;B;sentinal={nonce}\x07");
        self.fake.output(session, marks.as_bytes()).unwrap();
        for _ in 0..200 {
            let session = self.sessions.session(session).unwrap();
            if session.current_command.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        self.jobs.tick().await.unwrap();
        session
    }
}

#[tokio::test]
async fn a_frozen_job_is_woken_again_and_its_pause_does_not_count() {
    let s = setup("freeze");
    let mut limited = spec("a");
    limited.time_limit_ms = Some(60 * MIN);
    limited.gpu_memory_bytes = Some(GB);
    let id = s.add(limited).await;
    let other = s.add(spec("b")).await;
    let session = s.start(id).await;
    *s.used.lock().unwrap() = 20 * GB;
    *s.holder.lock().unwrap() = Some(session);
    s.later(10 * MIN).await;

    let options = s.shown(id).pause_options;
    assert_eq!(options.len(), 1, "it cannot resume: {options:?}");
    assert_eq!(options[0].keeps_bytes, Some(20 * GB));
    assert!(s.pause(id, PauseHow::Now).await.is_err());

    let job = s.pause(id, PauseHow::Freeze).await.unwrap();
    assert_eq!(job.state, JobState::Paused);
    let pause = job.pause.unwrap();
    assert_eq!(pause.holds_bytes, Some(20 * GB));
    assert_eq!(pause.processes.len(), 2);
    assert_eq!(*s.held.lock().unwrap(), [(Tell::Freeze, vec![100, 101])]);

    // It is still in memory, so nothing starts beside it, and no limit runs.
    s.later(90 * MIN).await;
    assert_eq!(s.shown(id).state, JobState::Paused);
    assert!(s.jobs.start(other, &owner()).await.is_err());
    assert_eq!(s.awake.load(Ordering::SeqCst), 0, "a paused Job may sleep");

    let job = s.resume(id).await.unwrap();
    assert_eq!((job.state, job.pause), (JobState::Running, None));
    assert_eq!(job.paused_ms, 90 * MIN);
    assert_eq!(s.held.lock().unwrap()[1], (Tell::Wake, vec![100, 101]));
    s.later(40 * MIN).await;
    assert_eq!(s.shown(id).stopping_at, None, "it worked for 50 minutes");
    s.later(10 * MIN).await;
    assert!(s.shown(id).stopping_at.is_some());
}

#[tokio::test]
async fn a_process_that_starts_during_the_freeze_is_frozen_too() {
    let s = setup("freeze-new");
    let id = s.add(spec("a")).await;
    s.start(id).await;
    *s.processes.lock().unwrap() = vec![
        vec![process(1), process(2)],
        vec![process(1), process(2), process(3)],
    ];
    let job = s.pause(id, PauseHow::Freeze).await.unwrap();
    assert_eq!(job.state, JobState::Paused);
    assert_eq!(
        *s.held.lock().unwrap(),
        [(Tell::Freeze, vec![1, 2]), (Tell::Freeze, vec![3])]
    );
}

#[tokio::test]
async fn a_job_that_never_stops_starting_processes_is_woken_and_runs_on() {
    let s = setup("freeze-fails");
    let id = s.add(spec("a")).await;
    s.start(id).await;
    *s.processes.lock().unwrap() = (1..20).map(|pid| vec![process(pid)]).collect();
    let job = s.pause(id, PauseHow::Freeze).await.unwrap();
    assert_eq!(job.state, JobState::Running);
    assert!(job.notes[0].contains("could not be frozen"));
    let held = s.held.lock().unwrap();
    let (last, frozen) = held.split_last().unwrap();
    let frozen: Vec<u32> = frozen.iter().flat_map(|(_, pids)| pids.clone()).collect();
    assert_eq!(*last, (Tell::Wake, frozen), "none is left behind");
}

#[tokio::test]
async fn a_restart_during_a_freeze_or_a_wake_finishes_it() {
    let s = setup("freeze-restart");
    let id = s.add(spec("a")).await;
    s.start(id).await;
    s.pause(id, PauseHow::Freeze).await.unwrap();
    let mut job = s.store.job(id).unwrap().unwrap();
    // Stopped after the first process was written down and frozen.
    job.state = JobState::Pausing;
    let pause = job.pause.as_mut().unwrap();
    pause.processes.truncate(1);
    pause.paused_at = None;
    s.store.update_job(&job).unwrap();
    let again = s.jobs_again();
    again.recover().unwrap();
    again.tick().await.unwrap();
    let mut job = s.shown(id);
    assert_eq!(job.state, JobState::Paused);
    assert_eq!(job.pause.as_ref().unwrap().processes.len(), 2);
    // Stopped after "wake it" was written down.
    job.state = JobState::Resuming;
    s.store.update_job(&job).unwrap();
    let again = s.jobs_again();
    again.recover().unwrap();
    again.tick().await.unwrap();
    assert_eq!(s.shown(id).state, JobState::Running);
    assert_eq!(
        s.held.lock().unwrap().last().unwrap(),
        &(Tell::Wake, vec![100, 101])
    );
}

#[tokio::test]
async fn ending_a_frozen_job_wakes_it_so_that_it_can_end() {
    let s = setup("freeze-end");
    let id = s.add(spec("a")).await;
    s.start(id).await;
    s.pause(id, PauseHow::Freeze).await.unwrap();
    s.jobs.cancel(id, &owner()).await.unwrap();
    assert_eq!(s.shown(id).state, JobState::Cancelled);
    assert_eq!(s.held.lock().unwrap().last().unwrap().0, Tell::Wake);

    // Its terminal closed by hand, or the Machine restarted.
    let id = s.add(spec("b")).await;
    let session = s.start(id).await;
    s.pause(id, PauseHow::Freeze).await.unwrap();
    s.sessions.kill(session).unwrap();
    s.jobs.tick().await.unwrap();
    assert_eq!(s.shown(id).state, JobState::Failed);
    assert_eq!(s.held.lock().unwrap().last().unwrap().0, Tell::Wake);
}

#[tokio::test]
async fn it_stops_after_the_next_complete_checkpoint_and_not_before() {
    let s = setup("checkpoint");
    let id = s.add(resumable("a")).await;
    let session = s.start(id).await;
    s.later(20 * MIN).await;
    s.save("a.pt");
    s.later(10 * MIN).await;
    let options = s.shown(id).pause_options;
    assert_eq!(options[0].how, PauseHow::AfterCheckpoint);
    assert_eq!(options[0].ready_in_ms, Some(10 * MIN));
    assert_eq!(options[1].loses_ms, Some(10 * MIN));

    let job = s.pause(id, PauseHow::AfterCheckpoint).await.unwrap();
    assert_eq!(job.state, JobState::Pausing);
    s.later(9 * MIN).await;
    assert_eq!(s.told(), [], "the old checkpoint is 19 minutes old");
    s.save("b.pt");
    s.later(6_000).await;
    assert_eq!(s.told(), [], "it may still be written");
    *s.writes.lock().unwrap() = Some(true);
    s.later(6_000).await;
    assert_eq!(s.told(), [], "a process has it open");
    *s.writes.lock().unwrap() = Some(false);
    s.later(6_000).await;
    assert_eq!(s.told(), [Stop::Ask]);
    s.later(6_000).await;
    assert_eq!(s.told(), [], "told once");

    // It saves once more, and ends with an error code. That is no failure.
    s.save("last.pt");
    s.end(session, 130).await;
    let job = s.shown(id);
    assert_eq!(job.state, JobState::Paused);
    assert_eq!(job.pause.unwrap().checkpoint.unwrap().path, "last.pt");
    assert!(job.runs[0].paused);
    assert!(s.pause(id, PauseHow::Freeze).await.is_err(), "it is paused");
}

#[tokio::test]
async fn a_checkpoint_from_just_before_is_as_good_as_the_next() {
    let s = setup("checkpoint-fresh");
    let mut with_term = resumable("a");
    with_term.stop_with_term = true;
    let id = s.add(with_term).await;
    s.start(id).await;
    s.later(20 * MIN).await;
    s.save("a.pt");
    s.later(30_000).await;
    s.pause(id, PauseHow::AfterCheckpoint).await.unwrap();
    assert_eq!(s.told(), [Stop::Insist], "it asked for TERM");
}

#[tokio::test]
async fn what_cannot_be_known_is_asked_and_a_late_answer_does_nothing() {
    let s = setup("checkpoint-unknown");
    let id = s.add(resumable("a")).await;
    s.start(id).await;
    s.later(20 * MIN).await;
    s.save("a.pt");
    *s.writes.lock().unwrap() = None;
    s.later(20_000).await;
    let job = s.pause(id, PauseHow::AfterCheckpoint).await.unwrap();
    let first = job.question.unwrap();
    assert_eq!(first.kind, JobQuestionKind::CheckpointUnknown);
    assert_eq!(s.told(), []);

    s.answer(id, JobAnswer::Wait).await.unwrap();
    s.later(MIN).await;
    assert_eq!(s.shown(id).question, None, "it was told to wait");
    s.later(10 * MIN).await;
    assert!(s.shown(id).question.unwrap().id > first.id);
    let late = s
        .jobs
        .answer_question(id, first.id, JobAnswer::StopNow, &owner())
        .await;
    assert!(matches!(late, Err(JobError::OldQuestion)));
    assert_eq!(s.told(), []);
    let job = s.answer(id, JobAnswer::KeepRunning).await.unwrap();
    assert_eq!((job.state, job.pause), (JobState::Running, None));
}

#[tokio::test]
async fn checkpoints_that_never_rest_are_asked_about() {
    let s = setup("checkpoint-restless");
    let id = s.add(resumable("a")).await;
    s.start(id).await;
    s.later(20 * MIN).await;
    s.pause(id, PauseHow::AfterCheckpoint).await.unwrap();
    for save in 0..27 {
        assert_eq!(s.shown(id).question, None, "after {save} saves");
        s.save(&format!("{save}.pt"));
        s.later(4_500).await;
    }
    // The folder is searched every few seconds, so the first may be seen late.
    s.save("last.pt");
    s.later(4_500).await;
    let question = s.shown(id).question.unwrap();
    assert!(question.text.join(" ").contains("kept changing"));
    assert_eq!(s.told(), []);
}

#[tokio::test]
async fn a_program_that_ignores_the_signal_is_ended_only_if_the_owner_says_so() {
    let s = setup("ignores");
    let id = s.add(resumable("a")).await;
    let session = s.start(id).await;
    s.later(20 * MIN).await;
    s.save("a.pt");
    s.pause(id, PauseHow::Now).await.unwrap();
    s.later(119_000).await;
    assert_eq!(s.shown(id).question, None, "it may be saving");
    assert!(s.resume(id).await.is_err(), "it was told to stop");
    s.later(1_000).await;
    let question = s.shown(id).question.unwrap();
    assert_eq!(question.kind, JobQuestionKind::DoesNotStop);
    s.answer(id, JobAnswer::Wait).await.unwrap();
    s.later(119_000).await;
    assert_eq!(s.shown(id).question, None);
    s.later(1_000).await;
    assert_eq!(s.told(), [Stop::Ask]);
    s.answer(id, JobAnswer::End).await.unwrap();
    assert_eq!(s.told(), [Stop::Force]);
    // The terminal ends first; a process outlives it for a moment.
    *s.left.lock().unwrap() = vec!["python (PID 9)".into()];
    s.end(session, -1).await;
    assert_eq!(s.shown(id).state, JobState::Pausing);
    s.left.lock().unwrap().clear();
    s.later(2_000).await;
    let job = s.shown(id);
    assert_eq!(job.state, JobState::Paused);
    assert!(job.notes.iter().any(|note| note.contains("may be damaged")));
}

#[tokio::test]
async fn how_it_ended_counts_when_it_ended_before_the_signal() {
    let s = setup("ended-first");
    for (code, state) in [(0, JobState::Done), (3, JobState::Failed)] {
        let id = s.add(resumable("a")).await;
        let session = s.start(id).await;
        s.pause(id, PauseHow::AfterCheckpoint).await.unwrap();
        s.end(session, code).await;
        assert_eq!(s.shown(id).state, state);
        assert_eq!(s.shown(id).pause, None);
    }
}

#[tokio::test]
async fn exit_zero_after_the_signal_is_done_only_with_a_new_proof() {
    let s = setup("exit-zero");
    for (written, state) in [(false, JobState::Paused), (true, JobState::Done)] {
        let mut with_proof = resumable("a");
        with_proof.proof = Some("model.bin".into());
        let id = s.add(with_proof).await;
        let session = s.start(id).await;
        s.later(20 * MIN).await;
        s.pause(id, PauseHow::Now).await.unwrap();
        if written {
            std::fs::write(s.dir.join("work/model.bin"), "x").unwrap();
        }
        s.end(session, 0).await;
        assert_eq!(s.shown(id).state, state);
        if state == JobState::Paused {
            s.jobs.cancel(id, &owner()).await.unwrap();
            assert_eq!(s.shown(id).runs.len(), 1, "one run, written down once");
        }
    }
}

#[tokio::test]
async fn it_goes_on_in_a_new_session_with_its_resume_command() {
    let s = setup("resume");
    let id = s.paused(resumable("a")).await;
    let first = s.shown(id).session_id;
    let other = s.add(spec("b")).await;
    // It made room.
    s.later(MIN).await;
    let session = s.start(other).await;
    assert!(s.resume(id).await.is_err(), "one Job at a time");
    s.end(session, 0).await;
    s.later(59 * MIN).await;

    let job = s.resume(id).await.unwrap();
    assert_eq!(job.state, JobState::Resuming);
    assert_ne!(job.session_id, first);
    let session = s.goes_on(id).await;
    assert_eq!(s.shown(id).state, JobState::Resuming, "nothing shown yet");
    s.shows(session, 0);
    s.later(5_000).await;
    assert_eq!(s.shown(id).state, JobState::Resuming, "a first 0 is common");
    s.shows(session, 1_010);
    s.later(5_000).await;
    let job = s.shown(id);
    assert_eq!((job.state, job.pause), (JobState::Running, None));
    assert_eq!(job.notes, Vec::<String>::new());
    assert_eq!(job.paused_ms, 60 * MIN);

    s.later(30 * MIN).await;
    s.end(session, 0).await;
    let job = s.shown(id);
    assert_eq!(job.state, JobState::Done);
    assert_eq!(job.runs.len(), 2);
    let again = s.add(resumable("again")).await;
    let usual = s.shown(again).usual_ms.unwrap();
    assert!((60 * MIN..61 * MIN).contains(&usual), "{usual}");
}

#[tokio::test]
async fn a_program_that_starts_from_the_beginning_is_noticed_and_not_stopped() {
    let s = setup("resume-lost");
    let id = s.paused(resumable("a")).await;
    s.later(MIN).await;
    s.resume(id).await.unwrap();
    let session = s.goes_on(id).await;
    s.shows(session, 12);
    s.later(2 * MIN).await;
    let job = s.shown(id);
    assert_eq!(job.state, JobState::Running);
    assert!(
        job.notes[0].contains("from the beginning"),
        "{:?}",
        job.notes
    );
}

#[tokio::test]
async fn a_missing_checkpoint_holds_it_until_the_owner_accepts() {
    let s = setup("resume-missing");
    let id = s.paused(resumable("a")).await;
    std::fs::remove_file(s.dir.join("work/out/a.pt")).unwrap();
    s.later(MIN).await;
    assert!(s.resume(id).await.is_err());
    let job = s.shown(id);
    assert_eq!((job.state, job.needs_accept), (JobState::Paused, true));
    assert!(job.reasons[0].contains("a.pt"));
    s.jobs.accept(id, &owner()).await.unwrap();
    assert_eq!(s.shown(id).state, JobState::Paused, "it starts nothing");
    assert_eq!(s.resume(id).await.unwrap().state, JobState::Resuming);
}

#[tokio::test]
async fn a_resume_cut_short_is_held_and_never_repeated() {
    let s = setup("resume-unsure");
    let id = s.paused(resumable("a")).await;
    let mut job = s.store.job(id).unwrap().unwrap();
    // As written before its terminal was opened.
    job.state = JobState::Resuming;
    job.session_id = None;
    job.resumed_at = Some(Timestamp(s.at()));
    s.store.update_job(&job).unwrap();
    let again = s.jobs_again();
    again.recover().unwrap();
    again.tick().await.unwrap();
    let job = s.shown(id);
    assert_eq!((job.state, job.needs_accept), (JobState::Paused, true));
    assert!(s.resume(id).await.is_err());
    s.jobs.accept(id, &owner()).await.unwrap();
    assert!(!s.shown(id).needs_accept);
}

#[tokio::test]
async fn a_restart_after_the_signal_does_not_send_it_twice() {
    let s = setup("signal-restart");
    let id = s.add(resumable("a")).await;
    let session = s.start(id).await;
    s.later(20 * MIN).await;
    s.save("a.pt");
    s.pause(id, PauseHow::Now).await.unwrap();
    let again = s.jobs_again();
    again.recover().unwrap();
    again.tick().await.unwrap();
    assert_eq!(s.told(), [Stop::Ask]);
    s.fake.exit(session, 130).unwrap();
    s.sessions_end(session).await;
    again.tick().await.unwrap();
    assert_eq!(s.shown(id).state, JobState::Paused);
}

#[tokio::test]
async fn a_list_goes_on_beside_a_paused_job_and_waits_for_it() {
    let s = setup("pause-list");
    let a = s.add(resumable("a")).await;
    let b = s.add(spec("b")).await;
    let mut third = spec("after a");
    third.after = vec![a];
    let c = s.add(third).await;
    let listed = [a, b, c]
        .iter()
        .map(|id| ListedJob {
            job_id: *id,
            fingerprint: s.shown(*id).fingerprint.unwrap(),
        })
        .collect();
    let end = Timestamp(s.at() + 600 * MIN);
    s.jobs.approve_list(listed, end, &owner()).await.unwrap();
    s.jobs.tick().await.unwrap();
    let session = s.shown(a).session_id.unwrap();
    s.report_started(a, session).await;
    s.later(20 * MIN).await;
    s.save("a.pt");
    s.pause(a, PauseHow::Now).await.unwrap();
    s.end(session, 130).await;
    assert_eq!(s.shown(b).state, JobState::Queued, "the GPU gets time");
    s.later(10_000).await;
    let session = s.shown(b).session_id.unwrap();
    s.report_started(b, session).await;
    s.end(session, 0).await;
    s.later(10_000).await;
    assert_eq!(s.shown(c).state, JobState::Queued);
    assert_eq!(s.jobs.queue().unwrap().list.unwrap().ended, None);
    s.later(600 * MIN).await;
    let list = s.jobs.queue().unwrap().list.unwrap();
    assert_eq!(list.ended.unwrap().reason, JobListEndReason::Time);
    assert_eq!(s.shown(a).state, JobState::Paused, "it waits for the owner");
}
