//! What became of a started Job: its Session says whether the command began
//! and how it ended.

use super::{
    checks,
    rules::hold,
    runs::{self, Stop},
    JobError, Jobs,
};
use protocol::{Job, JobState, Session, SessionState};

/// How long after a restart a Job's shell has to report the command it began.
const REPORT_MS: i64 = 10_000;

impl Jobs {
    /// Catch up with started Jobs, then take the approved list one step
    /// further. Cheap when there is neither.
    pub async fn tick(&self) -> Result<(), JobError> {
        self.follow().await?;
        let advanced = self.advance().await;
        let busy = self.store.has_active_job()?
            || ((self.open_list()?.is_some() || self.store.has_job_retry()?)
                && !self.store.jobs_hands_off()?);
        self.awake.keep(busy, &self.host.keep_awake);
        advanced
    }

    async fn follow(&self) -> Result<(), JobError> {
        if !self.store.has_active_job()? {
            return Ok(());
        }
        let jobs = self.clone();
        let one = self.changing.clone().lock_owned().await;
        tokio::task::spawn_blocking(move || {
            let _one = one;
            jobs.settle()
        })
        .await?
    }

    /// Move each started Job on by what its Session says.
    pub(super) fn settle(&self) -> Result<(), JobError> {
        for mut job in self.store.jobs()? {
            if !job.state.is_active() {
                continue;
            }
            let before = job.clone();
            if job.state == JobState::Starting && job.session_id.is_some() {
                self.begin(&mut job)?;
            }
            if job.state == JobState::Running {
                let session = self.session(&job)?;
                if session
                    .as_ref()
                    .is_none_or(|session| session.state.is_finished())
                {
                    ended(&mut job, session.as_ref());
                }
            }
            if job.state == JobState::Finishing {
                self.finish(&mut job);
            }
            self.keep_to_limit(&mut job)?;
            if job.state.is_finished() {
                self.over(&mut job)?;
            }
            if job != before {
                self.store.update_job(&job)?;
            }
        }
        Ok(())
    }

    /// The run is over: write it down, and let the Job wait for another if the
    /// owner allowed one.
    fn over(&self, job: &mut Job) -> Result<(), JobError> {
        let now = (self.host.clock)();
        // Not when Sentinal stopped it, somebody closed its terminal, or the
        // Machine restarted: only when the command itself failed.
        let own_failure = job.stopping_at.is_none()
            && self.session(job)?.is_some_and(|session| {
                matches!(
                    session.state,
                    SessionState::Failed | SessionState::Completed
                )
            });
        runs::over(job, now);
        if let Ok(mut told) = self.told.lock() {
            told.remove(&job.id);
        }
        let kind = if job.state == JobState::Done {
            "DONE"
        } else {
            "FAILED"
        };
        self.record(kind, job.id, None);
        if own_failure && runs::may_retry(job, self.open_list()?.as_ref()) {
            runs::retry(job, now);
            self.record("WILL_RETRY", job.id, None);
        }
        Ok(())
    }

    /// Stop a Job that has reached its time limit, one step at a time. Hands
    /// off holds it back; a stop that has begun goes on.
    fn keep_to_limit(&self, job: &mut Job) -> Result<(), JobError> {
        let now = (self.host.clock)();
        let Some(stop) = runs::stop(job, now) else {
            return Ok(());
        };
        if job.stopping_at.is_none() {
            if self.store.jobs_hands_off()? {
                return Ok(());
            }
            job.stopping_at = Some(now);
            if job.state == JobState::Running {
                job.reasons = vec!["It reached its time limit and is being stopped.".into()];
            }
            // Written first, so that a restart goes on from here.
            self.store.update_job(job)?;
            self.record("TIME_LIMIT", job.id, None);
        } else {
            // After a restart the first signal counts as sent.
            let Ok(told) = self.told.lock() else {
                return Ok(());
            };
            let last = told.get(&job.id).copied().unwrap_or(Stop::Ask);
            if stop <= last && stop != Stop::Force {
                return Ok(());
            }
        }
        if let (Some(id), Some(session)) = (job.session_id, self.session(job)?) {
            let shell_runs = !session.state.is_finished();
            (self.host.signal)(id, session.pid, shell_runs, stop);
        }
        if let Ok(mut told) = self.told.lock() {
            told.insert(job.id, stop);
        }
        Ok(())
    }

    /// Did the command of a `STARTING` Job begin?
    fn begin(&self, job: &mut Job) -> Result<(), JobError> {
        let session = self.session(job)?;
        if session
            .as_ref()
            .is_none_or(|session| session.state.is_finished() || session.current_command.is_some())
        {
            job.state = JobState::Running;
            return Ok(());
        }
        let own = self.own.lock().is_ok_and(|own| own.contains(&job.id));
        let waited = (self.host.clock)().0 - self.since.0;
        if own || waited < REPORT_MS {
            return Ok(());
        }
        // The daemon that would have typed the command is gone.
        if let Some(session) = job.session_id.take() {
            self.sessions.kill(session)?;
        }
        hold(job);
        Ok(())
    }

    /// The command exited with 0, or was stopped at its limit: is anything left, and is the proof there?
    fn finish(&self, job: &mut Job) {
        let pid = self
            .session(job)
            .ok()
            .flatten()
            .and_then(|session| session.pid);
        let left = job
            .session_id
            .map(|session| (self.host.leftovers)(session, pid))
            .unwrap_or_default();
        if !left.is_empty() {
            job.reasons = vec![format!("Still running: {}.", left.join(", "))];
            return;
        }
        if job.stopping_at.is_some() {
            job.state = JobState::Failed;
            job.reasons = vec![runs::at_limit(job)];
            return;
        }
        job.reasons = Vec::new();
        job.state = JobState::Done;
        let Some(proof) = &job.spec.proof else { return };
        let cwd = checks::expand(&job.spec.cwd, &self.host.home);
        let modified = checks::within(&cwd, proof, &self.host.home)
            .metadata()
            .and_then(|metadata| metadata.modified());
        match modified {
            Err(_) => {
                job.state = JobState::Failed;
                job.reasons = vec![format!("It exited with 0, but {proof} is not there.")];
            }
            Ok(at) => {
                let at = at
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(0));
                if job.started_at.is_some_and(|started| at < started.0) {
                    job.notes
                        .push(format!("{proof} is older than this Job's start."));
                }
            }
        }
    }

    fn session(&self, job: &Job) -> Result<Option<Session>, JobError> {
        let Some(id) = job.session_id else {
            return Ok(None);
        };
        // A Session that ended while the daemon was down is only in the store.
        match self.sessions.session(id) {
            Ok(session) => Ok(Some(session)),
            Err(_) => Ok(self.store.session(id)?),
        }
    }
}

/// The Job's Session is over (or gone): how did the command end?
fn ended(job: &mut Job, session: Option<&Session>) {
    job.exit_code = session.and_then(|session| session.exit_code);
    let completed = session.is_some_and(|session| session.state == SessionState::Completed);
    if job.stopping_at.is_some() || (completed && job.exit_code == Some(0)) {
        job.state = JobState::Finishing;
        return;
    }
    job.state = JobState::Failed;
    job.reasons = vec![match job.exit_code {
        Some(code) => format!("It exited with code {code}."),
        None => "Its terminal ended before the command did.".into(),
    }];
}
