//! What `sentinal job` sends and prints. Pure: no I/O, no clock.

use crate::{job_args::NewJob, job_pause};
use protocol::Timestamp;
use protocol::{job::MAX_JOB_NAME_CHARS, recipe::shell_quote, Job, JobId, JobSpec, JobState};
use std::fmt::Write as _;

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
/// Finished Jobs shown without `--all`.
const RECENT: usize = 5;
const NAME_WIDTH: usize = 40;

/// The Job to add. `here` is the folder for a missing or relative `--cwd`;
/// `None` when the Job goes to another Machine.
pub fn spec(new: NewJob, here: Option<&str>) -> Result<JobSpec, String> {
    let command = match new.command.as_slice() {
        // One argument is a line of shell, as typed on the web page.
        [line] => line.clone(),
        words => words
            .iter()
            .map(|word| shell_quote(word))
            .collect::<Vec<_>>()
            .join(" "),
    };
    let cwd = match (new.cwd, here) {
        (Some(cwd), _) if cwd.starts_with('/') || cwd == "~" || cwd.starts_with("~/") => cwd,
        (Some(cwd), Some(here)) => std::path::Path::new(here)
            .join(cwd)
            .to_string_lossy()
            .into_owned(),
        (None, Some(here)) => here.to_owned(),
        (Some(_), None) => {
            return Err("--cwd on another Machine is a full path, or starts with ~/".into())
        }
        (None, None) => {
            return Err("give the folder on that Machine with --cwd, e.g. --cwd '~/work'".into())
        }
    };
    let gpu_memory_bytes = match new.gpu {
        Some(gb) if gb.is_finite() && gb > 0.0 && gb <= 100_000.0 => {
            // Bounded above, so it fits.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let bytes = (gb * GIB).round() as u64;
            Some(bytes)
        }
        Some(_) => return Err("--gpu is the memory it needs in GB, e.g. --gpu 20".into()),
        None => None,
    };
    let spec = JobSpec {
        name: new
            .name
            .unwrap_or_else(|| clip(&command, MAX_JOB_NAME_CHARS)),
        cwd,
        command,
        inputs: new.needs,
        after: new.after.into_iter().map(JobId).collect(),
        gpu_memory_bytes,
        proof: new.proof,
        retries: new.retries,
        time_limit_ms: new.time_limit,
        resume: new.resume,
        checkpoints: new.checkpoints,
        stop_with_term: new.stop_with_term,
        ask_first: new.ask_first,
    };
    spec.validate().map_err(|error| error.to_string())?;
    Ok(spec)
}

/// `90m`, `12h` or `2d` in milliseconds.
pub(crate) fn parse_span(text: &str) -> Result<i64, String> {
    let (number, minutes) = match text.char_indices().next_back() {
        Some((end, 'm')) => (&text[..end], 1),
        Some((end, 'h')) => (&text[..end], 60),
        Some((end, 'd')) => (&text[..end], 24 * 60),
        _ => ("", 0),
    };
    number
        .parse::<u32>()
        .ok()
        .map(|number| i64::from(number) * minutes * 60_000)
        .filter(|ms| protocol::job::JOB_TIME_LIMIT_MS.contains(ms))
        .ok_or_else(|| "a time is 1m to 30d, e.g. 90m, 12h or 2d".into())
}

/// The word for a state, as on the Jobs page.
pub fn word(state: JobState) -> &'static str {
    match state {
        JobState::Queued => "Ready",
        JobState::Blocked => "Blocked",
        JobState::Starting => "Starting",
        JobState::Running => "Running",
        JobState::Finishing => "Finishing",
        JobState::Pausing => "Pausing",
        JobState::Paused => "Paused",
        JobState::Resuming => "Resuming",
        JobState::Done => "Done",
        JobState::Failed => "Failed",
        JobState::Cancelled => "Cancelled",
    }
}

/// The list in the daemon's order, with what stands in each Job's way.
pub fn list(jobs: &[Job], all: bool, now: Timestamp) -> String {
    if jobs.is_empty() {
        return "No Jobs. Add one: sentinal job add -- COMMAND\n".into();
    }
    let mut text = format!(
        "{:>5}  {:<9}  {:<NAME_WIDTH$}  TIME\n",
        "ID", "STATE", "NAME"
    );
    let mut finished = 0;
    for job in jobs {
        if job.state.is_finished() {
            finished += 1;
            if finished > RECENT && !all {
                continue;
            }
        }
        let _ = writeln!(
            text,
            "{:>5}  {:<9}  {:<NAME_WIDTH$}  {}",
            job.id.0,
            word(job.state),
            clip(&job.spec.name, NAME_WIDTH),
            time(job, now)
        );
        for reason in &job.reasons {
            let _ = writeln!(text, "       {}", plain(reason));
        }
    }
    if finished > RECENT && !all {
        let _ = writeln!(
            text,
            "and {} more finished: sentinal job ls --all",
            finished - RECENT
        );
    }
    text
}

/// Everything about one Job. `terminal` is the command that opens its Session.
pub fn status(job: &Job, terminal: Option<&str>, now: Timestamp) -> String {
    let mut text = format!(
        "Job {} · {} · {}\n",
        job.id.0,
        plain(&job.spec.name),
        word(job.state)
    );
    let mut line = |label: &str, value: &str| {
        let _ = writeln!(text, "  {label:<9} {}", plain(value));
    };
    line("Time", &time(job, now));
    line("Command", &job.spec.command);
    line("Folder", &job.spec.cwd);
    if let Some(bytes) = job.spec.gpu_memory_bytes {
        line("GPU", &gigabytes(bytes));
    }
    for input in &job.spec.inputs {
        line("Needs", input);
    }
    for before in &job.spec.after {
        line("After", &format!("Job {before}"));
    }
    if let Some(proof) = &job.spec.proof {
        line("Proof", proof);
    }
    if let Some(retries) = job.spec.retries {
        line("Retries", &format!("up to {retries}"));
    }
    if let Some(limit) = job.spec.time_limit_ms {
        line("Limit", &span(limit));
    }
    if let Some(code) = &job.code {
        let commit: String = code.commit.chars().take(10).collect();
        let dirty = if code.dirty { ", with changes" } else { "" };
        line("Code", &format!("{commit}{dirty}"));
    }
    if let Some(exit) = job.exit_code {
        line("Exit code", &exit.to_string());
    }
    // The only run of a finished Job is what the lines above already say.
    let told = job.state.is_finished() && job.runs.len() == 1;
    for (index, run) in job.runs.iter().enumerate().filter(|_| !told) {
        let session = run
            .session_id
            .map_or(String::new(), |id| format!(", Session {}", id.0));
        let reason = run.reason.as_deref().unwrap_or("Done.");
        let took = span(run.ended_at.0 - run.started_at.0);
        line(
            &format!("Run {}", index + 1),
            &format!("{took}{session}: {reason}"),
        );
    }
    for reason in &job.reasons {
        line("Why", reason);
    }
    for note in &job.notes {
        line("Note", note);
    }
    for (label, value) in job_pause::details(job, now) {
        line(label, &value);
    }
    if job.needs_accept {
        line("Held", &format!("sentinal job accept {}", job.id.0));
    }
    if let Some(terminal) = terminal {
        line("Terminal", terminal);
    }
    text
}

/// One line for a Job after a change or at its end.
pub fn summary(job: &Job, now: Timestamp) -> String {
    let mut text = format!(
        "Job {} · {} · {} · {}\n",
        job.id.0,
        plain(&job.spec.name),
        word(job.state),
        time(job, now)
    );
    for detail in job.reasons.iter().chain(&job.notes) {
        let _ = writeln!(text, "  {}", plain(detail));
    }
    if job.question.is_some() {
        let _ = writeln!(text, "  It asks: sentinal job status {}", job.id.0);
    }
    text
}

/// Bytes as `20 GB`.
pub(crate) fn gigabytes(bytes: u64) -> String {
    // GPU sizes are far below 2^52 bytes.
    #[allow(clippy::cast_precision_loss)]
    let gb = bytes as f64 / GIB;
    format!("{} GB", (gb * 10.0).round() / 10.0)
}

fn time(job: &Job, now: Timestamp) -> String {
    let usual = job.usual_ms.map(span);
    let paused = job.pause.as_ref().and_then(|pause| pause.paused_at);
    if let (JobState::Paused, Some(paused)) = (job.state, paused) {
        return format!("for {}", span(now.0 - paused.0));
    }
    match (job.started_at, job.ended_at) {
        (Some(start), Some(end)) => format!(
            "took {}, {} ago",
            span(end.0 - start.0 - job.paused_ms),
            span(now.0 - end.0)
        ),
        (None, Some(end)) => format!("{} ago", span(now.0 - end.0)),
        (Some(start), None) if job.state.is_active() => format!(
            "for {}, {}",
            span(now.0 - start.0 - job.paused_ms),
            usual.map_or("usual time not known".into(), |usual| format!(
                "usually {usual}"
            ))
        ),
        _ => usual.map_or("time not known".into(), |usual| format!("usually {usual}")),
    }
}

pub(crate) fn span(ms: i64) -> String {
    let seconds = ms.max(0) / 1_000;
    match seconds {
        0..=59 => format!("{seconds}s"),
        60..=3_599 => format!("{}m", seconds / 60),
        3_600..=172_799 => format!("{}h {}m", seconds / 3_600, seconds / 60 % 60),
        _ => format!("{}d", seconds / 86_400),
    }
}

/// Names and paths come from another program: no control characters.
pub(crate) fn plain(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn clip(text: &str, width: usize) -> String {
    let text = plain(text);
    if text.chars().count() <= width {
        return text;
    }
    let kept: String = text.chars().take(width.saturating_sub(1)).collect();
    format!("{kept}…")
}
