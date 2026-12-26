//! Checking a Job and opening its terminal.

use super::{
    checks::{self, Checked, Place},
    room,
    rules::{failed_before, holds_machine, judge, waits_for},
    JobError, Jobs,
};
use crate::{audit::InputSource, session_manager::CreateSession};
use protocol::{Job, JobId, JobSpec, JobState, SessionOrigin};

/// Most Jobs checked at the same time.
const CHECKS_AT_ONCE: usize = 8;

impl Jobs {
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
        if let Some(running) = all.iter().find(|other| holds_machine(other)) {
            stops.push(format!(
                "\"{}\" is still running. One Job runs at a time.",
                running.spec.name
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
        self.open(job, gpu, None, Some(by)).await
    }

    /// Open the terminal of a Job whose checks passed. It sees only `gpu`,
    /// where this Machine has several. `list` is the approved
    /// list that decided it, or `by` the owner who pressed Start.
    pub(super) async fn open(
        &self,
        mut job: Job,
        gpu: Option<u32>,
        list: Option<u64>,
        by: Option<&InputSource>,
    ) -> Result<(), JobError> {
        let id = job.id;
        let line = match &job.spec.resume {
            Some(resume) if job.resumes => resume,
            _ => &job.spec.command,
        };
        let command = checks::argv(line, &self.host.shell, gpu).map_err(JobError::NotReady)?;

        let before = job.clone();
        job.notes.retain(|note| !note.starts_with("Uses GPU "));
        if let Some(gpu) = gpu {
            job.notes.push(format!("Uses GPU {gpu}."));
        }
        // An earlier run is in `runs`; its Session must not be taken for this one's.
        job.session_id = None;
        job.exit_code = None;
        job.retry_at = None;
        job.list_id = list;
        // Written first: a stop between here and the last line is seen at startup.
        let now = (self.host.clock)();
        if job.state == JobState::Paused {
            let since = job.pause.as_ref().and_then(|pause| pause.paused_at);
            job.paused_ms += since.map_or(0, |at| (now.0 - at.0).max(0));
            job.resumed_at = Some(now);
            job.reasons = Vec::new();
            job.state = JobState::Resuming;
        } else {
            job.started_at = Some(now);
            job.state = JobState::Starting;
        }
        self.store.update_job(&job)?;
        self.record_start(id, list, by);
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
                self.store.update_job(&before)?;
                Err(error.into())
            }
        }
    }

    /// Check these waiting Jobs again and keep what was found.
    pub(super) async fn check_again(&self, jobs: Vec<Job>) -> Result<(), JobError> {
        let specs = jobs.iter().map(|job| job.spec.clone()).collect();
        for (mut job, checked) in jobs.into_iter().zip(self.look(specs).await?) {
            judge(&mut job, checked);
            self.store.update_job(&job)?;
        }
        Ok(())
    }

    /// Run the checks away from the async threads; `git` and a login shell
    /// may take seconds.
    pub(super) async fn look(&self, specs: Vec<JobSpec>) -> Result<Vec<Checked>, JobError> {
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
}
