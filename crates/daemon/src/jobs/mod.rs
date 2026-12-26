//! The Jobs of this Machine (J2, `docs/JOB_QUEUE_DESIGN.md`): a list the owner
//! orders, one Job at a time. A Job starts only because the owner asked for that
//! one, or approved a list with it (J3, `docs/JOB_QUEUE_J3_J5_DESIGN.md`).

mod audit;
mod awake;
pub mod checks;
mod clear;
mod costs;
mod error;
mod follow;
pub mod host;
mod messages;
mod model;
mod pause;
mod plan;
mod processes;
mod queue;
mod resume;
pub mod room;
mod rules;
mod runs;
mod start;
mod yours;

pub use awake::{KeepAwake, StayAwake};
pub use error::JobError;
pub use host::{JobHost, Model};
pub use processes::Tell;
pub use runs::Stop;

use crate::{
    audit::InputSource, checkpoints::Saved, link_audit::LinkAudit, session_manager::SessionManager,
};
use protocol::{ClientRequest, Job, JobId, JobQueue, JobSpec, JobState};
use rules::{ended_badly, failed_before, frozen, hold, judge, usual_ms, waits_for};
use std::sync::Arc;
use store::Store;

/// Most Jobs kept, finished ones included.
const MAX_JOBS: usize = 500;

/// When a Job's folder was searched for checkpoints, and what was found.
type Looked = (protocol::Timestamp, Result<Saved, &'static str>);

/// This Machine's Jobs, cheap to clone.
#[derive(Clone)]
pub struct Jobs {
    store: Arc<Store>,
    sessions: SessionManager,
    host: JobHost,
    audit: LinkAudit,
    /// Jobs this daemon started itself; their shells are still being watched.
    own: Arc<std::sync::Mutex<std::collections::HashSet<JobId>>>,
    /// When this daemon began looking after the Jobs.
    since: protocol::Timestamp,
    /// One change at a time, so that no Job starts twice.
    changing: Arc<tokio::sync::Mutex<()>>,
    /// Before this time the queue does not check its Jobs again.
    next_look: Arc<std::sync::Mutex<i64>>,
    /// How firmly each Job over its time limit was told to stop.
    told: Arc<std::sync::Mutex<std::collections::HashMap<JobId, Stop>>>,
    /// The checkpoints of each Job, as last found.
    looked: Arc<std::sync::Mutex<std::collections::HashMap<JobId, Looked>>>,
    awake: awake::Awake,
}

impl Jobs {
    /// Jobs kept in `store` that run as `sessions`.
    pub fn new(
        store: Arc<Store>,
        sessions: SessionManager,
        host: JobHost,
        audit: LinkAudit,
    ) -> Self {
        Jobs {
            since: (host.clock)(),
            own: Arc::default(),
            store,
            sessions,
            host,
            audit,
            changing: Arc::default(),
            next_look: Arc::default(),
            told: Arc::default(),
            looked: Arc::default(),
            awake: awake::Awake::default(),
        }
    }

    /// Hold the Job whose start a daemon stop cut short. Call once at startup,
    /// before anything else; running Jobs are caught up by [`Jobs::tick`].
    pub fn recover(&self) -> Result<(), JobError> {
        for mut job in self.store.jobs()? {
            // With a Session, `tick` finds out whether the command began.
            let starting = job.state == JobState::Starting
                || (job.state == JobState::Resuming && !frozen(&job));
            if starting && job.session_id.is_none() {
                hold(&mut job);
                self.store.update_job(&job)?;
            }
        }
        Ok(())
    }

    /// Do what a client asked and return the Jobs and the queue as they are then.
    pub async fn answer(
        &self,
        request: ClientRequest,
        by: &InputSource,
    ) -> Result<(Vec<Job>, JobQueue), JobError> {
        match request {
            ClientRequest::AddJob { spec } => self.add(*spec, by).await?,
            ClientRequest::CheckJobs => self.check_all().await?,
            ClientRequest::StartJob { job_id } => self.start(job_id, by).await?,
            ClientRequest::AcceptJob { job_id } => self.accept(job_id, by).await?,
            ClientRequest::MoveJob { job_id, before } => self.move_before(job_id, before).await?,
            ClientRequest::CancelJob { job_id } => self.cancel(job_id, by).await?,
            ClientRequest::RemoveJob { job_id } => self.remove(job_id, by).await?,
            ClientRequest::ApproveJobList { jobs, ends_at } => {
                self.approve_list(jobs, ends_at, by).await?;
            }
            ClientRequest::EndJobList => self.end_list(by).await?,
            ClientRequest::SetHandsOff { on } => self.set_hands_off(on, by).await?,
            ClientRequest::PauseJob { job_id, how } => self.pause(job_id, how, by).await?,
            ClientRequest::ResumeJob { job_id } => self.resume(job_id, by).await?,
            ClientRequest::AnswerJob {
                job_id,
                question_id,
                answer,
            } => {
                self.answer_question(job_id, question_id, answer, by)
                    .await?;
            }
            ClientRequest::TakeMachine => self.take(by).await?,
            ClientRequest::GiveBackMachine => self.give_back(by).await?,
            ClientRequest::AnswerMachineUse {
                question_id,
                answer,
            } => self.answer_use(question_id, answer, by).await?,
            ClientRequest::SetMachineUse { settings } => self.set_use(settings, by).await?,
            ClientRequest::SetJobMessages { messages } => self.set_messages(messages, by).await?,
            _ => {}
        }
        Ok((self.list()?, self.queue()?))
    }

    /// Started and waiting Jobs in their order, then finished ones, newest first.
    pub fn list(&self) -> Result<Vec<Job>, JobError> {
        let all = self.store.jobs()?;
        let memory = all
            .iter()
            .any(|job| match job.state {
                JobState::Queued | JobState::Paused => job.spec.gpu_memory_bytes.is_some(),
                state => state == JobState::Running,
            })
            .then(|| (self.host.memory)());
        let now = (self.host.clock)();
        let mut shown: Vec<Job> = all
            .iter()
            .map(|job| {
                let mut job = job.clone();
                job.fingerprint = Some(plan::fingerprint(&job));
                if !job.state.is_finished() {
                    job.usual_ms = usual_ms(&job.spec, &all);
                }
                if job.state.is_waiting() {
                    let ended_badly = failed_before(&job.spec, &all);
                    if !ended_badly.is_empty() {
                        job.state = JobState::Blocked;
                        job.needs_accept = true;
                        job.reasons.extend(ended_badly);
                    }
                }
                if job.state == JobState::Queued {
                    job.reasons = runs::retry_text(&job).into_iter().collect();
                    job.reasons.extend(waits_for(&job, &all));
                    job.reasons.extend(
                        job.spec
                            .gpu_memory_bytes
                            .zip(memory.as_ref())
                            .and_then(|(needed, memory)| room::lack(needed, memory)),
                    );
                }
                if job.state == JobState::Paused && !frozen(&job) && !job.needs_accept {
                    // What it waits for, should the owner resume it now.
                    let lack = job.spec.gpu_memory_bytes.zip(memory.as_ref());
                    job.reasons
                        .extend(lack.and_then(|(needed, memory)| room::lack(needed, memory)));
                }
                if let Some(memory) = &memory {
                    let saved = self.last_saved(job.id).map(|(_, saved)| saved);
                    let held = held(memory, job.session_id);
                    job.pause_options = costs::options(&job, saved.as_ref(), held, now);
                }
                job.notes.extend(runs::long_text(&job, now));
                job
            })
            .collect();
        shown.sort_by_key(|job| match job.state {
            state if state.is_active() => (0, 0),
            state if state.is_waiting() => (1, 0),
            _ => (2, -job.ended_at.map_or(0, |at| at.0)),
        });
        Ok(shown)
    }

    /// Check a Job and put it at the end of the list.
    pub async fn add(&self, spec: JobSpec, by: &InputSource) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        let all = self.store.jobs()?;
        if all.len() >= MAX_JOBS {
            return Err(JobError::Full(MAX_JOBS));
        }
        if let Some(gone) = spec
            .after
            .iter()
            .find(|id| !all.iter().any(|job| job.id == **id))
        {
            return Err(JobError::Unknown(*gone));
        }
        let checked = self.look(vec![spec.clone()]).await?.pop();
        let mut job = Job::new(spec, (self.host.clock)());
        job.code = checked.as_ref().and_then(|found| found.code.clone());
        if let Some(checked) = checked {
            judge(&mut job, checked);
        }
        let job = self.store.insert_job(&job)?;
        self.record("ADDED", job.id, Some(by));
        Ok(())
    }

    /// Check every waiting Job again.
    pub async fn check_all(&self) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        let mut waiting: Vec<Job> = self.store.jobs()?;
        waiting.retain(|job| job.state.is_waiting());
        self.check_again(waiting).await?;
        self.look_now();
        Ok(())
    }

    /// The owner takes a held Job as it is now: today's code, no longer
    /// waiting for a Job that failed. It does not start it.
    pub async fn accept(&self, id: JobId, by: &InputSource) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        let mut job = self.get(id)?;
        if job.state == JobState::Paused && job.needs_accept {
            self.accept_paused(job).await?;
            self.record("ACCEPTED", id, Some(by));
            return Ok(());
        }
        if !job.state.is_waiting() {
            return Err(JobError::Started(job.spec.name));
        }
        let all = self.store.jobs()?;
        job.spec.after.retain(|before| {
            !all.iter()
                .any(|other| other.id == *before && ended_badly(other))
        });
        if let Some(checked) = self.look(vec![job.spec.clone()]).await?.pop() {
            job.code.clone_from(&checked.code);
            job.started_at = None;
            // Accepting starts nothing, so it does not let a retry go on either.
            job.retry_at = None;
            judge(&mut job, checked);
        }
        self.store.update_job(&job)?;
        self.record("ACCEPTED", id, Some(by));
        self.look_now();
        Ok(())
    }

    /// Move a waiting Job before another one, or to the end.
    pub async fn move_before(&self, id: JobId, before: Option<JobId>) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        self.waiting(id)?;
        if let Some(before) = before {
            self.waiting(before)?;
        }
        let mut order: Vec<JobId> = self.store.jobs()?.iter().map(|job| job.id).collect();
        if before == Some(id) {
            return Ok(());
        }
        order.retain(|other| *other != id);
        let place = before
            .and_then(|before| order.iter().position(|other| *other == before))
            .unwrap_or(order.len());
        order.insert(place, id);
        self.store.order_jobs(&order)?;
        Ok(())
    }

    /// Cancel a Job that is not over; its terminal, if it has one, is ended.
    pub async fn cancel(&self, id: JobId, by: &InputSource) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        self.settle()?;
        let mut job = self.get(id)?;
        self.end_for_good(&mut job, by)?;
        self.store.update_job(&job)?;
        Ok(())
    }

    /// Cancel this Job. The caller stores it.
    fn end_for_good(&self, job: &mut Job, by: &InputSource) -> Result<(), JobError> {
        if job.state.is_finished() {
            return Err(JobError::Over(job.spec.name.clone()));
        }
        // One that was stopped to go on later has no terminal, and its last
        // run is written down.
        let stopped = job.state == JobState::Paused && !frozen(job);
        // A Job that waits may still name the Session of an earlier run.
        let terminal = match job.session_id {
            Some(id) if job.state.is_active() && !self.is_over(job)? => Some(id),
            _ => None,
        };
        if let Some(session) = terminal {
            self.sessions.kill(session)?;
        }
        let paused_at = job.pause.as_ref().and_then(|pause| pause.paused_at);
        if let Some(pause) = job.pause.take() {
            // A frozen program gets no signal but this one.
            if !pause.processes.is_empty() {
                (self.host.tell)(&pause.processes, Tell::Wake);
            }
        }
        job.question = None;
        if let Some(paused) = paused_at {
            job.paused_ms += ((self.host.clock)().0 - paused.0).max(0);
        }
        if terminal.is_none() && matches!(job.state, JobState::Finishing | JobState::Pausing) {
            // Their terminal is gone, so nothing here can stop them.
            let left = std::mem::take(&mut job.reasons);
            job.notes.extend(left);
        }
        let now = (self.host.clock)();
        let ran = job.state.is_active() && !stopped;
        job.state = JobState::Cancelled;
        job.reasons = Vec::new();
        job.needs_accept = false;
        job.retry_at = None;
        if ran {
            runs::over(job, now);
        } else {
            job.ended_at = Some(now);
        }
        self.record("CANCELLED", job.id, Some(by));
        Ok(())
    }

    /// Take a finished Job off the list.
    pub async fn remove(&self, id: JobId, by: &InputSource) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        let job = self.get(id)?;
        if !job.state.is_finished() {
            return Err(JobError::NotOver(job.spec.name));
        }
        if let Some(waiting) = self
            .store
            .jobs()?
            .into_iter()
            .find(|other| other.state.is_waiting() && other.spec.after.contains(&id))
        {
            return Err(JobError::Needed {
                name: job.spec.name,
                by: waiting.spec.name,
            });
        }
        self.store.delete_job(id)?;
        self.record("REMOVED", id, Some(by));
        Ok(())
    }

    fn get(&self, id: JobId) -> Result<Job, JobError> {
        self.store.job(id)?.ok_or(JobError::Unknown(id))
    }

    fn waiting(&self, id: JobId) -> Result<Job, JobError> {
        let job = self.get(id)?;
        if job.state.is_waiting() {
            Ok(job)
        } else {
            Err(JobError::Started(job.spec.name))
        }
    }
}

/// GPU memory the processes of a Session hold, if the driver reports it.
fn held(memory: &room::Memory, session: Option<protocol::SessionId>) -> Option<u64> {
    let held: Vec<u64> = memory
        .gpus
        .iter()
        .flat_map(|gpu| &gpu.holders)
        .filter(|holder| session.is_some() && holder.session_id == session)
        .filter_map(|holder| holder.mem_bytes)
        .collect();
    (!held.is_empty()).then(|| held.iter().sum())
}
