//! "I'm using this" and "I'm done" (J4): clear the GPU, start the owner's
//! model, and later end it and let the queue go on. While a use is stored, the
//! queue starts nothing.

use super::{pause::END_MS, room, rules::frozen, JobError, Jobs, Stop};
use crate::audit::InputSource;
use protocol::{
    Job, JobAnswer, JobQuestionKind, JobState, MachineUse, MachineUseSettings, MachineUseState,
    Timestamp,
};

/// A model that started this long ago holds GPU memory, if it uses any.
const LOADED_MS: i64 = 60_000;
/// One reminder after this long without GPU use.
const REMIND_MS: i64 = 2 * 60 * 60_000;

impl Jobs {
    /// Choose what [`Jobs::take`] does.
    pub(super) async fn set_use(
        &self,
        settings: MachineUseSettings,
        by: &InputSource,
    ) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        if settings.recipe_id.is_some() {
            (self.host.model)(&settings).map_err(JobError::NotReady)?;
        }
        self.store.set_machine_use_settings(&settings)?;
        self.record_list("USE_SETTINGS", None, Some(by));
        Ok(())
    }

    /// The owner takes this Machine. Pressed again, it changes nothing.
    pub async fn take(&self, by: &InputSource) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        self.settle()?;
        let now = (self.host.clock)();
        let mut in_use = match self.store.machine_use()?.1 {
            None => MachineUse::new(now),
            Some(in_use) if in_use.state != MachineUseState::GivingBack => return Ok(()),
            Some(in_use) if in_use.model.is_some() && in_use.signalled_at.is_none() => in_use,
            Some(_) => {
                return Err(JobError::NotReady(
                    "This Machine is just being given back. Try again in a minute.".into(),
                ))
            }
        };
        if in_use.state == MachineUseState::GivingBack {
            (in_use.state, in_use.since) = (MachineUseState::Yours, now);
            in_use.idle_since = None;
        }
        self.store.set_machine_use(Some(&in_use))?;
        self.record_list("MACHINE_TAKEN", None, Some(by));
        self.step_use().await
    }

    /// The owner is done. Pressed again, it changes nothing.
    pub async fn give_back(&self, by: &InputSource) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        self.settle()?;
        let Some(mut in_use) = self.store.machine_use()?.1 else {
            return Ok(());
        };
        if in_use.state == MachineUseState::GivingBack {
            return Ok(());
        }
        for mut job in self.store.jobs()? {
            // Nothing was stopped yet, so nothing needs to be.
            let asked = job
                .question
                .take_if(|question| question.kind == JobQuestionKind::MakeRoom);
            let waits = in_use.job_id == Some(job.id)
                && job.state == JobState::Pausing
                && job.pause.as_ref().is_some_and(|p| p.signalled_at.is_none());
            if waits {
                self.never_mind(&mut job);
            }
            if waits || asked.is_some() {
                self.store.update_job(&job)?;
            }
        }
        in_use.state = MachineUseState::GivingBack;
        in_use.since = (self.host.clock)();
        in_use.notes = Vec::new();
        (in_use.idle_since, in_use.wait_until) = (None, None);
        self.store.set_machine_use(Some(&in_use))?;
        self.record_list("MACHINE_GIVEN_BACK", None, Some(by));
        self.step_use().await
    }

    /// The owner's answer about their model.
    pub(super) async fn answer_use(
        &self,
        question: u64,
        answer: JobAnswer,
        by: &InputSource,
    ) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        let mut in_use = self.store.machine_use()?.1.ok_or(JobError::OldQuestion)?;
        in_use
            .question
            .take_if(|open| open.id == question && open.answers.contains(&answer))
            .ok_or(JobError::OldQuestion)?;
        in_use.wait_until = Some(Timestamp((self.host.clock)().0 + END_MS));
        self.store.set_machine_use(Some(&in_use))?;
        self.record_list("ANSWERED", None, Some(by));
        if answer == JobAnswer::End {
            self.signal_model(&in_use, Stop::Force)?;
        }
        Ok(())
    }

    /// The owner answered a Job's question while they take this Machine.
    pub(super) fn answered_for_room(
        &self,
        job: &Job,
        kind: JobQuestionKind,
        answer: JobAnswer,
    ) -> Result<(), JobError> {
        let Some(mut in_use) = self.store.machine_use()?.1 else {
            return Ok(());
        };
        let room = kind == JobQuestionKind::MakeRoom;
        if answer == JobAnswer::KeepRunning && (room || in_use.job_id == Some(job.id)) {
            self.store.set_machine_use(None)?;
            self.record_list("MACHINE_NOT_CLEARED", None, None);
        } else if room && matches!(job.state, JobState::Pausing | JobState::Paused) {
            in_use.job_id = Some(job.id);
            self.store.set_machine_use(Some(&in_use))?;
        }
        Ok(())
    }

    /// Take the hand-over one step further, as [`Jobs::tick`] does.
    pub(super) async fn go_on_with_use(&self) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        self.step_use().await
    }

    async fn step_use(&self) -> Result<(), JobError> {
        let (settings, Some(before)) = self.store.machine_use()? else {
            return Ok(());
        };
        let mut in_use = before.clone();
        let goes_on = match in_use.state {
            MachineUseState::Clearing => self.clear(&mut in_use, &settings).await?,
            MachineUseState::Yours => self.look_after(&mut in_use)?,
            MachineUseState::GivingBack => self.hand_back(&mut in_use).await?,
        };
        if !goes_on {
            self.store.set_machine_use(None)?;
            self.look_now();
        } else if in_use != before {
            self.store.set_machine_use(Some(&in_use))?;
        }
        Ok(())
    }

    /// The Machine is the owner's: notice what they did by hand, and remind
    /// them once.
    fn look_after(&self, in_use: &mut MachineUse) -> Result<bool, JobError> {
        let now = (self.host.clock)();
        if in_use.model.is_none() && in_use.model_started_at.take().is_some() {
            in_use.notes.push(
                "Sentinal stopped while starting your model, so it may be running. Look in Sessions."
                    .into(),
            );
        }
        if in_use.model.is_some() && !self.model_runs(in_use)? {
            (in_use.model, in_use.model_started_at) = (None, None);
            in_use.notes.push("Your model has ended.".into());
        }
        let runs_for = in_use.model_started_at.map_or(0, |at| now.0 - at.0);
        if in_use.model.is_some() && (LOADED_MS..LOADED_MS + 10_000).contains(&runs_for) {
            // It answers, only slowly, so nothing else would say so.
            let gpus = (self.host.memory)().gpus;
            let mut holders = gpus.iter().flat_map(|gpu| &gpu.holders);
            let note =
                "Your model does not use the GPU. Its Recipe may lack a setting or a library.";
            if !gpus.is_empty()
                && !holders.any(|holder| holder.session_id == in_use.model)
                && !in_use.notes.iter().any(|said| said == note)
            {
                in_use.notes.push(note.into());
            }
        }
        if let Some(id) = in_use.job_id {
            let job = self.store.job(id)?;
            let waits = |job: &Job| matches!(job.state, JobState::Paused | JobState::Pausing);
            if !job.as_ref().is_some_and(waits) {
                in_use.job_id = None;
                if let Some(job) = job.filter(|job| job.state.is_active()) {
                    let name = job.spec.name;
                    in_use
                        .notes
                        .push(format!("You resumed \"{name}\" yourself."));
                }
            }
        }
        let busy = (self.host.gpu_busy)();
        if busy == Some(true) {
            in_use.idle_since = None;
        } else {
            let since = *in_use.idle_since.get_or_insert(now);
            if now.0 - since.0 >= REMIND_MS && in_use.reminded_at.is_none() {
                in_use.reminded_at = Some(now);
                in_use.notes.push(if busy.is_some() {
                    "The GPU has done nothing for 2 hours, and the queue still waits for you."
                        .into()
                } else {
                    "This Machine has been yours for 2 hours, and the queue still waits.".into()
                });
                self.record_list("REMINDED", None, None);
            }
        }
        Ok(true)
    }

    /// End the model, then let the paused Job go on. False when that is done.
    async fn hand_back(&self, in_use: &mut MachineUse) -> Result<bool, JobError> {
        in_use.notes = Vec::new();
        let now = (self.host.clock)();
        if self.model_runs(in_use)? {
            self.end_model(in_use, now)?;
            return Ok(true);
        }
        in_use.question = None;
        let Some(mut job) = in_use.job_id.map(|id| self.get(id)).transpose()? else {
            return Ok(false);
        };
        let name = job.spec.name.clone();
        match job.state {
            JobState::Pausing => {
                in_use
                    .notes
                    .push(format!("Waits until \"{name}\" is paused, to resume it."));
                return Ok(true);
            }
            JobState::Paused if frozen(&job) => {
                self.record("WOKEN", job.id, None);
                self.wake(&mut job)?;
            }
            JobState::Paused if !job.needs_accept => {
                let needed = job.spec.gpu_memory_bytes;
                let memory = (self.host.memory)();
                if let Some(lack) = needed.and_then(|needed| room::lack(needed, &memory)) {
                    in_use
                        .notes
                        .push(format!("\"{name}\" goes on when there is room. {lack}"));
                    return Ok(true);
                }
                let id = job.id;
                match self.resume_stopped(job, None).await {
                    Ok(()) => {}
                    Err(JobError::NotReady(why)) => {
                        let mut job = self.get(id)?;
                        job.reasons = vec![why];
                        self.store.update_job(&job)?;
                        self.record("NOT_RESUMED", id, None);
                    }
                    Err(error) => return Err(error),
                }
            }
            // It is over, or the owner resumed it by hand.
            _ => {}
        }
        Ok(false)
    }
}
