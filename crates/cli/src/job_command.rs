//! `sentinal job`: a Machine's Jobs from the terminal, over the same
//! owner-only requests as the Jobs page. Another Machine is reached through
//! the control with the owner's sign-in, as `sentinal watch` does.

use crate::{
    client::{ClientError, DaemonClient},
    job_args::{Asked, JobAction, JobArgs},
    job_list, job_messages, job_pause, job_text, login,
};
use protocol::{ClientRequest, DaemonMessage, Job, JobId, JobQueue, JobState, PauseHow, Timestamp};
use std::{io::Write, path::Path, process::ExitCode, time::Duration};

/// How often `wait` looks, and how many failed looks in a row end it.
const LOOK_EVERY: Duration = Duration::from_secs(2);
const LOST_AFTER: u32 = 60;

/// How `sentinal job` reaches its Machine, and from where it was called.
pub struct Place<'a> {
    /// This Machine's daemon.
    pub urls: &'a [String],
    /// Its token; the sign-in to the control is kept beside it.
    pub token_file: &'a Path,
    /// The current folder.
    pub here: Option<String>,
    /// A person's terminal is attached. Changes need one.
    pub terminal: bool,
    /// Now, in Unix milliseconds.
    pub now: fn() -> Timestamp,
}

/// Why a Job command stopped.
#[derive(Debug, thiserror::Error)]
pub enum JobCommandError {
    /// The daemon could not be asked.
    #[error(transparent)]
    Client(#[from] ClientError),
    /// The control could not be asked.
    #[error(transparent)]
    Remote(#[from] login::RemoteError),
    /// The Machine said no, in its own words.
    #[error("{0}")]
    Refused(String),
    /// Wrong use.
    #[error("{0}")]
    Usage(String),
}

/// The Machine whose list is used.
enum Target {
    Here,
    Other {
        name: String,
        url: String,
        token: String,
    },
}

/// Run one `sentinal job` command.
pub async fn run(
    args: JobArgs,
    place: &Place<'_>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> ExitCode {
    match act(args, place, out, err).await {
        Ok(code) => code,
        Err(error) => {
            let _ = writeln!(err, "sentinal job: {error}");
            match error {
                JobCommandError::Usage(_) => ExitCode::from(2),
                JobCommandError::Refused(_) => ExitCode::FAILURE,
                JobCommandError::Client(_) | JobCommandError::Remote(_) => ExitCode::from(3),
            }
        }
    }
}

async fn act(
    args: JobArgs,
    place: &Place<'_>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, JobCommandError> {
    let JobArgs {
        action,
        machine,
        json,
    } = args;
    let action = action.unwrap_or(JobAction::List { all: false });
    // The owner decides what runs (design, D3). A coding agent's commands
    // have no terminal; this stops a mistake, not a determined program.
    if action.changes() && !place.terminal {
        return Err(JobCommandError::Usage(
            "only the owner changes the list, from their own terminal or the Jobs page. Without a terminal, use ls, status and wait".into(),
        ));
    }
    let target = find(machine.as_deref(), place).await?;
    let mut client = target.connect(place).await?;
    let now = (place.now)();
    let id = match action {
        JobAction::List { all } => {
            let (jobs, queue) = ask_all(&mut client, ClientRequest::ListJobs).await?;
            print(out, json, &jobs, || {
                let queue = job_list::text(queue.as_ref(), &jobs, now);
                queue + job_text::list(&jobs, all, now).as_str()
            });
            return Ok(ExitCode::SUCCESS);
        }
        JobAction::Run { ids, hours, yes } => {
            let how = target.command("run", None);
            return job_list::run(&mut client, &ids, hours, yes, &how, now, out).await;
        }
        JobAction::End => {
            job_list::end(&mut client, out).await?;
            return Ok(ExitCode::SUCCESS);
        }
        JobAction::HandsOff { switch } => {
            job_list::hands_off(&mut client, switch, out).await?;
            return Ok(ExitCode::SUCCESS);
        }
        JobAction::Messages(times) => {
            job_messages::run(&mut client, &times, json, out).await?;
            return Ok(ExitCode::SUCCESS);
        }
        JobAction::Take | JobAction::GiveBack => {
            let take = matches!(action, JobAction::Take);
            job_pause::hand_over(&mut client, take, out).await?;
            return Ok(ExitCode::SUCCESS);
        }
        JobAction::Answer { about, answer } => {
            job_pause::answer(&mut client, about, answer).await?;
            if let Asked::Job(id) = about {
                id
            } else {
                let _ = writeln!(out, "Answered.");
                return Ok(ExitCode::SUCCESS);
            }
        }
        JobAction::Check => {
            let jobs = ask(&mut client, ClientRequest::CheckJobs).await?;
            print(out, json, &jobs, || job_text::list(&jobs, false, now));
            return Ok(ExitCode::SUCCESS);
        }
        JobAction::Status { id } => {
            let jobs = ask(&mut client, ClientRequest::ListJobs).await?;
            let job = pick(jobs, id)?;
            let terminal = target.terminal(&job);
            print(out, json, &job, || {
                job_text::status(&job, terminal.as_deref(), now)
            });
            return Ok(ExitCode::SUCCESS);
        }
        JobAction::Wait { id } => {
            let job = wait(client, &target, id, place, err).await?;
            print(out, json, &job, || job_text::summary(&job, (place.now)()));
            return Ok(match job.state {
                JobState::Done => ExitCode::SUCCESS,
                _ => ExitCode::FAILURE,
            });
        }
        JobAction::Add(new) => {
            let here = match target {
                Target::Here => place.here.as_deref(),
                Target::Other { .. } => None,
            };
            let spec = job_text::spec(*new, here).map_err(JobCommandError::Usage)?;
            let request = ClientRequest::AddJob {
                spec: Box::new(spec.clone()),
            };
            // IDs only grow, so the newest with this spec is the one just added.
            let added = ask(&mut client, request)
                .await?
                .into_iter()
                .filter(|job| job.spec == spec)
                .max_by_key(|job| job.id);
            let Some(job) = added else {
                return Err(JobCommandError::Refused(
                    "the Job was added, but is not in the answer; see sentinal job ls".into(),
                ));
            };
            print(out, json, &job, || job_text::summary(&job, now));
            if !json && job.state == JobState::Queued {
                let _ = writeln!(
                    out,
                    "Start it with: {}",
                    target.command("start", Some(job.id))
                );
            }
            return Ok(ExitCode::SUCCESS);
        }
        JobAction::Remove { id } => {
            let jobs = ask(&mut client, ClientRequest::RemoveJob { job_id: JobId(id) }).await?;
            print(out, json, &jobs, || {
                format!("Job {id} is off the list. Its Session stays.\n")
            });
            return Ok(ExitCode::SUCCESS);
        }
        JobAction::Start { id }
        | JobAction::Accept { id }
        | JobAction::Cancel { id }
        | JobAction::Pause { id, .. }
        | JobAction::Resume { id }
        | JobAction::Move { id, .. } => id,
    };
    let job_id = JobId(id);
    let request = match action {
        JobAction::Start { .. } => ClientRequest::StartJob { job_id },
        JobAction::Accept { .. } => ClientRequest::AcceptJob { job_id },
        JobAction::Cancel { .. } => ClientRequest::CancelJob { job_id },
        JobAction::Resume { .. } => ClientRequest::ResumeJob { job_id },
        JobAction::Pause { now, freeze, .. } => ClientRequest::PauseJob {
            job_id,
            how: match (now, freeze) {
                (true, _) => PauseHow::Now,
                (_, true) => PauseHow::Freeze,
                _ => PauseHow::AfterCheckpoint,
            },
        },
        JobAction::Move { before, .. } => ClientRequest::MoveJob {
            job_id,
            before: before.map(JobId),
        },
        _ => ClientRequest::ListJobs,
    };
    let started = matches!(request, ClientRequest::StartJob { .. });
    let moved = matches!(request, ClientRequest::MoveJob { .. });
    let jobs = ask(&mut client, request).await?;
    if moved {
        print(out, json, &jobs, || job_text::list(&jobs, false, now));
        return Ok(ExitCode::SUCCESS);
    }
    let job = pick(jobs, id)?;
    print(out, json, &job, || job_text::summary(&job, (place.now)()));
    if let (true, false, Some(terminal)) = (started, json, target.terminal(&job)) {
        let _ = writeln!(out, "See its terminal with: {terminal}");
    }
    Ok(ExitCode::SUCCESS)
}

/// Which Machine `--machine` means; this one when it is left out.
async fn find(wanted: Option<&str>, place: &Place<'_>) -> Result<Target, JobCommandError> {
    let Some(wanted) = wanted else {
        return Ok(Target::Here);
    };
    let is = |name: &str, id: &str| name.eq_ignore_ascii_case(wanted) || id == wanted;
    let mut here_id = None;
    // This Machine may be stopped while another one is asked.
    if let Ok(mut client) = DaemonClient::connect(place.urls, place.token_file).await {
        if let Ok(DaemonMessage::Machine { machine }) =
            client.request(ClientRequest::GetMachine).await
        {
            if is(&machine.name, &machine.id.0) {
                return Ok(Target::Here);
            }
            here_id = Some(machine.id);
        }
    }
    let owner = login::load(&login::session_path(place.token_file), (place.now)())
        .ok_or(login::RemoteError::SignedOut)?;
    let machines = login::snapshot(&owner).await?.machines;
    let found: Vec<_> = machines
        .iter()
        .filter(|machine| is(&machine.display_name, &machine.machine_id.0))
        .collect();
    match found.as_slice() {
        [machine] if Some(&machine.machine_id) == here_id.as_ref() => Ok(Target::Here),
        [machine] => Ok(Target::Other {
            name: machine.display_name.clone(),
            url: login::terminal_url(&owner.control_url, &machine.machine_id.0),
            token: owner.token,
        }),
        [] => {
            let names: Vec<_> = machines.iter().map(|m| m.display_name.as_str()).collect();
            Err(JobCommandError::Usage(format!(
                "no Machine is called \"{wanted}\"; there is {}",
                names.join(", ")
            )))
        }
        several => Err(JobCommandError::Usage(format!(
            "{} Machines are called \"{wanted}\"; use the ID: {}",
            several.len(),
            several
                .iter()
                .map(|machine| machine.machine_id.0.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

impl Target {
    async fn connect(&self, place: &Place<'_>) -> Result<DaemonClient, ClientError> {
        match self {
            Target::Here => DaemonClient::connect(place.urls, place.token_file).await,
            Target::Other { url, token, .. } => DaemonClient::connect_with_token(url, token).await,
        }
    }

    /// The command that opens a Job's terminal.
    fn terminal(&self, job: &Job) -> Option<String> {
        let session = job.session_id?;
        Some(match self {
            Target::Here => format!("sentinal attach {}", session.0),
            Target::Other { name, .. } => format!(
                "sentinal watch {}",
                protocol::recipe::shell_quote(&format!("{name}:{}", session.0))
            ),
        })
    }

    fn command(&self, action: &str, id: Option<JobId>) -> String {
        let id = id.map_or(String::new(), |id| format!(" {id}"));
        match self {
            Target::Here => format!("sentinal job {action}{id}"),
            Target::Other { name, .. } => format!(
                "sentinal job {action}{id} --machine {}",
                protocol::recipe::shell_quote(name)
            ),
        }
    }
}

/// Look until the Job is over. A restart of Sentinal in between is waited out.
async fn wait(
    client: DaemonClient,
    target: &Target,
    id: u64,
    place: &Place<'_>,
    err: &mut dyn Write,
) -> Result<Job, JobCommandError> {
    let mut client = Some(client);
    let mut shown = None;
    let mut failed = 0;
    loop {
        let answer = match &mut client {
            Some(client) => ask(client, ClientRequest::ListJobs).await,
            None => Err(ClientError::Disconnected.into()),
        };
        match answer {
            Ok(jobs) => {
                failed = 0;
                let job = pick(jobs, id)?;
                // A start cut short is held for the owner; waiting on would never end.
                let held = (job.state.is_waiting() && job.started_at.is_some())
                    || (job.state == JobState::Paused && job.needs_accept);
                if job.state.is_finished() || held {
                    return Ok(job);
                }
                if shown != Some(job.state) {
                    shown = Some(job.state);
                    let hint = if job.state.is_waiting() {
                        "; it has not been started"
                    } else {
                        ""
                    };
                    let _ = writeln!(
                        err,
                        "sentinal job: Job {id} is {}{hint}",
                        job_text::word(job.state).to_lowercase()
                    );
                }
            }
            Err(JobCommandError::Client(error)) => {
                failed += 1;
                if failed == 2 {
                    let _ = writeln!(err, "sentinal job: lost Sentinal; trying again");
                }
                if failed > LOST_AFTER {
                    return Err(error.into());
                }
                client = target.connect(place).await.ok();
                if failed == 1 && client.is_some() {
                    continue;
                }
            }
            Err(other) => return Err(other),
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

pub(crate) async fn ask(
    client: &mut DaemonClient,
    request: ClientRequest,
) -> Result<Vec<Job>, JobCommandError> {
    Ok(ask_all(client, request).await?.0)
}

/// The Jobs, and what the queue does; `None` from a daemon without one.
pub(crate) async fn ask_all(
    client: &mut DaemonClient,
    request: ClientRequest,
) -> Result<(Vec<Job>, Option<JobQueue>), JobCommandError> {
    match client.request(request).await? {
        DaemonMessage::Jobs { jobs, queue } => Ok((jobs, queue)),
        DaemonMessage::Error { message, .. } if message.contains("unknown variant") => {
            Err(JobCommandError::Refused(
                "the Sentinal on that Machine is too old for Jobs; update it first".into(),
            ))
        }
        DaemonMessage::Error { message, .. } => Err(JobCommandError::Refused(message)),
        _ => Err(JobCommandError::Refused(
            "Sentinal gave an answer this version does not know".into(),
        )),
    }
}

pub(crate) fn pick(jobs: Vec<Job>, id: u64) -> Result<Job, JobCommandError> {
    jobs.into_iter()
        .find(|job| job.id.0 == id)
        .ok_or_else(|| JobCommandError::Refused(format!("there is no Job {id} on this Machine")))
}

fn print(
    out: &mut dyn Write,
    json: bool,
    value: &impl serde::Serialize,
    text: impl FnOnce() -> String,
) {
    let _ = if json {
        writeln!(out, "{}", serde_json::to_string(value).unwrap_or_default())
    } else {
        write!(out, "{}", text())
    };
}
