//! A paused Job goes on (J4), and the owner's answers to its questions.

use super::{
    pause::patience,
    processes::Tell,
    room,
    rules::{code_change, frozen, holds_machine, note},
    JobError, Jobs, Stop,
};
use crate::audit::InputSource;
use protocol::{Job, JobAnswer, JobId, JobQuestionKind, JobState, PauseHow};

/// A resumed program must show how far it is within this time.
const SHOW_MS: i64 = 2 * 60_000;

impl Jobs {
    /// Let a paused Job go on, or drop a pause that has not stopped it yet.
    pub async fn resume(&self, id: JobId, by: &InputSource) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        self.settle()?;
        let mut job = self.get(id)?;
        match (job.state, &job.pause) {
            (JobState::Pausing, Some(pause)) if pause.signalled_at.is_none() => {
                self.never_mind(&mut job);
                self.store.update_job(&job)?;
                self.record("PAUSE_DROPPED", id, Some(by));
                Ok(())
            }
            (JobState::Pausing, _) => Err(JobError::NotReady(format!(
                "\"{}\" is stopping now. Resume it when it is paused.",
                job.spec.name
            ))),
            (JobState::Paused, _) if frozen(&job) => {
                self.record("WOKEN", id, Some(by));
                self.wake(&mut job)
            }
            (JobState::Paused, _) => self.resume_stopped(job, Some(by)).await,
            _ => Err(JobError::NotReady(format!(
                "\"{}\" is not paused.",
                job.spec.name
            ))),
        }
    }

    /// Wake a frozen Job. It is `RESUMING` in the store until it is done.
    pub(super) fn wake(&self, job: &mut Job) -> Result<(), JobError> {
        job.state = JobState::Resuming;
        self.store.update_job(job)?;
        self.go_on_resuming(job)?;
        self.store.update_job(job)?;
        Ok(())
    }

    /// Start a stopped Job again in a new Session, after every check of a start.
    pub(super) async fn resume_stopped(
        &self,
        mut job: Job,
        by: Option<&InputSource>,
    ) -> Result<(), JobError> {
        if job.needs_accept {
            return Err(JobError::NotReady(job.reasons.join(" ")));
        }
        let mut stops = Vec::new();
        if let Some(checked) = self.look(vec![job.spec.clone()]).await?.pop() {
            stops = checked.problems;
            let mut held: Vec<String> = code_change(&job, checked.code.as_ref())
                .into_iter()
                .collect();
            if let Some(path) = self.missing_checkpoint(&job) {
                held.push(format!("Its checkpoint is not there any more: {path}"));
            }
            if !held.is_empty() {
                // The owner looks first; `ACCEPT_JOB` takes it as it is.
                job.needs_accept = true;
                job.reasons.clone_from(&held);
                self.store.update_job(&job)?;
                stops.extend(held);
            }
        }
        let all = self.store.jobs()?;
        if let Some(other) = all
            .iter()
            .find(|other| other.id != job.id && holds_machine(other))
        {
            stops.push(format!(
                "\"{}\" is still there. One Job runs at a time.",
                other.spec.name
            ));
        }
        let mut gpu = None;
        if let Some(needed) = job.spec.gpu_memory_bytes {
            let memory = (self.host.memory)();
            stops.extend(room::lack(needed, &memory));
            gpu = room::choose(needed, &memory);
        }
        if !stops.is_empty() {
            return Err(JobError::NotReady(stops.join(" ")));
        }
        let list = job.list_id;
        self.open(job, gpu, list, by).await
    }

    fn missing_checkpoint(&self, job: &Job) -> Option<String> {
        let checkpoint = job.pause.as_ref()?.checkpoint.as_ref()?;
        let path = self.checkpoint_folder(job).join(&checkpoint.path);
        (!path.exists()).then(|| checkpoint.path.clone())
    }

    /// The owner takes a held, paused Job as it is now. It starts nothing.
    pub(super) async fn accept_paused(&self, mut job: Job) -> Result<(), JobError> {
        if let Some(checked) = self.look(vec![job.spec.clone()]).await?.pop() {
            job.code = checked.code;
        }
        let missing = self.missing_checkpoint(&job).is_some();
        if let Some(pause) = job.pause.as_mut().filter(|_| missing) {
            pause.checkpoint = None;
        }
        job.needs_accept = false;
        job.reasons = Vec::new();
        job.resumed_at = None;
        self.store.update_job(&job)?;
        Ok(())
    }

    /// Take a `RESUMING` Job one step further.
    pub(super) fn go_on_resuming(&self, job: &mut Job) -> Result<(), JobError> {
        let now = (self.host.clock)();
        let Some(pause) = job.pause.clone() else {
            job.state = JobState::Running;
            return Ok(());
        };
        if pause.how == PauseHow::Freeze {
            let woken = (self.host.tell)(&pause.processes, Tell::Wake);
            job.paused_ms += pause.paused_at.map_or(0, |at| (now.0 - at.0).max(0));
            job.pause = None;
            job.state = JobState::Running;
            if !woken {
                note(job, "One of its processes could not be woken.".into());
            }
            return Ok(());
        }
        // `begin` has seen its command start.
        let Some(id) = job.session_id else {
            return Ok(());
        };
        let over = self
            .session(job)?
            .is_none_or(|session| session.state.is_finished());
        let shown = self.store.last_progress(id)?;
        let waited = job.resumed_at.map_or(0, |at| now.0 - at.0) >= SHOW_MS;
        let words = match (&pause.progress, &shown) {
            _ if over => None,
            // The first count after a start is often 0, so it gets time.
            (Some(then), Some(now)) if then.unit == now.unit && now.current < then.current / 2 => {
                if !waited {
                    return Ok(());
                }
                Some(format!(
                    "It seems to have started again from the beginning: {} {}, and it was at {} before the pause.",
                    now.unit, now.current, then.current
                ))
            }
            (Some(_), None) if !waited => return Ok(()),
            (_, None) => Some(
                "It shows no progress, so whether it went on from its checkpoint is not known."
                    .into(),
            ),
            _ => None,
        };
        job.pause = None;
        job.state = JobState::Running;
        if let Some(words) = words {
            note(job, words);
        }
        self.record("RESUMED", job.id, None);
        Ok(())
    }

    /// The owner's answer to the question a Job has open.
    pub async fn answer_question(
        &self,
        id: JobId,
        question: u64,
        answer: JobAnswer,
        by: &InputSource,
    ) -> Result<(), JobError> {
        let by = by.clone();
        self.apart(move |jobs| {
            jobs.settle()?;
            let mut job = jobs.get(id)?;
            let kind = job
                .question
                .take_if(|open| open.id == question && open.answers.contains(&answer))
                .map(|open| open.kind)
                .ok_or(JobError::OldQuestion)?;
            jobs.record("ANSWERED", id, Some(&by));
            jobs.do_answer(&mut job, kind, answer, &by)?;
            jobs.store.update_job(&job)?;
            jobs.answered_for_room(&job, kind, answer)
        })
        .await
    }

    fn do_answer(
        &self,
        job: &mut Job,
        kind: JobQuestionKind,
        answer: JobAnswer,
        by: &InputSource,
    ) -> Result<(), JobError> {
        let room = kind == JobQuestionKind::MakeRoom;
        if kind == JobQuestionKind::TimeLimit {
            if answer == JobAnswer::StopNow {
                self.stop_at_limit(job, (self.host.clock)())?;
                return self.signal(job, Stop::Ask);
            }
            job.past_limit = true;
            return Ok(());
        }
        match answer {
            JobAnswer::KeepRunning => self.never_mind(job),
            JobAnswer::Wait if room => self.begin_pause(job, PauseHow::AfterCheckpoint)?,
            JobAnswer::Wait => {
                let until = protocol::Timestamp((self.host.clock)().0 + patience(kind));
                if let Some(pause) = &mut job.pause {
                    pause.wait_until = Some(until);
                }
            }
            JobAnswer::StopNow if room => self.begin_pause(job, PauseHow::Now)?,
            JobAnswer::StopNow => self.stop_now(job)?,
            JobAnswer::Freeze => self.begin_pause(job, PauseHow::Freeze)?,
            JobAnswer::End if room => self.end_for_good(job, by)?,
            JobAnswer::End => {
                note(
                    job,
                    "It was ended with force, so its newest checkpoint may be damaged.".into(),
                );
                self.signal(job, Stop::Force)?;
            }
        }
        Ok(())
    }
}
