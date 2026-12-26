//! The approved list on this Machine (J3): the owner approves it once, and it
//! runs without the control or a browser.

use super::{
    plan::{fingerprint, next, quiet, Step},
    room, runs, JobError, Jobs,
};
use crate::audit::InputSource;
use protocol::{
    Job, JobId, JobList, JobListEnd, JobListEndReason, JobQueue, JobState, ListedJob, Timestamp,
};

/// How long the queue waits when nothing in the list could start.
const LOOK_AGAIN_MS: i64 = 30_000;
/// One approval is for a night or a weekend, not for good.
const MAX_LIST_MS: i64 = 7 * 24 * 60 * 60 * 1_000;

impl Jobs {
    /// Approve Jobs exactly as the owner saw them. All of them, or none.
    pub async fn approve_list(
        &self,
        listed: Vec<ListedJob>,
        ends_at: Timestamp,
        by: &InputSource,
    ) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        self.settle()?;
        let now = (self.host.clock)();
        if ends_at <= now || ends_at.0 - now.0 > MAX_LIST_MS {
            return Err(JobError::NotReady(
                "The list must end within the next 7 days. Check this Machine's clock.".into(),
            ));
        }
        let all = self.store.jobs()?;
        let mut seen = Vec::new();
        for entry in &listed {
            let job = all.iter().find(|job| job.id == entry.job_id);
            match job {
                Some(job) if job.state.is_waiting() && fingerprint(job) == entry.fingerprint => {
                    seen.push(job.clone());
                }
                _ => return Err(JobError::OutOfDate),
            }
        }
        self.check_again(seen).await?;
        let shown = self.list()?;
        let held: Vec<String> = shown
            .iter()
            .filter(|job| job.state == JobState::Blocked)
            .filter(|job| listed.iter().any(|entry| entry.job_id == job.id))
            .map(|job| {
                format!(
                    "\"{}\" cannot run: {}",
                    job.spec.name,
                    job.reasons.join(" ")
                )
            })
            .collect();
        if !held.is_empty() {
            return Err(JobError::NotReady(held.join(" ")));
        }
        // A Job that waited to be tried again starts afresh with this list.
        for entry in &listed {
            let mut job = self.get(entry.job_id)?;
            if job.retry_at.take().is_some() {
                self.store.update_job(&job)?;
            }
        }
        if let Some(open) = self.open_list()? {
            self.close(open, JobListEndReason::Stopped, Some(by))?;
        }
        let list = self.store.insert_job_list(&JobList {
            id: 0,
            jobs: listed,
            approved_at: now,
            ends_at,
            ended: None,
        })?;
        self.record_list("LIST_APPROVED", Some(list.id), Some(by));
        self.look_now();
        Ok(())
    }

    /// Start nothing more from the list. A running Job goes on.
    pub async fn end_list(&self, by: &InputSource) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        if let Some(open) = self.open_list()? {
            self.close(open, JobListEndReason::Stopped, Some(by))?;
        }
        Ok(())
    }

    /// While on, the queue starts nothing. The owner's own Start still works.
    pub async fn set_hands_off(&self, on: bool, by: &InputSource) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        self.store.set_jobs_hands_off(on)?;
        self.record_list(
            if on { "HANDS_OFF_ON" } else { "HANDS_OFF_OFF" },
            None,
            Some(by),
        );
        self.look_now();
        Ok(())
    }

    /// The queue as the owner sees it.
    pub fn queue(&self) -> Result<JobQueue, JobError> {
        let (use_settings, in_use) = self.store.machine_use()?;
        Ok(JobQueue {
            list: self.store.last_job_list()?,
            hands_off: self.store.jobs_hands_off()?,
            notes: self.awake.note().into_iter().collect(),
            in_use,
            use_settings: Some(use_settings),
            messages: Some(self.store.job_messages()?.0),
            messages_reach: (self.host.reaches)(),
        })
    }

    /// Take the approved list one step further, and try a Job again that the
    /// owner started. Cheap when there is neither.
    pub(super) async fn advance(&self) -> Result<(), JobError> {
        if self.store.machine_use()?.1.is_some() {
            // The owner has this Machine: the queue starts nothing.
            return self.go_on_with_use().await;
        }
        if self.open_list()?.is_none() && !self.store.has_job_retry()? {
            return Ok(());
        }
        let _one = self.changing.lock().await;
        // Read again: it may have been ended while this waited for its turn.
        let open = self.open_list()?;
        let now = (self.host.clock)();
        let hands_off = self.store.jobs_hands_off()?;
        let mut all = self.store.jobs()?;
        for job in &mut all {
            if runs::forgotten(job, open.as_ref(), now) {
                self.give_up(job)?;
            }
        }
        let mut ready: Vec<JobId> = Vec::new();
        if !hands_off && quiet(&all, now) {
            let due = runs::due(&all, open.as_ref(), now);
            ready.extend(due.iter().map(|job| job.id));
        }
        if let Some(list) = &open {
            match next(list, &all, now, hands_off) {
                Step::Wait => {}
                Step::End(reason) => return self.close(list.clone(), reason, None),
                Step::Try(listed) => ready.extend(listed),
            }
        }
        if ready.is_empty() || !self.may_look(now) {
            return Ok(());
        }
        let jobs = ready
            .iter()
            .filter_map(|id| self.store.job(*id).transpose())
            .collect::<Result<Vec<Job>, _>>()?;
        self.check_again(jobs).await?;
        let memory = (self.host.memory)();
        for id in ready {
            let job = self.get(id)?;
            let fits = job
                .spec
                .gpu_memory_bytes
                .is_none_or(|needed| room::lack(needed, &memory).is_none());
            if job.state == JobState::Queued && fits {
                let gpu = job
                    .spec
                    .gpu_memory_bytes
                    .and_then(|needed| room::choose(needed, &memory));
                let list = open
                    .as_ref()
                    .filter(|list| list.jobs.iter().any(|listed| listed.job_id == id));
                self.open(job, gpu, list.map(|list| list.id), None).await?;
                self.look_now();
                return Ok(());
            }
        }
        Ok(())
    }

    /// The approved list, unless it is over.
    pub(super) fn open_list(&self) -> Result<Option<JobList>, JobError> {
        Ok(self
            .store
            .last_job_list()?
            .filter(|list| list.ended.is_none()))
    }

    fn close(
        &self,
        mut list: JobList,
        reason: JobListEndReason,
        by: Option<&InputSource>,
    ) -> Result<(), JobError> {
        // First, or a stop in between would leave retries that no list allows.
        for mut job in self.store.jobs()? {
            if job.retry_at.is_some() && list.jobs.iter().any(|listed| listed.job_id == job.id) {
                self.give_up(&mut job)?;
            }
        }
        list.ended = Some(JobListEnd {
            at: (self.host.clock)(),
            reason,
        });
        self.store.update_job_list(&list)?;
        self.record_list("LIST_ENDED", Some(list.id), by);
        Ok(())
    }

    fn give_up(&self, job: &mut Job) -> Result<(), JobError> {
        runs::give_up(job);
        self.store.update_job(job)?;
        self.record("GAVE_UP", job.id, None);
        Ok(())
    }

    /// Forget the pause after a look that found nothing to start.
    pub(super) fn look_now(&self) {
        if let Ok(mut next_look) = self.next_look.lock() {
            *next_look = 0;
        }
    }

    /// Checking runs `git` and a login shell, so it is not done at every tick.
    fn may_look(&self, now: Timestamp) -> bool {
        let Ok(mut next_look) = self.next_look.lock() else {
            return false;
        };
        // Further ahead than it was ever set: the clock was set back.
        if (now.0 + 1..=now.0 + LOOK_AGAIN_MS).contains(&*next_look) {
            return false;
        }
        *next_look = now.0 + LOOK_AGAIN_MS;
        true
    }
}
