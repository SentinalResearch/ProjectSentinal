//! What each way of pausing a running Job costs (J4). No I/O and no clock.

use crate::checkpoints::Saved;
use protocol::{Job, JobState, PauseHow, PauseOption, Timestamp};

/// A checkpoint this young needs no waiting for the next one.
pub(super) const FRESH_MS: i64 = 60_000;

/// The ways `job` can be paused now. `saved` is what was found of its
/// checkpoints, and `held` the GPU memory it holds.
pub(super) fn options(
    job: &Job,
    saved: Option<&Result<Saved, &'static str>>,
    held: Option<u64>,
    now: Timestamp,
) -> Vec<PauseOption> {
    if !can_pause(job) {
        return Vec::new();
    }
    let waits = job.state == JobState::Pausing;
    let option = |how, loses_ms, ready_in_ms, keeps_bytes| PauseOption {
        how,
        loses_ms,
        ready_in_ms,
        keeps_bytes,
    };
    let mut options = Vec::new();
    // Without a way to go on, stopping it would not be a pause.
    if job.spec.resume.is_some() {
        if let Some(Ok(saved)) = saved {
            if !waits {
                let wait = next_save(job, saved, now);
                let loses = Some(FRESH_MS);
                options.push(option(PauseHow::AfterCheckpoint, loses, wait, None));
            }
            let loses = Some(unsaved(job, saved, now));
            options.push(option(PauseHow::Now, loses, Some(0), None));
        } else {
            options.push(option(PauseHow::Now, None, Some(0), None));
        }
    }
    options.push(option(PauseHow::Freeze, Some(0), Some(0), held));
    options
}

/// It runs, or it still waits for a checkpoint and the owner may choose again.
pub(super) fn can_pause(job: &Job) -> bool {
    let waits = job.pause.as_ref().is_some_and(|pause| {
        pause.how == PauseHow::AfterCheckpoint && pause.signalled_at.is_none()
    });
    job.stopping_at.is_none()
        && (job.state == JobState::Running || (job.state == JobState::Pausing && waits))
}

/// How long until the next checkpoint, if they come at regular times.
pub(super) fn next_save(job: &Job, saved: &Saved, now: Timestamp) -> Option<i64> {
    let newest = saved.newest.as_ref()?.saved_at.0;
    let age = now.0 - newest;
    if age < FRESH_MS {
        return Some(0);
    }
    let began = part_start(job)?;
    if newest < began {
        return None;
    }
    let before = saved.before.map_or(began, |before| before.0.max(began));
    let usual = newest - before;
    // One that is long overdue says that they do not come regularly.
    (usual > 0 && age <= usual + usual / 4).then(|| (usual - age).max(0))
}

/// How much work is not in a checkpoint yet.
fn unsaved(job: &Job, saved: &Saved, now: Timestamp) -> i64 {
    let began = part_start(job).unwrap_or(now.0);
    match &saved.newest {
        Some(newest) => now.0 - newest.saved_at.0.max(began),
        None => now.0 - job.started_at.unwrap_or(now).0 - job.paused_ms,
    }
    .max(0)
}

/// When the Session it runs in now began.
fn part_start(job: &Job) -> Option<i64> {
    job.resumed_at.or(job.started_at).map(|at| at.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::plan::tests::job;
    use protocol::CheckpointSeen;

    const MIN: i64 = 60_000;

    fn running(resume: bool) -> Job {
        let mut job = job(1, JobState::Running);
        job.started_at = Some(Timestamp(0));
        job.spec.resume = resume.then(|| "go on".into());
        job
    }

    fn saved(before: Option<i64>, newest: i64) -> Saved {
        Saved {
            newest: Some(CheckpointSeen {
                path: "a.pt".into(),
                saved_at: Timestamp(newest * MIN),
                size_bytes: 1,
            }),
            before: before.map(|at| Timestamp(at * MIN)),
        }
    }

    fn costs(job: &Job, saved: Saved, now: i64) -> Vec<(PauseHow, Option<i64>, Option<i64>)> {
        options(job, Some(&Ok(saved)), None, Timestamp(now * MIN))
            .into_iter()
            .map(|option| {
                (
                    option.how,
                    option.loses_ms.map(|ms| ms / MIN),
                    option.ready_in_ms.map(|ms| ms / MIN),
                )
            })
            .collect()
    }

    #[test]
    fn a_job_that_cannot_resume_can_only_be_frozen() {
        assert_eq!(
            costs(&running(false), saved(None, 5), 10),
            [(PauseHow::Freeze, Some(0), Some(0))]
        );
        let mut starting = running(true);
        starting.state = JobState::Starting;
        assert!(options(&starting, None, None, Timestamp(0)).is_empty());
    }

    #[test]
    fn the_next_checkpoint_is_expected_after_the_usual_wait() {
        let job = running(true);
        // Saved at 20 and 50, now 68: the next at 80, and 18 minutes at risk.
        assert_eq!(
            costs(&job, saved(Some(20), 50), 68),
            [
                (PauseHow::AfterCheckpoint, Some(1), Some(12)),
                (PauseHow::Now, Some(18), Some(0)),
                (PauseHow::Freeze, Some(0), Some(0)),
            ]
        );
        let wait = |saved, now| next_save(&job, &saved, Timestamp(now * MIN)).map(|ms| ms / MIN);
        assert_eq!(wait(saved(None, 30), 40), Some(20), "the first one took 30");
        assert_eq!(wait(saved(Some(20), 50), 84), Some(0), "a little late");
        assert_eq!(wait(saved(Some(20), 50), 90), None, "long overdue");
        assert_eq!(wait(Saved::default(), 90), None);
    }

    #[test]
    fn a_checkpoint_from_before_a_resume_says_nothing_about_the_next() {
        let mut job = running(true);
        job.resumed_at = Some(Timestamp(100 * MIN));
        job.paused_ms = 40 * MIN;
        assert_eq!(
            costs(&job, saved(Some(20), 50), 110),
            [
                (PauseHow::AfterCheckpoint, Some(1), None),
                (PauseHow::Now, Some(10), Some(0)),
                (PauseHow::Freeze, Some(0), Some(0)),
            ]
        );
        assert_eq!(
            costs(&job, Saved::default(), 110)[1],
            (PauseHow::Now, Some(70), Some(0)),
            "without any checkpoint all work is lost"
        );
    }
}
