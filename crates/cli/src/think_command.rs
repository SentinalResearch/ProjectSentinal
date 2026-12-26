//! `sentinal think`: turn the local model for unexplained failures on or off
//! (6.6 step 2), and the program that asks it, which the daemon starts.

use crate::{
    connect_command::{default_socket, failure, local, report_local_error},
    think_download,
    think_engine::{Engine, PROGRAM},
    think_model::{ModelError, Server},
};
use protocol::{LocalRequest, LocalResponse, ThinkSettings, ThinkStatus, UnexplainedFailure};
use std::{
    io::{IsTerminal, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

const DEADLINE: Duration = Duration::from_secs(5);
/// The daemon reads the whole model file before it answers.
const ON_DEADLINE: Duration = Duration::from_secs(120);
/// How often the program looks for a failure.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// The model leaves memory after this long without a failure.
pub const QUIET: Duration = Duration::from_secs(5 * 60);

/// `sentinal think …`.
#[derive(Debug, Clone, PartialEq, Eq, clap::Subcommand)]
pub enum ThinkAction {
    /// Turn it on for this Machine. Output never leaves it.
    On {
        /// The model file (.gguf); left out, Sentinal's own is downloaded once.
        #[arg(long, value_name = "FILE")]
        model: Option<PathBuf>,
        /// The program that runs it: Sentinal's own engine when left out, or
        /// llama.cpp's server from PATH where that is not installed.
        #[arg(long, value_name = "FILE")]
        server: Option<PathBuf>,
        /// Download without asking.
        #[arg(long, conflicts_with = "model")]
        yes: bool,
    },
    /// Turn it off.
    Off,
    /// Whether it is on.
    Status,
    /// Ask the model about waiting failures; sentinald starts this.
    #[command(hide = true)]
    Run,
}

/// Run one `sentinal think` command.
pub async fn run(action: ThinkAction, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode {
    let Some(socket) = default_socket() else {
        let _ = writeln!(err, "sentinal think: HOME is not set");
        return ExitCode::FAILURE;
    };
    let (request, deadline) = match action {
        ThinkAction::Run => {
            return match answer_failures(&socket, QUIET).await {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    let _ = writeln!(err, "sentinal think: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        ThinkAction::On { model, server, yes } => match program(server)
            .and_then(|server| Ok((server, model.map_or_else(|| own_model(yes, out), Ok)?)))
            .and_then(|(server, model)| settings(&model, &server))
        {
            Ok(settings) => {
                let _ = writeln!(out, "Checking the model file…");
                let settings = Some(settings);
                (LocalRequest::SetThink { settings }, ON_DEADLINE)
            }
            Err(reason) => {
                let _ = writeln!(err, "sentinal think: {reason}");
                return ExitCode::from(2);
            }
        },
        ThinkAction::Off => (LocalRequest::SetThink { settings: None }, DEADLINE),
        ThinkAction::Status => (LocalRequest::GetThink, DEADLINE),
    };
    let code = match local(&socket, request, deadline).await {
        Ok(LocalResponse::Think { status }) => {
            let _ = write!(out, "{}", status_text(&status));
            0
        }
        Ok(other) => failure(other, err),
        Err(error) => report_local_error(error, err),
    };
    u8::try_from(code).map_or(ExitCode::FAILURE, ExitCode::from)
}

/// Sentinal's own model file, downloaded when it is not here yet.
fn own_model(yes: bool, out: &mut dyn Write) -> Result<PathBuf, String> {
    let dir = think_download::folder().ok_or("HOME is not set")?;
    think_download::PublicModel::current()
        .get(
            &dir,
            yes,
            std::io::stdin().is_terminal(),
            &mut std::io::stdin().lock(),
            out,
        )
        .map_err(|error| error.to_string())
}

/// The program that runs the model; checked before anything is downloaded.
fn program(named: Option<PathBuf>) -> Result<PathBuf, String> {
    named
        .or_else(own_engine)
        .or_else(|| {
            std::env::split_paths(&std::env::var_os("PATH")?)
                .map(|dir| dir.join("llama-server"))
                .find(|file| file.is_file())
        })
        .ok_or_else(|| "llama-server is not installed. Get llama.cpp (on a Mac: brew install llama.cpp), or name it with --server".into())
}

fn settings(model: &Path, server: &Path) -> Result<ThinkSettings, String> {
    let absolute = |path: &Path| {
        std::path::absolute(path)
            .map(|path| path.to_string_lossy().into_owned())
            .map_err(|error| error.to_string())
    };
    Ok(ThinkSettings {
        model: absolute(model)?,
        server: absolute(server)?,
    })
}

/// The engine installed next to this program.
fn own_engine() -> Option<PathBuf> {
    let engine = std::env::current_exe().ok()?.with_file_name(PROGRAM);
    engine.is_file().then_some(engine)
}

/// What `on`, `off` and `status` print.
pub fn status_text(status: &ThinkStatus) -> String {
    let Some(settings) = &status.settings else {
        return "The local model is off. Fixed rules still explain failures.\n".into();
    };
    let now = if status.running {
        "loaded, or loading"
    } else {
        "not loaded; it loads when no rule explains a failure"
    };
    let mut text = format!(
        "The local model is on.\n  Model    {}\n  Program  {}\n  Now      {now}\n  Waiting  {}\n",
        settings.model, settings.server, status.waiting
    );
    if let Some(problem) = &status.problem {
        text.push_str(&format!("  Problem  {problem}\n"));
    }
    text
}

/// Why the program stopped.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    /// The daemon did not answer, or not as expected.
    #[error("sentinald: {0}")]
    Daemon(String),
    /// The model could not be used.
    #[error(transparent)]
    Model(#[from] ModelError),
}

/// The program that has the model loaded.
enum Running {
    Own(Engine),
    Server(Server),
}

impl Running {
    async fn start(settings: &ThinkSettings) -> Result<Self, ModelError> {
        let file = Path::new(&settings.model);
        if Engine::is(&settings.server) {
            return Ok(Self::Own(Engine::start(&settings.server, file).await?));
        }
        Ok(Self::Server(Server::start(&settings.server, file).await?))
    }

    async fn ask(&mut self, failure: &UnexplainedFailure) -> Result<Option<u32>, ModelError> {
        match self {
            Self::Own(engine) => engine.ask(failure).await,
            Self::Server(server) => server.model.ask(failure).await,
        }
    }
}

/// Answer failures until none came for `quiet`. The model loads for the first.
pub async fn answer_failures(socket: &Path, quiet: Duration) -> Result<(), RunError> {
    let settings = match call(socket, LocalRequest::GetThink).await? {
        LocalResponse::Think { status } => status.settings,
        other => return Err(unexpected(&other)),
    };
    let Some(settings) = settings else {
        return Ok(());
    };
    let mut loaded: Option<Running> = None;
    let mut load_ms = None;
    let mut last = tokio::time::Instant::now();
    while last.elapsed() < quiet {
        let Some(failure) = next(socket).await? else {
            tokio::time::sleep(LOOK_EVERY).await;
            continue;
        };
        let mut running = match loaded.take() {
            Some(running) => running,
            None => {
                let started = std::time::Instant::now();
                let running = Running::start(&settings).await?;
                load_ms = u64::try_from(started.elapsed().as_millis()).ok();
                running
            }
        };
        // One that takes too long is left without an answer.
        let asked = std::time::Instant::now();
        let answer = running.ask(&failure).await;
        let took_ms = u64::try_from(asked.elapsed().as_millis()).ok();
        let failed = answer.is_err();
        // A program that broke is started again for the next failure.
        if !matches!(answer, Err(ModelError::Server(_))) {
            loaded = Some(running);
        }
        let line = answer.unwrap_or_else(|error| {
            // Not the failure's text: this goes to a log file.
            eprintln!("Command {}: {error}", failure.command_id);
            None
        });
        let command_id = failure.command_id;
        // A refused answer is not an error: the failure was explained or removed.
        let answer = LocalRequest::AnswerFailure {
            command_id,
            line,
            failed,
            took_ms: took_ms.filter(|_| !failed),
            load_ms,
            caller_pid: None,
        };
        call(socket, answer).await?;
        last = tokio::time::Instant::now();
    }
    Ok(())
}

async fn next(socket: &Path) -> Result<Option<UnexplainedFailure>, RunError> {
    match call(socket, LocalRequest::NextFailure { caller_pid: None }).await? {
        LocalResponse::UnexplainedFailure { failure } => Ok(failure),
        other => Err(unexpected(&other)),
    }
}

async fn call(socket: &Path, request: LocalRequest) -> Result<LocalResponse, RunError> {
    match tokio::time::timeout(DEADLINE, crate::hook_report::exchange(socket, request)).await {
        Ok(Ok(reply)) => Ok(reply),
        Ok(Err(error)) => Err(RunError::Daemon(error.to_string())),
        Err(_) => Err(RunError::Daemon("did not answer in time".into())),
    }
}

fn unexpected(reply: &LocalResponse) -> RunError {
    RunError::Daemon(match reply {
        LocalResponse::Error { message, .. } => message.clone(),
        _ => "unexpected reply".into(),
    })
}
