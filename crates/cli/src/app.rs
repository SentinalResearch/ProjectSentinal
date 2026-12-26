//! Command dispatch shared by the `sentinal` binary and its `ta` alias.

use crate::{
    args::{AutoAction, Cli, Command, ConnectionAction, IdentityAction},
    client::{terminal_size, AttachEnd, ClientError, DaemonClient},
    connect_command::{self, CodeSource},
    daemon_url::{self, DaemonUrlError},
    watch::{create_session, plan_watch, WatchContext, WatchError, WatchPlan, SESSION_ENV},
};
use protocol::{ClientRequest, DaemonMessage, SessionId, SessionOrigin};
use std::{
    io::{IsTerminal, Write},
    path::PathBuf,
    process::ExitCode,
};

/// Run one parsed command, writing results to `out` and diagnostics to `err`.
pub async fn run(cli: Cli, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode {
    match dispatch(cli, out, err).await {
        Ok(code) => code,
        Err(error) => {
            let _ = writeln!(err, "sentinal: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Why `command` may not run in a development terminal, which must not change
/// the installed Sentinal, its service, or its shell setup.
pub fn refused_when_isolated(command: &Command) -> Option<&'static str> {
    match command {
        Command::Update { .. } | Command::Release { .. } => Some("updates the installed Sentinal"),
        Command::Setup { .. } | Command::Backup { .. } => {
            Some("changes the installed Sentinal's setup")
        }
        Command::Auto { .. }
        | Command::Hook {
            action:
                crate::args::HookAction::Install { .. } | crate::args::HookAction::Uninstall { .. },
        } => Some("changes your shell setup"),
        Command::Connect { .. } | Command::Disconnect | Command::Identity { .. } => {
            Some("changes a Machine link")
        }
        Command::Restart => Some("restarts the installed sentinald"),
        _ => None,
    }
}

#[derive(Debug, thiserror::Error)]
enum AppError {
    #[error("HOME is not set; pass --token-file explicitly")]
    MissingHome,
    #[error("cannot read the current directory: {0}")]
    Cwd(std::io::Error),
    #[error(transparent)]
    DaemonUrl(#[from] DaemonUrlError),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error(transparent)]
    Update(#[from] crate::update::UpdateError),
    #[error("{0}; the command was not run outside Sentinal")]
    Watch(#[from] WatchError),
    #[error(
        "created Session {id} but could not attach: {source}; reattach with `sentinal attach {id}`"
    )]
    WatchAttach { id: u64, source: ClientError },
}

/// Before `sentinal update` restarts sentinald: say how many live terminals
/// it ends and ask. An unreachable daemon has none to end.
async fn confirm_update(
    url: Option<&str>,
    token_file: Option<PathBuf>,
    yes: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> bool {
    use crate::update_guard::{confirm, decide, live_terminals, warning, Decision};

    let Ok(token_file) = token_file.map_or_else(default_token_file, Ok) else {
        return true;
    };
    let Ok(urls) = resolve_daemon_urls(url) else {
        return true;
    };
    let Ok(mut client) = DaemonClient::connect(&urls, &token_file).await else {
        return true;
    };
    let sessions = match client.request(ClientRequest::ListSessions).await {
        Ok(DaemonMessage::Sessions { sessions }) => sessions,
        _ => return true,
    };
    let machine = match client.request(ClientRequest::GetMachine).await {
        Ok(DaemonMessage::Machine { machine }) => machine.name,
        _ => "this Machine".into(),
    };
    let inside = std::env::var_os("SENTINAL_SESSION_ID").is_some();
    let text = warning(live_terminals(&sessions), &machine, inside);
    match decide(text, yes, std::io::stdin().is_terminal()) {
        Decision::Proceed => true,
        Decision::Ask(question) => {
            let agreed = confirm(&question, &mut std::io::stdin().lock(), out);
            if !agreed {
                let _ = writeln!(err, "sentinal update: cancelled; nothing was changed");
            }
            agreed
        }
        Decision::Refuse(message) => {
            let _ = writeln!(err, "sentinal update: {message}");
            false
        }
    }
}

async fn dispatch(
    cli: Cli,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, AppError> {
    if std::env::var_os("SENTINAL_ISOLATED").is_some_and(|value| !value.is_empty()) {
        if let Some(reason) = refused_when_isolated(&cli.command) {
            let _ = writeln!(
                err,
                "sentinal: refused in a development terminal: this command {reason}"
            );
            return Ok(ExitCode::FAILURE);
        }
    }
    // Hook commands never use the WebSocket API and need no token.
    let cli = match cli.command {
        Command::AgentGuide | Command::Agents => {
            let _ = out.write_all(crate::AGENT_GUIDE.as_bytes());
            return Ok(ExitCode::SUCCESS);
        }
        Command::AgentSkill { install, file } => {
            if !install {
                let _ = out.write_all(crate::AGENT_SKILL.as_bytes());
                return Ok(ExitCode::SUCCESS);
            }
            return Ok(crate::skill_install::run(file.as_deref(), out, err));
        }
        Command::AgentState { report } => {
            return Ok(crate::agent_state_command::run(report, err).await);
        }
        Command::Think { action } => {
            return Ok(crate::think_command::run(action, out, err).await);
        }
        Command::Detach => {
            return Ok(crate::detach::detach_command(err).await);
        }
        Command::AgentChat { action } => {
            return Ok(match action {
                crate::args::AgentChatAction::Link => {
                    crate::agent_chat_command::link(&mut std::io::stdin()).await
                }
                crate::args::AgentChatAction::Setup { print } => {
                    let home = std::env::var_os("HOME")
                        .map(std::path::PathBuf::from)
                        .unwrap_or_default();
                    let settings = home.join(".claude").join("settings.json");
                    crate::agent_chat_command::setup(
                        print,
                        &settings,
                        &mut std::io::stdin().lock(),
                        out,
                    )
                }
            });
        }
        Command::Mcp {
            control,
            token_file,
            development,
        } => {
            return Ok(
                crate::mcp::run_stdio(&control, token_file.as_deref(), development, err).await,
            );
        }
        Command::Complete {
            prefix,
            cwd,
            limit,
            include_failed,
            json,
        } => {
            let request = crate::complete_command::request(prefix, cwd, limit, include_failed);
            return Ok(crate::complete_command::run(request, json, out, err));
        }
        Command::Doctor {
            report: true,
            range,
            names,
            output,
            ..
        } => {
            return Ok(crate::doctor_report::run(range, names, output, out, err));
        }
        Command::Doctor {
            prefix,
            config_dir,
            pilot,
            ..
        } => {
            return Ok(crate::doctor::run(prefix, config_dir, pilot, out));
        }
        Command::Setup {
            role,
            name,
            control_url,
            yes,
            code_stdin,
            prefix,
            config_dir,
        } => {
            return Ok(exit_code(
                setup(
                    SetupArgs {
                        role,
                        name,
                        control_url,
                        yes,
                        code_stdin,
                        prefix,
                        config_dir,
                    },
                    out,
                    err,
                )
                .await,
            ))
        }
        Command::Backup { action, config_dir } => {
            return Ok(exit_code(backup(action, config_dir, out, err)))
        }
        Command::Release { action, options } => {
            return Ok(crate::release::run(action, options, out, err));
        }
        Command::Update {
            check,
            rollback,
            prefix,
            result_file,
            yes,
        } => {
            // A dashboard update was confirmed there and records a result file.
            if !check
                && result_file.is_none()
                && !confirm_update(cli.url.as_deref(), cli.token_file, yes, out, err).await
            {
                return Ok(ExitCode::FAILURE);
            }
            let result = crate::update::run(check, rollback, prefix, out);
            if let Some(path) = result_file {
                crate::update::record_result(&path, result.as_ref().err());
            }
            return Ok(result?);
        }
        Command::Hook { action } => return Ok(crate::hook_command::run(action, out, err).await),
        Command::Auto { action } => {
            let urls = if matches!(&action, AutoAction::Enter { .. }) {
                resolve_daemon_urls(cli.url.as_deref())?
            } else {
                cli.url.into_iter().collect()
            };
            return Ok(crate::auto_command::run(action, &urls, cli.token_file, out, err).await);
        }
        Command::Connect {
            control_url,
            name,
            code_stdin,
        } => {
            return Ok(exit_code(
                connect(&control_url, name.as_deref(), code_stdin, out, err).await,
            ))
        }
        Command::Connection {
            action: ConnectionAction::Status { json },
        } => {
            let Some(socket) = connect_command::default_socket() else {
                return Err(AppError::MissingHome);
            };
            return Ok(exit_code(
                connect_command::status(&socket, json, out, err).await,
            ));
        }
        Command::Restart => {
            let home = std::env::var_os("HOME").ok_or(AppError::MissingHome)?;
            let bind = crate::doctor::check_config(
                &std::path::Path::new(&home).join(".config/terminal-agent/daemon.toml"),
            )
            .ok()
            .and_then(|bind| bind.parse().ok());
            let session = std::env::var("SENTINAL_SESSION_ID").ok();
            return Ok(exit_code(crate::restart_command::run(
                &mut crate::restart_command::UserService,
                bind,
                session.as_deref(),
                out,
                err,
            )));
        }
        Command::Disconnect => {
            let Some(socket) = connect_command::default_socket() else {
                return Err(AppError::MissingHome);
            };
            return Ok(exit_code(
                connect_command::disconnect(&socket, out, err).await,
            ));
        }
        Command::Identity {
            action: IdentityAction::Reset { yes },
        } => {
            let Some(socket) = connect_command::default_socket() else {
                return Err(AppError::MissingHome);
            };
            let mut input = std::io::stdin().lock();
            return Ok(exit_code(
                connect_command::identity_reset(&socket, yes, &mut input, out, err).await,
            ));
        }
        Command::Adopt {
            pid,
            pick,
            log,
            title,
            group,
        } => {
            let mut input = std::io::stdin().lock();
            let options = crate::adopt_command::AdoptOptions {
                pid,
                pick,
                log,
                title,
                group,
            };
            return Ok(crate::adopt_command::run(options, &mut input, out, err).await);
        }
        command => Cli { command, ..cli },
    };
    let token_file = match cli.token_file {
        Some(path) => path,
        None => default_token_file()?,
    };
    let urls = resolve_daemon_urls(cli.url.as_deref())?;
    match cli.command {
        Command::Login { control_url } => {
            let control_url = match control_url {
                Some(url) => Some(url),
                None => linked_control_url().await,
            };
            return Ok(exit_code(
                crate::login::login(
                    control_url,
                    &token_file,
                    crate::login::read_password_from_terminal,
                    out,
                    err,
                )
                .await,
            ));
        }
        Command::Logout => {
            return Ok(exit_code(crate::login::logout(&token_file, out, err).await));
        }
        Command::Job(args) => {
            let place = crate::job_command::Place {
                urls: &urls,
                token_file: &token_file,
                here: std::env::current_dir()
                    .ok()
                    .map(|dir| dir.to_string_lossy().into_owned()),
                terminal: std::io::stdin().is_terminal()
                    || std::io::stdout().is_terminal()
                    || std::io::stderr().is_terminal(),
                now: crate::hook_report::now,
            };
            return Ok(crate::job_command::run(args, &place, out, err).await);
        }
        command => {
            return run_with_daemon(
                Cli {
                    command,
                    url: cli.url,
                    token_file: None,
                },
                urls,
                token_file,
                out,
                err,
            )
            .await;
        }
    }
}

/// The control this Machine is linked to, if any.
async fn linked_control_url() -> Option<String> {
    let socket = connect_command::default_socket()?;
    match connect_command::local(
        &socket,
        protocol::LocalRequest::ConnectionStatus,
        std::time::Duration::from_secs(5),
    )
    .await
    {
        Ok(protocol::LocalResponse::Connection { connection }) => connection.control_url,
        _ => None,
    }
}

async fn run_with_daemon(
    cli: Cli,
    urls: Vec<String>,
    token_file: PathBuf,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, AppError> {
    if let Command::Watch {
        target,
        last,
        new,
        machine,
        json,
        title,
        group,
        exit,
        detach,
        sandbox,
        cwd,
        command,
    } = cli.command
    {
        let sandbox = sandbox.then(|| {
            cwd.map(|dir| {
                if dir.is_absolute() {
                    dir
                } else {
                    std::env::current_dir()
                        .map(|here| here.join(&dir))
                        .unwrap_or(dir)
                }
            })
        });
        // `--exit`: the Command replaces the shell, so the Session ends with it.
        let command = match (exit, command) {
            (true, Some(command)) => {
                Some(std::iter::once("exec".to_owned()).chain(command).collect())
            }
            (_, command) => command,
        };
        // T4: no Command and nothing that only a new Session takes is a pick-up.
        let new = new || title.is_some() || group.is_some() || sandbox.is_some();
        if command.is_none() && !new {
            let pick = crate::watch_pickup::Pick {
                target,
                last,
                machine,
                json,
            };
            if let Some(code) = crate::watch_pickup::run(pick, &urls, &token_file, out, err).await?
            {
                return Ok(code);
            }
        }
        let options = WatchOptions {
            title,
            group,
            detach,
            sandbox,
            command,
        };
        return watch(&urls, &token_file, options, out, err).await;
    }

    let mut client = DaemonClient::connect(&urls, &token_file).await?;
    match cli.command {
        Command::Group { id, path, clear: _ } => {
            if let Some(path) = path.as_deref() {
                if let Err(error) = protocol::session::validate_group(path) {
                    let _ = writeln!(err, "sentinal: {error}");
                    return Ok(ExitCode::from(2));
                }
            }
            match client
                .request(ClientRequest::SetGroup {
                    session_id: SessionId(id),
                    group: path.clone(),
                })
                .await?
            {
                DaemonMessage::SessionUpdated { .. } => {
                    let _ = match path {
                        Some(path) => writeln!(out, "Session {id} is in {path}"),
                        None => writeln!(out, "Session {id} is in no group"),
                    };
                }
                other => {
                    print_unexpected(err, other);
                    return Ok(ExitCode::FAILURE);
                }
            }
        }
        Command::List { json, all } => match client.request(ClientRequest::ListSessions).await? {
            DaemonMessage::Sessions { sessions } if json => {
                let _ = writeln!(out, "{}", crate::top::sessions_json(&sessions));
            }
            DaemonMessage::Sessions { sessions } => {
                let _ = write!(out, "{}", crate::top::render_list(&sessions, all));
            }
            message => print_unexpected(err, message),
        },
        Command::New { cwd } => {
            let request = ClientRequest::CreateSession {
                shell: None,
                cwd: cwd.map(|path| path.to_string_lossy().to_string()),
                cols: 80,
                rows: 24,
                origin: SessionOrigin::Ui,
                title: None,
                command: None,
                env: None,
                sandbox: false,
            };
            match client.request(request).await? {
                DaemonMessage::SessionUpdated { session } => {
                    let _ = writeln!(out, "{}", session.id.0);
                }
                message => print_unexpected(err, message),
            }
        }
        Command::Why { id } => {
            let session_id = id.map(SessionId);
            let request = ClientRequest::GetHistory {
                session_id,
                limit: crate::why_text::LOOK_BACK,
            };
            match client.request(request).await? {
                DaemonMessage::History { commands } => {
                    let _ = write!(out, "{}", crate::why_text::why(&commands));
                }
                message => print_unexpected(err, message),
            }
        }
        Command::Attach { id } => {
            let _ = client.attach(SessionId(id)).await?;
        }
        Command::Top { once, json } => {
            if json {
                let snapshot = crate::top::fetch(&mut client, crate::hook_report::now()).await?;
                let _ = writeln!(out, "{}", crate::top::top_json(&snapshot));
                return Ok(ExitCode::SUCCESS);
            }
            let live = !once && std::io::stdout().is_terminal();
            loop {
                let text = crate::top::render_top(
                    &crate::top::fetch(&mut client, crate::hook_report::now()).await?,
                );
                if live {
                    // Home and clear, then redraw in place.
                    let _ = write!(
                        out,
                        "\x1b[H\x1b[2J{text}\nRefreshing every 2 s · Ctrl-C to quit\n"
                    );
                } else {
                    let _ = write!(out, "{text}");
                }
                let _ = out.flush();
                if !live {
                    break;
                }
                tokio::select! {
                    _ = tokio::time::sleep(std::time::Duration::from_secs(2)) => {}
                    _ = tokio::signal::ctrl_c() => break,
                }
            }
        }
        Command::Status { id, json } => {
            let snapshot = crate::top::fetch(&mut client, crate::hook_report::now()).await?;
            let Some(session) = snapshot.sessions.iter().find(|session| session.id.0 == id) else {
                let _ = writeln!(err, "sentinal: no Session {id} on this Machine");
                return Ok(ExitCode::FAILURE);
            };
            let events = crate::top::fetch_events(&mut client, session.id).await?;
            if json {
                let _ = writeln!(
                    out,
                    "{}",
                    crate::top::status_json(&snapshot, session, &events)
                );
                return Ok(ExitCode::SUCCESS);
            }
            let _ = write!(
                out,
                "{}",
                crate::top::render_status(&snapshot, session, &events)
            );
        }
        Command::Kill { id } => {
            match client
                .request(ClientRequest::Kill {
                    session_id: SessionId(id),
                })
                .await?
            {
                DaemonMessage::SessionUpdated { session } => {
                    let _ = writeln!(out, "{}\t{:?}", session.id.0, session.state);
                }
                message => print_unexpected(err, message),
            }
        }
        Command::Watch { .. }
        | Command::Job(_)
        | Command::Complete { .. }
        | Command::Doctor { .. }
        | Command::Setup { .. }
        | Command::Backup { .. }
        | Command::Release { .. }
        | Command::Update { .. }
        | Command::Hook { .. }
        | Command::Auto { .. }
        | Command::Adopt { .. }
        | Command::Connect { .. }
        | Command::Connection { .. }
        | Command::Disconnect
        | Command::Restart
        | Command::Login { .. }
        | Command::Logout
        | Command::Mcp { .. }
        | Command::AgentGuide
        | Command::Agents
        | Command::AgentSkill { .. }
        | Command::AgentState { .. }
        | Command::AgentChat { .. }
        | Command::Detach
        | Command::Think { .. }
        | Command::Identity { .. } => {}
    }
    Ok(ExitCode::SUCCESS)
}

/// What `sentinal watch` was asked to do.
struct WatchOptions {
    title: Option<String>,
    group: Option<String>,
    detach: bool,
    /// `Some(cwd)` for `--sandbox`, with `--cwd` if one was given.
    sandbox: Option<Option<PathBuf>>,
    command: Option<Vec<String>>,
}

async fn watch(
    urls: &[String],
    token_file: &std::path::Path,
    options: WatchOptions,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, AppError> {
    let WatchOptions {
        title,
        group,
        detach,
        sandbox,
        command,
    } = options;
    let context = WatchContext {
        cwd: std::env::current_dir().map_err(AppError::Cwd)?,
        size: terminal_size(),
        shell: std::env::var("SHELL").ok(),
        existing_session: std::env::var(SESSION_ENV).ok().filter(|id| !id.is_empty()),
        interactive: std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        env: crate::session_env::terminal_env(),
    };
    let context = if detach { context.detached() } else { context };
    match plan_watch(title, command, &context)? {
        WatchPlan::AlreadyWatched {
            session,
            command_refused: false,
        } => {
            let _ = writeln!(
                err,
                "sentinal: this terminal is already watched by Session {session}; not starting a nested Session"
            );
            Ok(ExitCode::SUCCESS)
        }
        WatchPlan::AlreadyWatched {
            session,
            command_refused: true,
        } => {
            let _ = writeln!(
                err,
                "sentinal: this terminal is already watched by Session {session}; not starting a nested Session and the command was not run (run it directly here)"
            );
            Ok(ExitCode::FAILURE)
        }
        WatchPlan::Create(request) => {
            let request = match &sandbox {
                Some(cwd) => crate::watch::into_sandbox(request, cwd.as_deref())?,
                None => request,
            };
            let (mut client, session) =
                create_session(|| DaemonClient::connect(urls, token_file), request).await?;
            let id = session.id.0;
            if let Some(group) = group {
                if let Err(message) = protocol::session::validate_group(&group) {
                    let _ = writeln!(err, "sentinal: group not set: {message}");
                } else if !matches!(
                    client
                        .request(ClientRequest::SetGroup {
                            session_id: session.id,
                            group: Some(group),
                        })
                        .await,
                    Ok(DaemonMessage::SessionUpdated { .. })
                ) {
                    let _ = writeln!(
                        err,
                        "sentinal: Session {id} started, but its group was not set"
                    );
                }
            }
            if detach {
                let _ = writeln!(out, "{id}");
                return Ok(ExitCode::SUCCESS);
            }
            let end = client
                .attach(session.id)
                .await
                .map_err(|source| AppError::WatchAttach { id, source })?;
            if end == AttachEnd::Detached {
                let _ = writeln!(
                    err,
                    "sentinal: detached from Session {id}; it keeps running. Reattach with `sentinal attach {id}`"
                );
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn default_token_file() -> Result<PathBuf, AppError> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join(".config/terminal-agent/token"))
        .ok_or(AppError::MissingHome)
}

fn resolve_daemon_urls(explicit: Option<&str>) -> Result<Vec<String>, AppError> {
    if let Some(url) = explicit {
        return Ok(vec![url.to_owned()]);
    }
    let config = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join(".config/terminal-agent/daemon.toml"))
        .ok_or(AppError::MissingHome)?;
    Ok(daemon_url::candidates(None, &config)?)
}

fn print_unexpected(err: &mut dyn Write, message: DaemonMessage) {
    let _ = match message {
        DaemonMessage::Error { message, .. } => writeln!(err, "sentinal: error: {message}"),
        other => writeln!(err, "sentinal: unexpected daemon response: {other:?}"),
    };
}

fn exit_code(code: i32) -> ExitCode {
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

/// Read the code from a hidden prompt (terminal required) or `--code-stdin`.
async fn connect(
    control_url: &str,
    name: Option<&str>,
    code_stdin: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(socket) = connect_command::default_socket() else {
        let _ = writeln!(err, "sentinal: HOME is not set; set SENTINAL_SOCKET");
        return connect_command::exit::LOCAL_DAEMON;
    };
    let mut stdin = std::io::stdin().lock();
    if code_stdin {
        let mut unused = NoTerminal;
        return connect_command::connect(
            &socket,
            control_url,
            name,
            CodeSource::Stdin,
            &mut unused,
            &mut stdin,
            out,
            err,
        )
        .await;
    }
    let tty = std::io::stdin()
        .is_terminal()
        .then(connect_command::Tty::open)
        .and_then(Result::ok);
    let Some(mut tty) = tty else {
        let _ = writeln!(
            err,
            "sentinal: the pairing code needs a terminal or --code-stdin"
        );
        return connect_command::exit::USAGE;
    };
    connect_command::connect(
        &socket,
        control_url,
        name,
        CodeSource::Prompt,
        &mut tty,
        &mut stdin,
        out,
        err,
    )
    .await
}

fn backup(
    action: crate::args::BackupAction,
    config_dir: Option<PathBuf>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    use crate::backup::{create, restore, BackupPaths, UserService};
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        let _ = writeln!(err, "sentinal backup: HOME is not set");
        return 2;
    };
    let config_dir = config_dir.unwrap_or_else(|| home.join(".config/terminal-agent"));
    let data_dir = std::fs::read_to_string(config_dir.join("daemon.toml"))
        .ok()
        .and_then(|text| toml::from_str::<toml::Value>(&text).ok())
        .and_then(|value| value.get("data_dir")?.as_str().map(PathBuf::from))
        .unwrap_or_else(|| home.join(protocol::local::DEFAULT_DATA_DIR));
    let paths = BackupPaths {
        home: home.clone(),
        config_dir,
        data_dir,
    };
    let result = match action {
        crate::args::BackupAction::Create { output } => {
            let output = output.unwrap_or_else(|| {
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |elapsed| elapsed.as_secs());
                home.join(format!("sentinal-backups/sentinal-backup-{stamp}.tar.gz"))
            });
            if let Some(parent) = output.parent() {
                use std::os::unix::fs::DirBuilderExt;
                let _ = std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(parent);
            }
            create(&paths, &output, &mut UserService, out)
        }
        crate::args::BackupAction::Restore { archive } => {
            restore(&paths, &archive, &mut UserService, out)
        }
    };
    match result {
        Ok(()) => 0,
        Err(message) => {
            let _ = writeln!(err, "sentinal backup: {message}");
            1
        }
    }
}

struct SetupArgs {
    role: Option<crate::args::SetupRoleArg>,
    name: Option<String>,
    control_url: Option<String>,
    yes: bool,
    code_stdin: bool,
    prefix: Option<PathBuf>,
    config_dir: Option<PathBuf>,
}

async fn setup(args: SetupArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    use crate::setup::{self, Outcome, RealSystem, SetupOptions, SetupRole};
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        let _ = writeln!(err, "sentinal setup: HOME is not set");
        return setup::exit::CANCELLED;
    };
    let prefix = args.prefix.unwrap_or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent()?.parent().map(PathBuf::from))
            .unwrap_or_else(|| home.join(".local"))
    });
    let version = std::fs::read_to_string(prefix.join("share/sentinal/release.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| value.get("version")?.as_str().map(str::to_string))
        .unwrap_or_else(|| crate::version::VERSION.as_str().to_string());
    let options = SetupOptions {
        role: args.role.map(|role| match role {
            crate::args::SetupRoleArg::Control => SetupRole::Control,
            crate::args::SetupRoleArg::Worker => SetupRole::Worker,
        }),
        name: args.name,
        control_url: args.control_url,
        yes: args.yes,
        interactive: std::io::stdin().is_terminal(),
        config_dir: args
            .config_dir
            .unwrap_or_else(|| home.join(".config/terminal-agent")),
        home,
        user: std::env::var("USER").unwrap_or_default(),
        version,
        prefix: prefix.clone(),
    };
    let mut system = RealSystem { prefix };
    let outcome = {
        let mut stdin = std::io::stdin().lock();
        setup::run(options, &mut system, &mut stdin, out, err)
    };
    match outcome {
        Outcome::Exit(code) => code,
        Outcome::Approve {
            control_url,
            control_machine_id,
            control_name,
            name,
            moving,
        } => {
            let Some(socket) = connect_command::default_socket() else {
                let _ = writeln!(err, "sentinal: HOME is not set; set SENTINAL_SOCKET");
                return connect_command::exit::LOCAL_DAEMON;
            };
            crate::approval_command::approve(
                &socket,
                crate::approval_command::ApprovalTarget {
                    control_url: &control_url,
                    control_name: &control_name,
                    control_machine_id: &control_machine_id,
                    keep_current_link: moving,
                },
                name.as_deref(),
                std::time::Duration::from_secs(2),
                async {
                    let _ = tokio::signal::ctrl_c().await;
                },
                out,
                err,
            )
            .await
        }
        Outcome::Connect { control_url, name } => {
            connect(&control_url, name.as_deref(), args.code_stdin, out, err).await
        }
    }
}

/// `--code-stdin` never touches a terminal.
struct NoTerminal;

impl connect_command::HiddenTerminal for NoTerminal {
    fn set_echo(&mut self, _on: bool) -> std::io::Result<()> {
        Ok(())
    }

    fn read_byte(&mut self) -> std::io::Result<Option<u8>> {
        Ok(None)
    }

    fn write_text(&mut self, _text: &str) -> std::io::Result<()> {
        Ok(())
    }
}
