//! Making room for the owner (J4): the Job on the GPU is paused, or the owner is
//! asked; then their model starts.

use super::{
    checks,
    costs::{next_save, options},
    held,
    pause::ask,
    plan::settled,
    room::{self, Memory},
    rules::{frozen, holds_machine},
    JobError, Jobs,
};
use protocol::{
    Job, JobAnswer, JobQuestionKind, JobState, MachineUse, MachineUseSettings, MachineUseState,
    PauseHow, Timestamp,
};

/// A checkpoint expected within this time is waited for without asking.
const SOON_MS: i64 = 15 * 60_000;

impl Jobs {
    /// Make the GPU free, then start the model. False when the use is over.
    pub(super) async fn clear(
        &self,
        in_use: &mut MachineUse,
        settings: &MachineUseSettings,
    ) -> Result<bool, JobError> {
        in_use.notes = Vec::new();
        let now = (self.host.clock)();
        let all = self.store.jobs()?;
        let memory = (self.host.memory)();
        let paused = in_use.job_id;
        if all
            .iter()
            .any(|job| Some(job.id) == paused && job.state == JobState::Running)
        {
            // The owner resumed it by hand. That is not undone.
            self.record_list("MACHINE_NOT_CLEARED", None, None);
            return Ok(false);
        }
        let in_the_way =
            |job: &&Job| holds_machine(job) && !still(job) && counts(job, settings, &memory);
        if let Some(mut job) = all.iter().find(in_the_way).cloned() {
            let name = job.spec.name.clone();
            if job.state == JobState::Running && job.question.is_none() {
                self.make_room(in_use, &mut job, settings, &memory, now)?;
                self.store.update_job(&job)?;
            }
            in_use.notes.push(match job.state {
                _ if job.question.is_some() => format!("Waits for your answer about \"{name}\"."),
                JobState::Pausing => {
                    let saved = self.last_saved(job.id).and_then(|(_, saved)| saved.ok());
                    let wait = saved.and_then(|saved| next_save(&job, &saved, now));
                    let time = wait.map_or(String::new(), |ms| format!(", in {}", about(ms)));
                    format!("Waits until \"{name}\" is paused{time}.")
                }
                _ => format!("Waits for \"{name}\"."),
            });
            return Ok(true);
        }
        let lack = settings
            .gpu_memory_bytes
            .and_then(|needed| room::lack(needed, &memory));
        // What just ended may still be in memory.
        if (lack.is_some() || settings.recipe_id.is_some()) && !settled(&all, now) {
            in_use.notes.push("Waits for the GPU memory.".into());
            return Ok(true);
        }
        (in_use.state, in_use.since) = (MachineUseState::Yours, now);
        self.record_list("MACHINE_CLEARED", None, None);
        match (&settings.recipe_id, lack) {
            (None, _) => in_use.notes.extend(room::others(&memory)),
            (Some(_), Some(lack)) => in_use
                .notes
                .push(format!("Your model was not started. {lack}")),
            (Some(_), None) => {
                let gpu = settings
                    .gpu_memory_bytes
                    .and_then(|needed| room::choose(needed, &memory));
                self.start_model(in_use, settings, gpu, now).await?;
            }
        }
        Ok(true)
    }

    /// Pause the Job at its next checkpoint if that is soon and it may be paused
    /// without asking; ask otherwise.
    fn make_room(
        &self,
        in_use: &mut MachineUse,
        job: &mut Job,
        settings: &MachineUseSettings,
        memory: &Memory,
        now: Timestamp,
    ) -> Result<(), JobError> {
        let saved = job.spec.resume.is_some().then(|| self.saved(job, 0));
        let holds = held(memory, job.session_id);
        let costs = options(job, saved.as_ref(), holds, now);
        let cost = |how| costs.iter().find(|cost| cost.how == how);
        let wait = cost(PauseHow::AfterCheckpoint);
        if !job.spec.ask_first
            && wait.is_some_and(|cost| cost.ready_in_ms.is_some_and(|ms| ms <= SOON_MS))
        {
            in_use.job_id = Some(job.id);
            // Written first, or nobody would resume it after a restart.
            self.store.set_machine_use(Some(in_use))?;
            return self.begin_pause(job, PauseHow::AfterCheckpoint);
        }
        let mut answers = vec![JobAnswer::KeepRunning];
        let mut text = vec![format!(
            "You want this Machine, and \"{}\" is running.",
            job.spec.name
        )];
        if let Some(wait) = wait {
            answers.push(JobAnswer::Wait);
            text.push(match wait.ready_in_ms {
                Some(ms) => format!("Its next checkpoint comes in {}.", about(ms)),
                None => "When its next checkpoint comes is not known.".into(),
            });
        }
        if let Some(stop) = cost(PauseHow::Now) {
            answers.push(JobAnswer::StopNow);
            text.push(match stop.loses_ms {
                Some(ms) => format!("Stopping it now loses {} of work.", minutes(ms)),
                None => "How much work is lost if it stops now is not known.".into(),
            });
        } else {
            answers.push(JobAnswer::End);
            text.push("It cannot go on from a checkpoint: ending it loses all its work.".into());
        }
        if fits_beside(settings, memory) {
            answers.push(JobAnswer::Freeze);
            text.push(match holds {
                Some(bytes) => format!("Frozen, it keeps {}.", checks::gigabytes(bytes)),
                None => "Frozen, it keeps its memory.".into(),
            });
        }
        ask(job, JobQuestionKind::MakeRoom, now, text, &answers);
        self.record("ROOM_ASKED", job.id, None);
        Ok(())
    }
}

/// Frozen: it cannot do more to make room.
fn still(job: &Job) -> bool {
    job.state == JobState::Paused && frozen(job)
}

/// Whether the Job must make room: it uses the GPU, or the owner wants all to.
fn counts(job: &Job, settings: &MachineUseSettings, memory: &Memory) -> bool {
    settings.all_jobs
        || job.spec.gpu_memory_bytes.is_some()
        || memory
            .gpus
            .iter()
            .flat_map(|gpu| &gpu.holders)
            .any(|holder| job.session_id.is_some() && holder.session_id == job.session_id)
}

/// Whether the model fits into what a frozen Job leaves. Without a model there
/// is nothing to fit; without its size nobody knows.
fn fits_beside(settings: &MachineUseSettings, memory: &Memory) -> bool {
    match (&settings.recipe_id, settings.gpu_memory_bytes) {
        (None, _) => true,
        (Some(_), Some(needed)) => room::lack(needed, memory).is_none(),
        (Some(_), None) => false,
    }
}

/// How long until something, for a question or a note.
pub(super) fn about(ms: i64) -> String {
    match minutes(ms) {
        short if ms < 30_000 => short,
        long => format!("about {long}"),
    }
}

/// This long, for a question.
fn minutes(ms: i64) -> String {
    match (ms + 30_000) / 60_000 {
        0 => "less than a minute".into(),
        minutes if minutes < 120 => format!("{minutes} min"),
        minutes => format!("{} h {} min", minutes / 60, minutes % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_wait_is_not_about_less_than_a_minute() {
        assert_eq!(about(0), "less than a minute");
        assert_eq!(about(29_999), "less than a minute");
        assert_eq!(about(30_000), "about 1 min");
        assert_eq!(about(150 * 60_000), "about 2 h 30 min");
    }
}
