//! `sentinal job run`, `end` and `hands-off`: the approved list (J3).

use crate::{
    client::DaemonClient,
    job_args::Switch,
    job_command::{ask_all, JobCommandError},
    job_pause,
    job_text::{plain, span},
};
use protocol::{
    ClientRequest, Job, JobId, JobListEndReason, JobQueue, JobState, ListedJob, Timestamp,
};
use std::{fmt::Write as _, io::Write, process::ExitCode};

const HOUR_MS: i64 = 3_600_000;

/// Show the Jobs, and approve them when the owner said `--yes`.
pub(crate) async fn run(
    client: &mut DaemonClient,
    ids: &[u64],
    hours: u32,
    yes: bool,
    how: &str,
    now: Timestamp,
    out: &mut dyn Write,
) -> Result<ExitCode, JobCommandError> {
    let (jobs, queue) = ask_all(client, ClientRequest::ListJobs).await?;
    if queue.is_none() {
        return Err(JobCommandError::Refused(
            "the Sentinal on that Machine is too old for this; update it first".into(),
        ));
    }
    let chosen = choose(&jobs, ids).map_err(JobCommandError::Refused)?;
    if !yes {
        let _ = write!(out, "{}", preview(&chosen, hours));
        let ids: Vec<String> = chosen.iter().map(|job| job.id.to_string()).collect();
        let _ = writeln!(
            out,
            "Nothing was started. Approve them with: {how} {} --hours {hours} --yes",
            ids.join(" ")
        );
        return Ok(ExitCode::SUCCESS);
    }
    let request = ClientRequest::ApproveJobList {
        jobs: chosen
            .iter()
            .map(|job| ListedJob {
                job_id: job.id,
                fingerprint: job.fingerprint.clone().unwrap_or_default(),
            })
            .collect(),
        ends_at: Timestamp(now.0 + i64::from(hours) * HOUR_MS),
    };
    let (jobs, queue) = ask_all(client, request).await?;
    let _ = write!(out, "{}", text(queue.as_ref(), &jobs, now));
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn end(
    client: &mut DaemonClient,
    out: &mut dyn Write,
) -> Result<(), JobCommandError> {
    ask_all(client, ClientRequest::EndJobList).await?;
    let _ = writeln!(out, "Nothing more starts by itself. A running Job goes on.");
    Ok(())
}

pub(crate) async fn hands_off(
    client: &mut DaemonClient,
    switch: Switch,
    out: &mut dyn Write,
) -> Result<(), JobCommandError> {
    let on = switch == Switch::On;
    ask_all(client, ClientRequest::SetHandsOff { on }).await?;
    let _ = writeln!(
        out,
        "{}",
        if on {
            "Hands off is on: the queue starts nothing. A running Job goes on."
        } else {
            "Hands off is off: an approved list goes on."
        }
    );
    Ok(())
}

/// The Jobs to approve, in the order given; every ready one without IDs.
fn choose<'a>(jobs: &'a [Job], ids: &[u64]) -> Result<Vec<&'a Job>, String> {
    if ids.is_empty() {
        let ready: Vec<_> = jobs
            .iter()
            .filter(|job| job.state == JobState::Queued)
            .collect();
        return if ready.is_empty() {
            Err("no Job is ready".into())
        } else {
            Ok(ready)
        };
    }
    ids.iter()
        .map(|id| {
            let job = jobs
                .iter()
                .find(|job| job.id == JobId(*id))
                .ok_or_else(|| format!("there is no Job {id} on this Machine"))?;
            if job.state == JobState::Queued {
                Ok(job)
            } else {
                Err(format!("Job {id} is not ready: sentinal job status {id}"))
            }
        })
        .collect()
}

fn preview(jobs: &[&Job], hours: u32) -> String {
    let mut text = String::new();
    for (place, job) in (1..).zip(jobs) {
        let usual = job.usual_ms.map_or("time not known".into(), |ms| {
            format!("usually {}", span(ms))
        });
        let _ = writeln!(text, "{place:>3}. {} · {usual}", plain(&job.spec.name));
        let _ = writeln!(text, "     {}", plain(&job.spec.command));
        let _ = writeln!(text, "     in {}", plain(&job.spec.cwd));
    }
    let _ = writeln!(
        text,
        "One runs at a time. Nothing starts after {hours} hours."
    );
    text
}

/// What the queue does, above the list; empty when it does nothing.
pub fn text(queue: Option<&JobQueue>, jobs: &[Job], now: Timestamp) -> String {
    let Some(queue) = queue else {
        return String::new();
    };
    let mut text = String::new();
    if let Some(list) = &queue.list {
        let left = list
            .jobs
            .iter()
            .filter(|listed| {
                jobs.iter()
                    .any(|job| job.id == listed.job_id && !job.state.is_finished())
            })
            .count();
        let total = list.jobs.len();
        match list.ended {
            None => {
                let _ = writeln!(
                    text,
                    "Approved list: {left} of {total} left; it ends in {}.",
                    span(list.ends_at.0 - now.0)
                );
            }
            // Its end is news for a day.
            Some(end) if now.0 - end.at.0 < 24 * HOUR_MS => {
                let _ = writeln!(
                    text,
                    "The approved list is over: {}.",
                    match end.reason {
                        JobListEndReason::Finished => "none of its Jobs is left to run",
                        JobListEndReason::Time => "its time was up",
                        JobListEndReason::Stopped => "you ended it",
                        JobListEndReason::Unsure =>
                            "Sentinal stopped while starting a Job, which may be running",
                    }
                );
            }
            Some(_) => {}
        }
    }
    text += &job_pause::in_use(queue, jobs);
    if queue.hands_off {
        text.push_str("Hands off is on: the queue starts nothing.\n");
    }
    for note in &queue.notes {
        let _ = writeln!(text, "{}", plain(note));
    }
    text
}
