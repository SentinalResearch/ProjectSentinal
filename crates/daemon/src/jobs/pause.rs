//! Pausing a running Job (J4): freeze it, or stop it at a checkpoint. Each
//! step is written down before it is taken, so that a restart goes on from it.

use super::{
    checks,
    costs::{can_pause, FRESH_MS},
    processes::Tell,
    rules::note,
    JobError, Jobs, Stop,
};
use crate::{audit::InputSource, checkpoints::Saved};
use protocol::{
    Job, JobAnswer, JobId, JobPause, JobQuestion, JobQuestionKind, JobRun, JobState, PauseHow,
    Session, Timestamp,
};
use std::path::PathBuf;

/// A checkpoint untouched for this long is complete, unless a process still
/// has it open for writing.
const COMPLETE_MS: i64 = 10_000;
/// When none was complete for this long, the owner is asked.
const CHANGES_MS: i64 = 2 * 60_000;
/// How often the folder is searched while waiting for a checkpoint.
const LOOK_MS: i64 = 5_000;
/// A program may save once more before it ends. After this long the owner is asked.
pub(super) const END_MS: i64 = 2 * 60_000;
/// "Wait" holds the question about a checkpoint back for this long.
const ASK_AGAIN_MS: i64 = 10 * 60_000;
/// New processes may appear this many times while a Job is being frozen.
const FREEZE_ROUNDS: usize = 5;

impl Jobs {
    /// Pause a running Job.
    pub async fn pause(&self, id: JobId, how: PauseHow, by: &InputSource) -> Result<(), JobError> {
        let by = by.clone();
        self.apart(move |jobs| {
            jobs.settle()?;
            let mut job = jobs.get(id)?;
            if !can_pause(&job) {
                return Err(JobError::NotReady(format!(
                    "\"{}\" is not running, so it cannot be paused.",
                    job.spec.name
                )));
            }
            if how != PauseHow::Freeze && job.spec.resume.is_none() {
                return Err(JobError::NotReady(format!(
                    "\"{}\" has no command to resume with, so it can only be frozen.",
                    job.spec.name
                )));
            }
            jobs.record("PAUSE_ASKED", id, Some(&by));
            jobs.begin_pause(&mut job, how)
        })
        .await
    }

    /// Run a change that looks at processes or folders away from the async
    /// threads, one change at a time.
    pub(super) async fn apart<T: Send + 'static>(
        &self,
        change: impl FnOnce(&Jobs) -> Result<T, JobError> + Send + 'static,
    ) -> Result<T, JobError> {
        let one = self.changing.clone().lock_owned().await;
        let jobs = self.clone();
        tokio::task::spawn_blocking(move || {
            let _one = one;
            change(&jobs)
        })
        .await?
    }

    /// Write down that the Job is being paused, and take the first step.
    pub(super) fn begin_pause(&self, job: &mut Job, how: PauseHow) -> Result<(), JobError> {
        let mut pause = JobPause::new(how, (self.host.clock)());
        if how != PauseHow::Freeze {
            pause.checkpoint = self.saved(job, 0).ok().and_then(|saved| saved.newest);
        }
        if let Some(session) = job.session_id {
            pause.progress = self.store.last_progress(session)?;
        }
        job.state = JobState::Pausing;
        job.pause = Some(pause);
        job.question = None;
        job.reasons = Vec::new();
        self.store.update_job(job)?;
        self.go_on_pausing(job)?;
        self.store.update_job(job)?;
        Ok(())
    }

    /// Take a `PAUSING` Job one step further.
    pub(super) fn go_on_pausing(&self, job: &mut Job) -> Result<(), JobError> {
        let session = self.session(job)?;
        let over = session
            .as_ref()
            .is_none_or(|session| session.state.is_finished());
        let now = (self.host.clock)();
        let Some(pause) = job.pause.clone() else {
            job.state = JobState::Running;
            return Ok(());
        };
        match (pause.how, pause.signalled_at) {
            // It ended by itself first: its exit code says how, as always.
            (PauseHow::Freeze, _) | (_, None) if over => self.never_mind(job),
            (PauseHow::Freeze, _) => self.freeze(job)?,
            (_, Some(at)) if over => self.stopped(job, session.as_ref(), at)?,
            (_, Some(at)) => {
                if now.0 - at.0 >= END_MS {
                    ask_to_end(job, now);
                }
            }
            (PauseHow::Now, None) => self.stop_now(job)?,
            (PauseHow::AfterCheckpoint, None) => self.wait_for_checkpoint(job, now)?,
        }
        Ok(())
    }

    /// It runs on, as if nobody had asked. Whatever was frozen is woken.
    pub(super) fn never_mind(&self, job: &mut Job) {
        if let Some(pause) = job.pause.take() {
            if let Some(paused) = pause.paused_at {
                job.paused_ms += ((self.host.clock)().0 - paused.0).max(0);
            }
            if !pause.processes.is_empty() {
                (self.host.tell)(&pause.processes, Tell::Wake);
            }
        }
        job.question = None;
        job.reasons = Vec::new();
        job.state = JobState::Running;
    }

    /// Hold every process of the Job still. Sending the signal twice does no
    /// harm, so after a restart this simply runs again.
    fn freeze(&self, job: &mut Job) -> Result<(), JobError> {
        let (Some(id), Some(session)) = (job.session_id, self.session(job)?) else {
            self.never_mind(job);
            return Ok(());
        };
        let mut told = Vec::new();
        let mut why = "it kept starting new processes";
        for _ in 0..=FREEZE_ROUNDS {
            let found = (self.host.processes)(id, session.pid, true);
            let new: Vec<_> = found
                .iter()
                .filter(|process| !told.contains(*process))
                .cloned()
                .collect();
            if new.is_empty() {
                break;
            }
            // Written first: they must be woken even if Sentinal stops here.
            if let Some(pause) = &mut job.pause {
                for process in &new {
                    if !pause.processes.contains(process) {
                        pause.processes.push(process.clone());
                    }
                }
            }
            self.store.update_job(job)?;
            if !(self.host.tell)(&new, Tell::Freeze) {
                why = "one of its processes may not be stopped by you";
                told.clear();
                break;
            }
            told.extend(new);
        }
        let all_still = !told.is_empty()
            && (self.host.processes)(id, session.pid, true)
                .iter()
                .all(|process| told.contains(process));
        if !all_still {
            self.never_mind(job);
            note(job, format!("It could not be frozen: {why}."));
            self.record("FREEZE_FAILED", job.id, None);
            return Ok(());
        }
        let held = super::held(&(self.host.memory)(), job.session_id);
        if let Some(pause) = &mut job.pause {
            pause.paused_at = Some((self.host.clock)());
            pause.holds_bytes = held;
        }
        job.state = JobState::Paused;
        self.record("FROZEN", job.id, None);
        Ok(())
    }

    /// Tell the Job to stop once a new checkpoint is complete.
    fn wait_for_checkpoint(&self, job: &mut Job, now: Timestamp) -> Result<(), JobError> {
        let asked = job.pause.as_ref().map_or(now, |pause| pause.asked_at);
        let newest = match self.saved(job, LOOK_MS) {
            Ok(saved) => saved.newest,
            Err(reason) => {
                ask_about_checkpoint(job, now, &format!("{reason}."));
                return Ok(());
            }
        };
        // One from just before the owner asked is as good as the next.
        let Some(newest) = newest
            .filter(|newest| newest.size_bytes > 0 && newest.saved_at.0 >= asked.0 - FRESH_MS)
        else {
            return Ok(());
        };
        let path = self.checkpoint_folder(job).join(&newest.path);
        let complete = now.0 - newest.saved_at.0 >= COMPLETE_MS;
        // The first one since the owner asked stays: it tells how long this
        // has gone on. The one it goes on from is looked up when it stopped.
        let first = job.pause.as_mut().map_or(now, |pause| {
            let first = pause.checkpoint.get_or_insert(newest);
            Timestamp(first.saved_at.0.max(asked.0))
        });
        let (Some(id), Some(session)) = (job.session_id, self.session(job)?) else {
            return Ok(());
        };
        let writing = if complete {
            let processes = (self.host.processes)(id, session.pid, true);
            (self.host.writes)(&processes, &path)
        } else {
            Some(true)
        };
        match writing {
            Some(false) => self.stop_now(job)?,
            Some(true) if now.0 - first.0 < CHANGES_MS => {}
            Some(true) => ask_about_checkpoint(
                job,
                now,
                "it has kept changing for 2 minutes, so there was no safe moment to stop.",
            ),
            None => ask_about_checkpoint(
                job,
                now,
                "whether a program still writes it cannot be seen.",
            ),
        }
        Ok(())
    }

    /// Tell the Job to stop, once.
    pub(super) fn stop_now(&self, job: &mut Job) -> Result<(), JobError> {
        if let Some(pause) = &mut job.pause {
            pause.signalled_at = Some((self.host.clock)());
            pause.wait_until = None;
        }
        job.question = None;
        // Written first. Should Sentinal stop here, the signal counts as sent:
        // a second one could end a program that is saving.
        self.store.update_job(job)?;
        self.record("PAUSE_STOPS", job.id, None);
        let how = if job.spec.stop_with_term {
            Stop::Insist
        } else {
            Stop::Ask
        };
        self.signal(job, how)
    }

    pub(super) fn signal(&self, job: &Job, how: Stop) -> Result<(), JobError> {
        if let (Some(id), Some(session)) = (job.session_id, self.session(job)?) {
            (self.host.signal)(id, session.pid, !session.state.is_finished(), how);
        }
        Ok(())
    }

    /// Its Session ended after the signal: is anything left, and was it done?
    fn stopped(
        &self,
        job: &mut Job,
        session: Option<&Session>,
        signalled: Timestamp,
    ) -> Result<(), JobError> {
        let now = (self.host.clock)();
        let pid = session.and_then(|session| session.pid);
        let left = job
            .session_id
            .map(|id| (self.host.leftovers)(id, pid))
            .unwrap_or_default();
        if !left.is_empty() {
            job.reasons = vec![format!("Still running: {}.", left.join(", "))];
            if now.0 - signalled.0 >= END_MS {
                ask_to_end(job, now);
            }
            return Ok(());
        }
        let exit_code = session.and_then(|session| session.exit_code);
        job.question = None;
        job.reasons = Vec::new();
        if exit_code == Some(0) && self.proof_is_new(job) {
            job.exit_code = exit_code;
            job.pause = None;
            job.state = JobState::Finishing;
            return Ok(());
        }
        // Many programs save once more when they are told to stop.
        let newest = self.saved(job, 0).ok().and_then(|saved| saved.newest);
        if let Some(pause) = &mut job.pause {
            pause.checkpoint = newest.or(pause.checkpoint.take());
            pause.paused_at = Some(now);
            job.resumes = pause.checkpoint.is_some();
        }
        if !job.resumes {
            note(
                job,
                "No checkpoint was found, so it will start from the beginning.".into(),
            );
        }
        job.runs.push(JobRun {
            session_id: job.session_id,
            started_at: job.resumed_at.or(job.started_at).unwrap_or(now),
            ended_at: now,
            exit_code,
            reason: Some("Paused.".into()),
            paused: true,
        });
        job.resumed_at = None;
        job.state = JobState::Paused;
        self.record("PAUSED", job.id, None);
        self.look_now();
        Ok(())
    }

    fn proof_is_new(&self, job: &Job) -> bool {
        let (Some(proof), Some(started)) = (&job.spec.proof, job.started_at) else {
            return false;
        };
        let cwd = checks::expand(&job.spec.cwd, &self.host.home);
        checks::modified(&checks::within(&cwd, proof, &self.host.home))
            .is_some_and(|at| at >= started)
    }

    /// Where the Job saves its checkpoints.
    pub(super) fn checkpoint_folder(&self, job: &Job) -> PathBuf {
        let cwd = checks::expand(&job.spec.cwd, &self.host.home);
        match &job.spec.checkpoints {
            Some(folder) => checks::within(&cwd, folder, &self.host.home),
            None => cwd,
        }
    }

    /// The Job's checkpoints, as found at most `age` milliseconds ago.
    pub(super) fn saved(&self, job: &Job, age: i64) -> Result<Saved, &'static str> {
        let now = (self.host.clock)();
        if let Some((at, saved)) = self.last_saved(job.id) {
            if (0..age).contains(&(now.0 - at.0)) {
                return saved;
            }
        }
        let since = job.started_at.unwrap_or(now);
        let folder = self.checkpoint_folder(job);
        let saved = if folder.is_dir() || job.spec.checkpoints.is_none() {
            crate::checkpoints::below(&folder, since)
        } else {
            // It may be made with the first checkpoint.
            Ok(Saved::default())
        };
        if let Ok(mut looked) = self.looked.lock() {
            looked.insert(job.id, (now, saved.clone()));
        }
        saved
    }

    /// What the last search found, however old.
    pub(super) fn last_saved(&self, id: JobId) -> Option<super::Looked> {
        self.looked.lock().ok()?.get(&id).cloned()
    }
}

/// Ask the owner, unless a question is open or they said to wait.
pub(super) fn ask(
    job: &mut Job,
    kind: JobQuestionKind,
    now: Timestamp,
    text: Vec<String>,
    answers: &[JobAnswer],
) {
    let waits = job
        .pause
        .as_ref()
        .and_then(|pause| pause.wait_until)
        .is_some_and(|until| now < until);
    if job.question.is_none() && !waits {
        job.question = Some(JobQuestion {
            id: question_id(now),
            kind,
            text,
            answers: answers.to_vec(),
        });
    }
}

/// Later questions have larger IDs.
pub(super) fn question_id(now: Timestamp) -> u64 {
    u64::try_from(now.0).unwrap_or(0)
}

fn ask_about_checkpoint(job: &mut Job, now: Timestamp, why: &str) {
    let text = vec![
        format!("Sentinal cannot tell whether a checkpoint is complete: {why}"),
        "If it stops now, work since the last complete checkpoint is lost.".into(),
    ];
    ask(
        job,
        JobQuestionKind::CheckpointUnknown,
        now,
        text,
        &[JobAnswer::KeepRunning, JobAnswer::Wait, JobAnswer::StopNow],
    );
}

fn ask_to_end(job: &mut Job, now: Timestamp) {
    let text = vec![
        "It was told to stop and still runs. It may be saving.".into(),
        "Ending it with force can damage a file it is writing.".into(),
    ];
    ask(
        job,
        JobQuestionKind::DoesNotStop,
        now,
        text,
        &[JobAnswer::Wait, JobAnswer::KeepRunning, JobAnswer::End],
    );
}

/// How long "Wait" lasts for a question of this kind.
pub(super) fn patience(kind: JobQuestionKind) -> i64 {
    match kind {
        JobQuestionKind::DoesNotStop => END_MS,
        _ => ASK_AGAIN_MS,
    }
}
