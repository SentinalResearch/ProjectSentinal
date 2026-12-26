//! "I'm using this" and "I'm done" (J4).

#![allow(clippy::unwrap_used)]

mod job_support;

use daemon::jobs::{Stop, Tell};
use job_support::*;
use protocol::{
    ClientRequest, Job, JobAnswer, JobId, JobSpec, JobState, ListedJob, MachineUse,
    MachineUseSettings, MachineUseState, SessionId, Timestamp,
};
use std::{
    sync::atomic::Ordering,
    time::{Duration, SystemTime},
};

const MIN: i64 = 60_000;

fn training(name: &str) -> JobSpec {
    JobSpec {
        resume: Some("ls --resume".into()),
        checkpoints: Some("out".into()),
        gpu_memory_bytes: Some(16 * GB),
        ..spec(name)
    }
}

fn no_resume(name: &str) -> JobSpec {
    JobSpec {
        resume: None,
        ..training(name)
    }
}

impl Setup {
    async fn later(&self, ms: i64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
        self.jobs.tick().await.unwrap();
    }

    fn save(&self, name: &str) {
        let folder = self.dir.join("work/out");
        std::fs::create_dir_all(&folder).unwrap();
        let file = std::fs::File::create(folder.join(name)).unwrap();
        file.set_len(4).unwrap();
        let at = Duration::from_millis(self.now.load(Ordering::SeqCst) as u64);
        file.set_modified(SystemTime::UNIX_EPOCH + at).unwrap();
    }

    async fn choose(&self, needs: Option<u64>) {
        let settings = MachineUseSettings {
            recipe_id: Some("coder".into()),
            gpu_memory_bytes: needs.map(|gb| gb * GB),
            ..MachineUseSettings::default()
        };
        self.ask(ClientRequest::SetMachineUse { settings }).await;
    }

    async fn ask(&self, request: ClientRequest) {
        self.jobs.answer(request, &owner()).await.unwrap();
    }

    async fn take(&self) {
        self.ask(ClientRequest::TakeMachine).await;
    }

    async fn done(&self) {
        self.ask(ClientRequest::GiveBackMachine).await;
    }

    fn in_use(&self) -> Option<MachineUse> {
        self.jobs.queue().unwrap().in_use
    }

    fn is(&self) -> Option<MachineUseState> {
        self.in_use().map(|in_use| in_use.state)
    }

    fn told(&self) -> Vec<Stop> {
        std::mem::take(&mut *self.told.lock().unwrap())
    }

    /// Its processes hold the GPU, or nobody does.
    fn holds(&self, session: Option<SessionId>, gb: u64) {
        *self.holder.lock().unwrap() = session;
        *self.used.lock().unwrap() = gb * GB;
    }

    /// A Job on the GPU that saved after 20 and 40 minutes; now it is 55.
    async fn trains(&self, spec: JobSpec) -> (JobId, SessionId) {
        let id = self.add(spec).await;
        let session = self.start(id).await;
        self.holds(Some(session), 16);
        self.later(20 * MIN).await;
        self.save("a.pt");
        self.later(20 * MIN).await;
        self.save("b.pt");
        self.later(15 * MIN).await;
        (id, session)
    }

    async fn answer_job(&self, id: JobId, answer: JobAnswer) -> Job {
        let question_id = self.shown(id).question.unwrap().id;
        self.ask(ClientRequest::AnswerJob {
            job_id: id,
            question_id,
            answer,
        })
        .await;
        self.shown(id)
    }

    async fn ends(&self, session: SessionId, code: i32) {
        self.holds(None, 0);
        self.end(session, code).await;
    }

    async fn model_command(&self, session: SessionId) -> String {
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
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("nothing was typed");
    }
}

#[tokio::test]
async fn a_training_run_steps_aside_and_goes_on_afterwards() {
    let s = setup("use");
    s.choose(Some(14)).await;
    let (id, session) = s.trains(training("train")).await;
    let next = s.add(spec("next")).await;
    let listed = ListedJob {
        job_id: next,
        fingerprint: s.shown(next).fingerprint.unwrap(),
    };
    let end = Timestamp(s.now.load(Ordering::SeqCst) + 600 * MIN);
    s.jobs
        .approve_list(vec![listed], end, &owner())
        .await
        .unwrap();

    // The next checkpoint is 5 minutes away, so nobody is asked.
    s.take().await;
    s.take().await;
    assert_eq!(s.is(), Some(MachineUseState::Clearing));
    assert_eq!(s.shown(id).state, JobState::Pausing);
    assert_eq!(
        s.in_use().unwrap().notes,
        ["Waits until \"train\" is paused, in about 5 min."]
    );
    s.later(5 * MIN).await;
    s.save("c.pt");
    s.later(11_000).await;
    assert_eq!(s.told(), [Stop::Ask]);
    s.ends(session, 130).await;
    assert_eq!(s.shown(id).state, JobState::Paused);
    assert_eq!(
        s.is(),
        Some(MachineUseState::Clearing),
        "the memory clears first"
    );
    s.later(10_000).await;
    assert_eq!(s.is(), Some(MachineUseState::Yours));
    let model = s.in_use().unwrap().model.unwrap();
    assert!(s
        .model_command(model)
        .await
        .contains("llama-server -m coder.gguf"));
    s.holds(Some(model), 14);
    s.later(60 * MIN).await;
    assert_eq!(
        s.shown(next).state,
        JobState::Queued,
        "the queue starts nothing"
    );
    assert_eq!(s.awake.load(Ordering::SeqCst), 1);

    // Done: the model finishes its request first.
    *s.busy.lock().unwrap() = Some(true);
    s.done().await;
    s.done().await;
    s.later(20_000).await;
    assert_eq!(s.told(), []);
    *s.busy.lock().unwrap() = Some(false);
    s.later(2_000).await;
    s.later(10_000).await;
    assert_eq!(s.told(), [Stop::Ask]);
    s.fake.exit(model, 130).unwrap();
    s.sessions_end(model).await;
    s.later(2_000).await;
    assert_eq!(
        s.shown(id).state,
        JobState::Paused,
        "its memory is not free"
    );
    assert!(s.in_use().unwrap().notes[0].contains("when there is room"));
    s.holds(None, 0);
    s.later(2_000).await;
    assert_eq!(s.is(), None);
    let job = s.shown(id);
    assert_eq!(job.state, JobState::Resuming);
    assert_ne!(job.session_id, Some(session));
}

#[tokio::test]
async fn a_long_wait_is_the_owners_choice() {
    let s = setup("use-long");
    s.choose(Some(14)).await;
    let id = s.add(training("train")).await;
    let session = s.start(id).await;
    s.holds(Some(session), 16);
    s.later(60 * MIN).await;
    s.save("a.pt");
    s.later(18 * MIN).await;
    s.take().await;
    let question = s.shown(id).question.unwrap();
    assert_eq!(s.shown(id).state, JobState::Running, "nothing is stopped");
    assert_eq!(
        question.answers,
        [JobAnswer::KeepRunning, JobAnswer::Wait, JobAnswer::StopNow],
        "14 GB do not fit beside 16 of 24"
    );
    assert!(
        question.text.join(" ").contains("42 min"),
        "{:?}",
        question.text
    );
    assert!(question.text.join(" ").contains("loses 18 min"));
    s.later(MIN).await;
    assert_eq!(s.shown(id).question, Some(question), "asked once");
    s.answer_job(id, JobAnswer::StopNow).await;
    assert_eq!(s.told(), [Stop::Ask]);
    s.ends(session, 130).await;
    s.later(10_000).await;
    assert_eq!(s.is(), Some(MachineUseState::Yours));
}

#[tokio::test]
async fn a_job_that_cannot_resume_is_frozen_only_if_the_model_fits_beside_it() {
    let s = setup("use-freeze");
    s.choose(Some(6)).await;
    let (id, _) = s.trains(no_resume("train")).await;
    s.take().await;
    assert_eq!(
        s.shown(id).question.unwrap().answers,
        [JobAnswer::KeepRunning, JobAnswer::End, JobAnswer::Freeze]
    );
    s.answer_job(id, JobAnswer::Freeze).await;
    s.later(2_000).await;
    assert_eq!(s.is(), Some(MachineUseState::Yours));
    assert!(s.in_use().unwrap().model.is_some());
    assert_eq!(s.shown(id).state, JobState::Paused);
    // Without the model's size nobody can say that it fits.
    let other = setup("use-freeze-unknown");
    other.choose(None).await;
    let (id, _) = other.trains(no_resume("train")).await;
    other.take().await;
    let answers = other.shown(id).question.unwrap().answers;
    assert_eq!(answers, [JobAnswer::KeepRunning, JobAnswer::End]);

    let model = s.in_use().unwrap().model.unwrap();
    s.done().await;
    s.later(10_000).await;
    s.fake.exit(model, 0).unwrap();
    s.sessions_end(model).await;
    s.later(2_000).await;
    assert_eq!(s.is(), None);
    assert_eq!(s.held.lock().unwrap().last().unwrap().0, Tell::Wake);
}

#[tokio::test]
async fn keep_running_leaves_everything_as_it_was() {
    let s = setup("use-keep");
    let (id, _) = s.trains(no_resume("train")).await;
    s.take().await;
    let job = s.answer_job(id, JobAnswer::KeepRunning).await;
    assert_eq!((job.state, job.question), (JobState::Running, None));
    assert_eq!(s.is(), None);
    assert_eq!(s.told(), []);
}

#[tokio::test]
async fn done_before_anything_was_stopped_stops_nothing() {
    let s = setup("use-back");
    let (id, _) = s.trains(training("train")).await;
    s.take().await;
    assert_eq!(s.shown(id).state, JobState::Pausing);
    s.done().await;
    assert_eq!(s.shown(id).state, JobState::Running);
    assert_eq!(s.is(), None);
    s.later(10 * MIN).await;
    assert_eq!(s.told(), []);

    // Its question goes away with the reason for it.
    let s = setup("use-back-asked");
    let (id, _) = s.trains(no_resume("train")).await;
    s.take().await;
    s.done().await;
    assert_eq!(s.shown(id).question, None);
    assert_eq!(s.is(), None);
}

#[tokio::test]
async fn a_job_without_the_gpu_keeps_running_unless_the_owner_wants_all() {
    let s = setup("use-cpu");
    let id = s.add(spec("cpu")).await;
    s.start(id).await;
    s.take().await;
    assert_eq!(s.is(), Some(MachineUseState::Yours));
    assert_eq!(s.shown(id).state, JobState::Running);
    s.done().await;
    s.ask(ClientRequest::SetMachineUse {
        settings: MachineUseSettings {
            all_jobs: true,
            ..MachineUseSettings::default()
        },
    })
    .await;
    s.take().await;
    assert!(s.shown(id).question.is_some());
}

#[tokio::test]
async fn an_unknown_holder_is_named_and_left_alone() {
    let s = setup("use-foreign");
    s.choose(Some(14)).await;
    s.holds(None, 20);
    s.take().await;
    let in_use = s.in_use().unwrap();
    assert_eq!(in_use.state, MachineUseState::Yours);
    assert_eq!(in_use.model, None);
    assert!(
        in_use.notes[0].contains("llama-server (PID 7) holds 20 GB"),
        "{:?}",
        in_use.notes
    );
    assert_eq!(s.told(), []);
}

#[tokio::test]
async fn a_model_that_does_not_end_is_asked_about() {
    let s = setup("use-stuck");
    s.choose(None).await;
    s.take().await;
    let model = s.in_use().unwrap().model.unwrap();
    *s.busy.lock().unwrap() = Some(true);
    s.done().await;
    s.later(59_000).await;
    assert_eq!(s.told(), [], "it may finish");
    s.later(1_000).await;
    assert_eq!(s.told(), [Stop::Ask]);
    s.later(2 * MIN).await;
    let question = s.in_use().unwrap().question.unwrap();
    s.ask(ClientRequest::AnswerMachineUse {
        question_id: question.id,
        answer: JobAnswer::End,
    })
    .await;
    assert_eq!(s.told(), [Stop::Force]);
    s.fake.exit(model, -1).unwrap();
    s.sessions_end(model).await;
    s.later(2_000).await;
    assert_eq!(s.is(), None);
}

#[tokio::test]
async fn a_model_that_runs_without_the_gpu_is_mentioned_once() {
    for (uses, notes) in [(true, 0), (false, 1)] {
        let s = setup(&format!("use-cpu-model-{uses}"));
        s.choose(None).await;
        s.take().await;
        let model = s.in_use().unwrap().model;
        s.holds(model.filter(|_| uses), 14);
        s.later(30_000).await;
        assert_eq!(s.in_use().unwrap().notes.len(), 0, "it may still load");
        s.later(31_000).await;
        s.later(2_000).await;
        assert_eq!(s.in_use().unwrap().notes.len(), notes);
    }
}

#[tokio::test]
async fn a_restart_starts_no_second_model_and_the_machine_stays_the_owners() {
    let s = setup("use-restart");
    s.choose(None).await;
    s.take().await;
    let first = s.in_use().unwrap();
    let again = s.jobs_again();
    again.recover().unwrap();
    again.tick().await.unwrap();
    assert_eq!(s.in_use().unwrap().model, first.model);

    // Stopped between "start the model" and "it is Session 1".
    let cut = MachineUse {
        model: None,
        ..first
    };
    s.store.set_machine_use(Some(&cut)).unwrap();
    let again = s.jobs_again();
    again.recover().unwrap();
    again.tick().await.unwrap();
    let in_use = s.in_use().unwrap();
    assert_eq!(in_use.model, None);
    assert!(in_use.notes[0].contains("may be running"));
    assert_eq!(s.store.sessions().unwrap().len(), 1);
}

#[tokio::test]
async fn the_owner_is_reminded_once_and_nothing_is_given_back() {
    let s = setup("use-remind");
    s.take().await;
    s.later(60 * MIN).await;
    *s.busy.lock().unwrap() = Some(true);
    s.later(MIN).await;
    *s.busy.lock().unwrap() = Some(false);
    s.later(MIN).await;
    s.later(119 * MIN).await;
    assert_eq!(s.in_use().unwrap().notes, Vec::<String>::new());
    s.later(MIN).await;
    assert_eq!(s.in_use().unwrap().notes.len(), 1);
    s.later(600 * MIN).await;
    assert_eq!(s.in_use().unwrap().notes.len(), 1);
    assert_eq!(s.is(), Some(MachineUseState::Yours));
}

#[tokio::test]
async fn what_the_owner_does_by_hand_is_not_undone() {
    let s = setup("use-hand");
    s.choose(None).await;
    let (id, session) = s.trains(training("train")).await;
    s.take().await;
    s.later(5 * MIN).await;
    s.save("c.pt");
    s.later(11_000).await;
    s.ends(session, 130).await;
    s.later(10_000).await;
    let model = s.in_use().unwrap().model.unwrap();
    s.fake.exit(model, 0).unwrap();
    s.sessions_end(model).await;
    s.later(2_000).await;
    s.jobs.resume(id, &owner()).await.unwrap();
    s.later(2_000).await;
    let in_use = s.in_use().unwrap();
    assert_eq!(in_use.state, MachineUseState::Yours);
    assert_eq!((in_use.model, in_use.job_id), (None, None));
    assert!(in_use.notes[0].contains("has ended"), "{:?}", in_use.notes);
    assert!(in_use.notes[1].contains("yourself"), "{:?}", in_use.notes);
}

#[tokio::test]
async fn a_recipe_that_cannot_run_is_refused_when_it_is_chosen() {
    let s = setup("use-recipe");
    let settings = MachineUseSettings {
        recipe_id: Some("gone".into()),
        ..MachineUseSettings::default()
    };
    let refused = s
        .jobs
        .answer(ClientRequest::SetMachineUse { settings }, &owner())
        .await;
    assert!(refused.is_err());
    let settings = s.jobs.queue().unwrap().use_settings.unwrap();
    assert_eq!(settings.recipe_id, None);
}
