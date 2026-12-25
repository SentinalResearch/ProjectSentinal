//! The Jobs of this Machine (J2, `docs/JOB_QUEUE_DESIGN.md`): a list the owner
//! orders and starts by hand, one Job at a time. Nothing here starts a Job
//! unless the owner asked for that one.

mod audit;
pub mod checks;
mod error;
mod follow;
pub mod host;
pub mod room;
mod rules;

pub use error::JobError;
pub use host::JobHost;

use crate::{
    audit::InputSource,
    link_audit::LinkAudit,
    session_manager::{CreateSession, SessionManager},
};
use checks::{Checked, Place};
use protocol::{ClientRequest, Job, JobId, JobSpec, JobState, SessionOrigin};
use rules::{ended_badly, failed_before, hold, judge, usual_ms, waits_for};
use std::sync::Arc;
use store::Store;

/// Most Jobs kept, finished ones included.
const MAX_JOBS: usize = 500;
/// Most Jobs checked at the same time.
const CHECKS_AT_ONCE: usize = 8;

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
        }
    }

    /// Hold the Job whose start a daemon stop cut short. Call once at startup,
    /// before anything else; running Jobs are caught up by [`Jobs::tick`].
    pub fn recover(&self) -> Result<(), JobError> {
        for mut job in self.store.jobs()? {
            // With a Session, `tick` finds out whether the command began.
            if job.state == JobState::Starting && job.session_id.is_none() {
                hold(&mut job);
                self.store.update_job(&job)?;
            }
        }
        Ok(())
    }

    /// Do what a client asked and return the list as it is then.
    pub async fn answer(
        &self,
        request: ClientRequest,
        by: &InputSource,
    ) -> Result<Vec<Job>, JobError> {
        match request {
            ClientRequest::AddJob { spec } => self.add(spec, by).await?,
            ClientRequest::CheckJobs => self.check_all().await?,
            ClientRequest::StartJob { job_id } => self.start(job_id, by).await?,
            ClientRequest::AcceptJob { job_id } => self.accept(job_id, by).await?,
            ClientRequest::MoveJob { job_id, before } => self.move_before(job_id, before).await?,
            ClientRequest::CancelJob { job_id } => self.cancel(job_id, by).await?,
            ClientRequest::RemoveJob { job_id } => self.remove(job_id, by).await?,
            _ => {}
        }
        self.list()
    }

    /// Started and waiting Jobs in their order, then finished ones, newest first.
    pub fn list(&self) -> Result<Vec<Job>, JobError> {
        let all = self.store.jobs()?;
        let memory = all
            .iter()
            .any(|job| job.state == JobState::Queued && job.spec.gpu_memory_bytes.is_some())
            .then(|| (self.host.memory)());
        let mut shown: Vec<Job> = all
            .iter()
            .map(|job| {
                let mut job = job.clone();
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
                    job.reasons = waits_for(&job, &all);
                    job.reasons.extend(
                        job.spec
                            .gpu_memory_bytes
                            .zip(memory.as_ref())
                            .and_then(|(needed, memory)| room::lack(needed, memory)),
                    );
                }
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
        let mut job = Job {
            id: JobId(0),
            spec,
            state: JobState::Queued,
            reasons: Vec::new(),
            notes: Vec::new(),
            code: checked.as_ref().and_then(|found| found.code.clone()),
            needs_accept: false,
            session_id: None,
            exit_code: None,
            added_at: (self.host.clock)(),
            started_at: None,
            ended_at: None,
            usual_ms: None,
        };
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
        let specs = waiting.iter().map(|job| job.spec.clone()).collect();
        for (mut job, checked) in waiting.into_iter().zip(self.look(specs).await?) {
            judge(&mut job, checked);
            self.store.update_job(&job)?;
        }
        Ok(())
    }

    /// Start one waiting Job, after checking everything again.
    pub async fn start(&self, id: JobId, by: &InputSource) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        self.settle()?;
        let mut job = self.waiting(id)?;
        if let Some(checked) = self.look(vec![job.spec.clone()]).await?.pop() {
            judge(&mut job, checked);
            self.store.update_job(&job)?;
        }
        let all = self.store.jobs()?;
        let mut stops = failed_before(&job.spec, &all);
        if job.state == JobState::Blocked {
            stops.append(&mut job.reasons);
        }
        stops.extend(waits_for(&job, &all));
        if let Some(running) = all.iter().find(|other| other.state.is_active()) {
            stops.push(format!(
                "\"{}\" is still running. One Job runs at a time.",
                running.spec.name
            ));
        }
        if let Some(needed) = job.spec.gpu_memory_bytes {
            stops.extend(room::lack(needed, &(self.host.memory)()));
        }
        if !stops.is_empty() {
            return Err(JobError::NotReady(stops.join(" ")));
        }
        let command =
            checks::argv(&job.spec.command, &self.host.shell).map_err(JobError::NotReady)?;

        // Written first: a stop between here and the last line is seen at startup.
        job.state = JobState::Starting;
        job.started_at = Some((self.host.clock)());
        self.store.update_job(&job)?;
        self.record("STARTED", id, Some(by));
        let started = self
            .sessions
            .create(CreateSession {
                shell: Some(self.host.shell.clone()),
                cwd: Some(checks::expand(&job.spec.cwd, &self.host.home)),
                cols: 120,
                rows: 40,
                origin: SessionOrigin::Watch,
                title: Some(job.spec.name.clone()),
                command: Some(command),
                env: None,
                sandbox: false,
            })
            .await;
        match started {
            Ok(session) => {
                // `RUNNING` only once its shell says the command began.
                job.session_id = Some(session.id);
                if let Ok(mut own) = self.own.lock() {
                    own.insert(id);
                }
                self.store.update_job(&job)?;
                Ok(())
            }
            Err(error) => {
                job.state = JobState::Queued;
                job.started_at = None;
                self.store.update_job(&job)?;
                Err(error.into())
            }
        }
    }

    /// The owner takes a held Job as it is now: today's code, no longer
    /// waiting for a Job that failed. It does not start it.
    pub async fn accept(&self, id: JobId, by: &InputSource) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        let mut job = self.waiting(id)?;
        let all = self.store.jobs()?;
        job.spec.after.retain(|before| {
            !all.iter()
                .any(|other| other.id == *before && ended_badly(other))
        });
        if let Some(checked) = self.look(vec![job.spec.clone()]).await?.pop() {
            job.code.clone_from(&checked.code);
            job.started_at = None;
            judge(&mut job, checked);
        }
        self.store.update_job(&job)?;
        self.record("ACCEPTED", id, Some(by));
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
        if job.state.is_finished() {
            return Err(JobError::Over(job.spec.name));
        }
        if let (JobState::Starting | JobState::Running, Some(session)) = (job.state, job.session_id)
        {
            self.sessions.kill(session)?;
        }
        if job.state == JobState::Finishing {
            // Their terminal is gone, so nothing here can stop them.
            let left = std::mem::take(&mut job.reasons);
            job.notes.extend(left);
        }
        job.state = JobState::Cancelled;
        job.reasons = Vec::new();
        job.needs_accept = false;
        job.ended_at = Some((self.host.clock)());
        self.store.update_job(&job)?;
        self.record("CANCELLED", id, Some(by));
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

    /// Run the checks away from the async threads; `git` and a login shell
    /// may take seconds.
    async fn look(&self, specs: Vec<JobSpec>) -> Result<Vec<Checked>, JobError> {
        let host = self.host.clone();
        Ok(tokio::task::spawn_blocking(move || {
            let search_path = (!specs.is_empty()).then(|| (host.search_path)()).flatten();
            let place = Place {
                home: &host.home,
                shell: &host.shell,
                search_path: search_path.as_deref(),
                free_disk: &*host.free_disk,
            };
            // A few at a time: the app waits ten seconds for its answer.
            specs
                .chunks(CHECKS_AT_ONCE)
                .flat_map(|some| {
                    std::thread::scope(|scope| {
                        let running: Vec<_> = some
                            .iter()
                            .map(|spec| scope.spawn(|| checks::check(spec, &place)))
                            .collect();
                        running
                            .into_iter()
                            .map(|check| check.join().unwrap_or_else(|_| Checked::stopped()))
                            .collect::<Vec<_>>()
                    })
                })
                .collect()
        })
        .await?)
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
