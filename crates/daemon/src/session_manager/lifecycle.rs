//! Session creation, continuation, and PTY task startup.

use super::viewers;
use super::{
    lock_session, tasks, validate_size, CreateSession, SessionHandle, SessionManager,
    SessionManagerError, AUTO_WRAP_ATTACH_GRACE,
};
use crate::{
    osc::{new_nonce, OscParser, NONCE_ENV},
    private_fs::{ensure_private_dir, private_file_options},
    pty::{PtySpawnRequest, SpawnedPty},
    shell::{install_hooks, launch, ShellLaunch},
    tracker::CommandTracker,
};
use protocol::{
    render_command_line, CaptureLevel, ProjectId, Session, SessionId, SessionOrigin, SessionState,
    ShellDialect,
};
use std::{
    fs::{self, File},
    io::Read,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tokio::sync::broadcast;

/// What [`SessionManager::build_handle`] needs.
pub(super) struct HandleParts {
    pub(super) id: SessionId,
    pub(super) root_pid: Option<u32>,
    pub(super) session: Session,
    pub(super) writer: Arc<Mutex<Box<dyn std::io::Write + Send>>>,
    pub(super) resize: Arc<dyn Fn(u16, u16) -> Result<(), crate::pty::PtyError> + Send + Sync>,
    pub(super) kill: Arc<dyn Fn() -> Result<(), crate::pty::PtyError> + Send + Sync>,
    pub(super) try_wait: Arc<dyn Fn() -> Result<Option<i32>, crate::pty::PtyError> + Send + Sync>,
    pub(super) size: (u16, u16),
    pub(super) tracker: CommandTracker,
    pub(super) initial_command: Option<Vec<u8>>,
}

pub(super) struct PreparedSession {
    pub(super) session: Session,
    pub(super) handle: Arc<SessionHandle>,
    reader: Box<dyn Read + Send>,
    pub(super) log_path: PathBuf,
    pub(super) log_file: File,
    /// The log's length before this shell; `None` when this shell began it.
    log_before: Option<u64>,
    osc_nonce: String,
    /// The keeper holding the terminal, if one does (T5).
    keeper: Option<crate::pty::KeptPty>,
}

#[derive(Clone, Copy)]
pub(super) enum Persistence {
    Ordinary,
    Continuation(SessionId),
    /// A new shell in a Session that is already stored.
    Resume,
}

impl SessionManager {
    /// Spawn a shell and return its session in the idle state.
    pub async fn create(&self, request: CreateSession) -> Result<Session, SessionManagerError> {
        let prepared = self.prepare(request, None, None, None, None)?;
        self.publish(prepared, Persistence::Ordinary)
    }

    /// Spawn a Watch Session and type one already safely rendered Recipe command.
    pub async fn create_recipe(
        &self,
        rendered: String,
        cwd: Option<PathBuf>,
        title: String,
    ) -> Result<Session, SessionManagerError> {
        let mut command = rendered.into_bytes();
        command.push(b'\r');
        let prepared = self.prepare(
            CreateSession {
                shell: None,
                cwd,
                cols: 120,
                rows: 40,
                origin: SessionOrigin::Watch,
                title: Some(title),
                command: None,
                env: None,
                sandbox: false,
            },
            None,
            None,
            Some(command),
            None,
        )?;
        self.publish(prepared, Persistence::Ordinary)
    }

    pub(super) fn spawn_continuation(
        &self,
        source: Session,
        title: Option<String>,
    ) -> Result<Session, SessionManagerError> {
        let source_id = source.id;
        let prepared = self.prepare(
            CreateSession {
                shell: Some(source.shell),
                cwd: Some(PathBuf::from(source.cwd)),
                cols: 80,
                rows: 24,
                origin: SessionOrigin::Ui,
                title,
                command: None,
                env: None,
                sandbox: false,
            },
            source.project_id,
            Some(source_id),
            None,
            None,
        )?;
        self.publish(prepared, Persistence::Continuation(source_id))
    }

    /// Start a shell for a new Session, or a new one in the finished Session
    /// `resumed`, whose number and log it goes on with.
    pub(super) fn prepare(
        &self,
        request: CreateSession,
        project_id: Option<ProjectId>,
        continued_from: Option<SessionId>,
        rendered_command: Option<Vec<u8>>,
        resumed: Option<Session>,
    ) -> Result<PreparedSession, SessionManagerError> {
        validate_size(request.cols, request.rows)?;
        if !matches!(
            request.origin,
            SessionOrigin::Ui | SessionOrigin::Watch | SessionOrigin::AutoWrap
        ) {
            return Err(SessionManagerError::OriginUnavailable {
                origin: request.origin,
            });
        }
        let shell = request
            .shell
            .or_else(|| std::env::var("SHELL").ok())
            .unwrap_or_else(|| "/bin/sh".into());
        let initial_command = match rendered_command {
            Some(command) => Some(command),
            None => initial_command(request.origin, &shell, request.command.as_deref())?,
        };
        // 6.4: a sandbox without an explicit cwd gets its own folder once its ID is known.
        let sandbox = request.sandbox;
        let sandbox_folder = sandbox && request.cwd.is_none();
        let mut cwd = request
            .cwd
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("/"));
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| cwd.clone());
        // A terminal-started shell starts from that terminal's environment
        // (its PATH, virtualenv, …); any other from the user's login
        // environment. The service's minimal one is only the fallback.
        let base_env: Option<Vec<(String, String)>> = request
            .env
            .or_else(|| self.inner.backend.login_env(&shell))
            .map(|env| {
                env.into_iter()
                    .filter(|(name, _)| !protocol::session_env::daemon_owned(name))
                    .collect()
            });
        let user_zdotdir = match &base_env {
            Some(env) => env
                .iter()
                .find(|(name, _)| name == "ZDOTDIR")
                .map(|(_, value)| value.clone()),
            None => std::env::var("ZDOTDIR").ok(),
        };
        let mut shell_launch = match install_hooks(&self.inner.config.data_dir, &home) {
            Ok(hook_dir) => launch(
                PathBuf::from(&shell).as_path(),
                &hook_dir,
                user_zdotdir.as_deref(),
            ),
            Err(error) if initial_command.is_some() => {
                return Err(SessionManagerError::InitialCommandHooks(error.to_string()));
            }
            Err(error) => {
                tracing::warn!(%error, "shell hooks unavailable; starting Session without command tracking");
                ShellLaunch::default()
            }
        };
        let id = match &resumed {
            Some(session) => session.id,
            None => SessionId(self.inner.next_id.fetch_add(1, Ordering::Relaxed)),
        };
        if sandbox_folder {
            let folder = sandbox_dir(&self.inner.config.data_dir, id);
            ensure_private_dir(&folder).map_err(|source| SessionManagerError::File {
                operation: "create sandbox folder",
                path: folder.clone(),
                source,
            })?;
            cwd = folder;
        }
        shell_launch
            .env
            .push(("TERM".into(), "xterm-256color".into()));
        shell_launch
            .env
            .push(("COLORTERM".into(), "truecolor".into()));
        let lang = crate::locale::session_lang(|name| match &base_env {
            Some(env) => env
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone()),
            None => std::env::var(name).ok(),
        });
        if let Some(lang) = lang {
            shell_launch.env.push(("LANG".into(), lang));
        }
        shell_launch
            .env
            .extend(self.inner.session_env.iter().cloned());
        if let Some(first) = &self.inner.session_path_first {
            let inherited = match &base_env {
                Some(env) => env
                    .iter()
                    .find(|(name, _)| name == "PATH")
                    .map(|(_, value)| value.clone()),
                None => std::env::var("PATH").ok(),
            };
            let path = match inherited {
                Some(rest) if !rest.is_empty() => format!("{}:{rest}", first.display()),
                _ => first.display().to_string(),
            };
            shell_launch.env.push(("PATH".into(), path));
        }
        shell_launch
            .env
            .push(("SENTINAL_SESSION_ID".into(), id.0.to_string()));
        // 6.4: an agent can tell it may report with `sentinal agent-state`.
        shell_launch
            .env
            .push(("SENTINAL_AGENT_API".into(), "1".into()));
        // Only the hook learns this secret, so output cannot forge shell signals.
        let osc_nonce = new_nonce().map_err(SessionManagerError::OscNonce)?;
        shell_launch.env.push((NONCE_ENV.into(), osc_nonce.clone()));
        if request.origin == SessionOrigin::AutoWrap {
            shell_launch
                .env
                .push(("SENTINAL_AUTO_GUARD".into(), "1".into()));
        }

        let log_dir = self.inner.config.data_dir.join("sessions");
        ensure_private_dir(&log_dir).map_err(|source| SessionManagerError::File {
            operation: "create private directory for",
            path: log_dir.clone(),
            source,
        })?;
        let log_path = log_dir.join(format!("{}.log.zst", id.0));
        let log_file = private_file_options()
            .create_new(resumed.is_none())
            .create(true)
            .append(true)
            .open(&log_path)
            .map_err(|source| SessionManagerError::File {
                operation: "open log",
                path: log_path.clone(),
                source,
            })?;

        let log_before = match &resumed {
            Some(_) => Some(super::saved_output::length(&log_file, &log_path)?),
            None => None,
        };

        let spawned = match self.inner.backend.spawn(&PtySpawnRequest {
            session_id: id,
            shell: shell.clone(),
            args: shell_launch.args,
            base_env,
            env: shell_launch.env,
            cwd: cwd.clone(),
            cols: request.cols,
            rows: request.rows,
        }) {
            Ok(spawned) => spawned,
            Err(error) => {
                crate::self_health::COUNTERS.error(protocol::observability::HealthLabel::ErrorPty);
                undo_log(log_file, &log_path, log_before);
                return Err(error.into());
            }
        };
        let now = (self.inner.config.clock)();
        let kept = spawned.keeper.is_some();
        let started = match resumed {
            Some(mut session) => session
                .resume(spawned.root_pid, kept, now)
                .and_then(|()| session.validate())
                .map(|()| session),
            None => {
                let mut session = Session::new(
                    id,
                    self.inner.config.machine_id.clone(),
                    shell,
                    cwd.to_string_lossy(),
                    now,
                );
                session.project_id = project_id.or_else(|| self.project_for(&session.cwd));
                session.origin = request.origin;
                session.capture = CaptureLevel::Full;
                session.title = request.title;
                session.sandbox = sandbox;
                session.kept = kept;
                session.pid = spawned.root_pid;
                session.continued_from = continued_from;
                session
                    .validate()
                    .and_then(|()| session.transition(SessionState::Idle, now))
                    .map(|()| session)
            }
        };
        let session = match started {
            Ok(session) => session,
            Err(error) => {
                abort_spawn(&spawned, log_file, &log_path, log_before);
                return Err(error.into());
            }
        };

        let SpawnedPty {
            root_pid,
            reader,
            writer,
            resize,
            kill,
            try_wait,
            keeper,
        } = spawned;
        let handle = self.build_handle(HandleParts {
            id,
            root_pid,
            session: session.clone(),
            writer,
            resize,
            kill,
            try_wait,
            size: (request.cols, request.rows),
            tracker: CommandTracker::new(
                self.inner.config.machine_id.clone(),
                cwd.to_string_lossy(),
                self.inner.tracker_ids.clone(),
            ),
            initial_command,
        });
        Ok(PreparedSession {
            session,
            handle,
            reader,
            log_path,
            log_file,
            log_before,
            osc_nonce,
            keeper,
        })
    }

    /// The in-memory side of a Session: its screen, viewers, size, tracker
    /// and watcher (shared by new and reclaimed Sessions, T5).
    pub(super) fn build_handle(&self, parts: HandleParts) -> Arc<SessionHandle> {
        let HandleParts {
            id,
            root_pid,
            session,
            writer,
            resize,
            kill,
            try_wait,
            size: (cols, rows),
            tracker,
            initial_command,
        } = parts;
        let (output, _) = broadcast::channel(256);
        let (structured, _) = broadcast::channel(256);
        let (size, _) = tokio::sync::watch::channel(viewers::SizeChange {
            cols,
            rows,
            owner: None,
        });
        let screen = crate::screen::Screen::spawn(
            &id.0.to_string(),
            crate::screen::ScreenSize {
                cols,
                rows,
                history_lines: self.inner.config.scrollback_lines,
                attach_history_lines: self.inner.attach_history_lines,
            },
            output,
        );
        Arc::new(SessionHandle {
            id,
            root_pid,
            session: Mutex::new(session),
            writer,
            resize,
            kill,
            try_wait,
            pty_closed: AtomicBool::new(false),
            recording: super::recording::RecordingSlot::default(),
            settled: AtomicBool::new(false),
            screen,
            asked: Mutex::new(None),
            viewers: Mutex::new(viewers::Viewers::new(cols, rows)),
            size,
            structured,
            observations: self.inner.observations.clone(),
            events: self.inner.events.clone(),
            tracker: Mutex::new(tracker),
            watcher: Mutex::new(
                watcher::EventEngine::new(None, self.inner.watcher_adapters.clone())
                    .with_command_activity_required(),
            ),
            line_framer: Mutex::new(watcher::LineFramer::default()),
            failures: Mutex::default(),
            thinking: self.inner.thinking.clone(),
            screen_sampled_at: std::sync::atomic::AtomicI64::new(0),
            watcher_ids: self.inner.tracker_ids.clone(),
            initial_command: Mutex::new(initial_command),
            shell_reports: Mutex::default(),
            agent: Mutex::default(),
            chat: Arc::default(),
            attached: Arc::new(AtomicBool::new(false)),
            log_tail: Mutex::new(None),
            adopted_tree: Mutex::default(),
        })
    }

    pub(super) fn publish(
        &self,
        prepared: PreparedSession,
        persistence: Persistence,
    ) -> Result<Session, SessionManagerError> {
        let id = prepared.session.id;
        let mut sessions = match self.inner.sessions.write() {
            Ok(sessions) => sessions,
            Err(_) => {
                rollback_prepared(prepared);
                return Err(SessionManagerError::Lock {
                    resource: "session map",
                    session_id: id,
                });
            }
        };
        if let Some(store) = &self.inner.store {
            let result = match persistence {
                Persistence::Ordinary => store.insert_session(&prepared.session),
                Persistence::Continuation(source_id) => {
                    store.insert_continuation(source_id, &prepared.session)
                }
                Persistence::Resume => store.update_session(&prepared.session),
            };
            if let Err(error) = result {
                drop(sessions);
                rollback_prepared(prepared);
                if let (
                    Persistence::Continuation(source_id),
                    store::StoreError::SuccessorExists { .. },
                ) = (persistence, &error)
                {
                    return store
                        .direct_successor(source_id)?
                        .ok_or(SessionManagerError::Store(error));
                }
                return Err(error.into());
            }
        }
        sessions.insert(id, prepared.handle.clone());
        drop(sessions);

        // T5: what a restarted daemon needs to reclaim the keeper.
        let kept = prepared.keeper.map(|keeper| {
            if let Some(store) = &self.inner.store {
                if let Err(error) = store.put_keeper(&crate::keeper::to_stored(&keeper.record)) {
                    tracing::warn!(session = id.0, %error, "could not record the keeper; this terminal ends if Sentinal restarts");
                }
            }
            super::kept::Kept::new(
                keeper.checkpoint,
                super::kept::offset_path(&prepared.log_path),
                0,
            )
        });
        let try_wait = prepared.handle.try_wait.clone();
        tasks::spawn_reader(
            id,
            prepared.reader,
            prepared.handle.clone(),
            tasks::OutputLog {
                path: prepared.log_path,
                file: prepared.log_file,
                kept,
            },
            OscParser::new(prepared.osc_nonce),
            self.inner.store.clone(),
            self.inner.config.clock.clone(),
        );
        tasks::spawn_exit_monitor(
            id,
            prepared.handle,
            try_wait,
            self.inner.config.clock.clone(),
            self.inner.store.clone(),
        );
        // A resumed one was asked for by a person, not by a terminal opening.
        if prepared.session.origin == SessionOrigin::AutoWrap
            && !matches!(persistence, Persistence::Resume)
        {
            self.spawn_auto_wrap_watchdog(id);
        }
        Ok(prepared.session)
    }

    fn spawn_auto_wrap_watchdog(&self, id: SessionId) {
        let manager = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(AUTO_WRAP_ATTACH_GRACE).await;
            if let Err(error) = manager.reap_unattached_auto_wrap(id) {
                tracing::warn!(session = id.0, %error, "failed to reap unattached AUTO_WRAP Session");
            }
        });
    }

    /// Kill an AUTO_WRAP Session that no terminal ever attached to.
    pub fn reap_unattached_auto_wrap(&self, id: SessionId) -> Result<bool, SessionManagerError> {
        let handle = self.handle(id)?;
        let session = lock_session(&handle)?.clone();
        if session.origin != SessionOrigin::AutoWrap
            || session.state.is_finished()
            || handle.attached.load(Ordering::SeqCst)
        {
            return Ok(false);
        }
        tracing::info!(session = id.0, "killing unattached AUTO_WRAP Session");
        self.kill(id)?;
        Ok(true)
    }
}

fn abort_spawn(spawned: &SpawnedPty, log_file: File, log_path: &PathBuf, log_before: Option<u64>) {
    if let Err(error) = (spawned.kill)() {
        tracing::warn!(%error, "failed to kill rejected staged PTY");
    }
    undo_log(log_file, log_path, log_before);
}

/// Take back what a shell that never became a Session did to its log: cut a
/// resumed Session's log to its earlier length, remove a new one.
fn undo_log(log_file: File, log_path: &PathBuf, log_before: Option<u64>) {
    match log_before {
        Some(length) => {
            if let Err(error) = log_file.set_len(length) {
                tracing::warn!(path = %log_path.display(), %error, "failed to restore a Session log");
            }
        }
        None => {
            drop(log_file);
            remove_staged_log(log_path);
        }
    }
}

pub(super) fn rollback_prepared(prepared: PreparedSession) {
    if let Err(error) = (prepared.handle.kill)() {
        tracing::warn!(session = prepared.session.id.0, %error, "failed to kill rolled-back PTY");
    }
    undo_log(prepared.log_file, &prepared.log_path, prepared.log_before);
}

fn remove_staged_log(path: &PathBuf) {
    if let Err(error) = fs::remove_file(path) {
        if error.kind() != std::io::ErrorKind::NotFound {
            tracing::warn!(path = %path.display(), %error, "failed to remove staged Session log");
        }
    }
}

/// Render a Watch initial Command, or reject it before anything is spawned.
fn initial_command(
    origin: SessionOrigin,
    shell: &str,
    argv: Option<&[String]>,
) -> Result<Option<Vec<u8>>, SessionManagerError> {
    let Some(argv) = argv else {
        return Ok(None);
    };
    if origin != SessionOrigin::Watch {
        return Err(SessionManagerError::InitialCommandRequiresWatch { origin });
    }
    let dialect = ShellDialect::from_shell_path(shell).ok_or_else(|| {
        SessionManagerError::InitialCommandShell {
            shell: shell.to_string(),
        }
    })?;
    let mut line = render_command_line(argv, dialect)?.into_bytes();
    line.push(b'\r');
    Ok(Some(line))
}

/// A sandbox Session's own working folder; kept after it ends for the owner to review.
pub(crate) fn sandbox_dir(data_dir: &std::path::Path, id: SessionId) -> PathBuf {
    data_dir.join("sandbox").join(id.0.to_string())
}
