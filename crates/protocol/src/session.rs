//! A session: one persistent terminal (PTY + shell) that survives UI disconnects.
//!
//! # State machine
//!
//! ```text
//!   CREATED ──► IDLE ◄──────► RUNNING ◄──► WAITING
//!      │         │  ▲            │  ▲         │
//!      │         │  └────────────┼──┼─────────┘   (command ends → IDLE)
//!      │         │               ▼  │
//!      │         │            STALLED
//!      ▼         ▼
//!   FAILED   COMPLETED / FAILED / INTERRUPTED     (end states: the shell is gone)
//!
//!   DISCONNECTED: the viewer lost contact with the daemon. Any live state can
//!   become DISCONNECTED, and DISCONNECTED can return to any state except CREATED.
//! ```
//!
//! What each state means:
//! - `CREATED`      — registered, shell not started yet
//! - `IDLE`         — shell is at a prompt
//! - `RUNNING`      — a command is executing
//! - `WAITING`      — the running command seems to be waiting for input
//! - `STALLED`      — the running command shows no output and no resource activity
//! - `COMPLETED`    — the shell exited with code 0
//! - `FAILED`       — the shell exited non-zero or could not start
//! - `INTERRUPTED`  — the session was killed (by the user or a signal)
//! - `DISCONNECTED` — state unknown because the daemon is unreachable

use crate::{
    CommandId, Health, MachineId, ProjectId, ProtocolError, SessionId, SessionLog, Timestamp,
};
use serde::{Deserialize, Serialize};

/// How a Session entered Sentinal.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionOrigin {
    /// Created through the ordinary UI/API flow.
    #[default]
    Ui,
    /// Created explicitly by `sentinal watch`.
    Watch,
    /// Registered by an ordinary shell integration.
    ShellHook,
    /// Created by the opt-in interactive-shell wrapper.
    AutoWrap,
    /// Existing OS process registered read-only.
    Adopted,
}

impl std::fmt::Display for SessionOrigin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            SessionOrigin::Ui => "UI",
            SessionOrigin::Watch => "WATCH",
            SessionOrigin::ShellHook => "SHELL_HOOK",
            SessionOrigin::AutoWrap => "AUTO_WRAP",
            SessionOrigin::Adopted => "ADOPTED",
        })
    }
}

/// How much structured and byte-stream state Sentinal can observe for a Session.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CaptureLevel {
    /// Daemon-owned PTY with output, input, Commands, and Metrics.
    #[default]
    Full,
    /// Structured Command boundaries and Metrics without terminal bytes.
    Commands,
    /// Read-only process log plus Metrics.
    ProcessLog,
    /// Process tree and Metrics only.
    Process,
}

impl std::fmt::Display for CaptureLevel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            CaptureLevel::Full => "FULL",
            CaptureLevel::Commands => "COMMANDS",
            CaptureLevel::ProcessLog => "PROCESS_LOG",
            CaptureLevel::Process => "PROCESS",
        })
    }
}

/// Operations and observations permitted by one capture level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureCapabilities {
    /// A client may attach to the terminal screen.
    pub can_attach: bool,
    /// A client may send terminal bytes.
    pub can_send_input: bool,
    /// A client may resize the daemon-owned PTY.
    pub can_resize: bool,
    /// A client may kill the daemon-owned PTY.
    pub can_kill_daemon_pty: bool,
    /// Structured Commands are observable.
    pub exposes_commands: bool,
    /// PTY output is observable.
    pub exposes_terminal_output: bool,
    /// A configured read-only log is observable.
    pub exposes_log_output: bool,
    /// Process resource Metrics are observable.
    pub exposes_metrics: bool,
}

impl CaptureLevel {
    /// Derive every interface capability from capture alone.
    pub const fn capabilities(self) -> CaptureCapabilities {
        match self {
            CaptureLevel::Full => CaptureCapabilities {
                can_attach: true,
                can_send_input: true,
                can_resize: true,
                can_kill_daemon_pty: true,
                exposes_commands: true,
                exposes_terminal_output: true,
                exposes_log_output: false,
                exposes_metrics: true,
            },
            CaptureLevel::Commands => CaptureCapabilities {
                can_attach: false,
                can_send_input: false,
                can_resize: false,
                can_kill_daemon_pty: false,
                exposes_commands: true,
                exposes_terminal_output: false,
                exposes_log_output: false,
                exposes_metrics: true,
            },
            CaptureLevel::ProcessLog => CaptureCapabilities {
                can_attach: false,
                can_send_input: false,
                can_resize: false,
                can_kill_daemon_pty: false,
                exposes_commands: false,
                exposes_terminal_output: false,
                exposes_log_output: true,
                exposes_metrics: true,
            },
            CaptureLevel::Process => CaptureCapabilities {
                can_attach: false,
                can_send_input: false,
                can_resize: false,
                can_kill_daemon_pty: false,
                exposes_commands: false,
                exposes_terminal_output: false,
                exposes_log_output: false,
                exposes_metrics: true,
            },
        }
    }
}

/// Lifecycle state of a session. See the module docs for the diagram.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionState {
    /// Registered, shell not started yet.
    Created,
    /// Shell is at a prompt.
    Idle,
    /// A command is executing.
    Running,
    /// The running command seems to be waiting for input.
    Waiting,
    /// The running command shows no output and no resource activity.
    Stalled,
    /// The shell exited with code 0.
    Completed,
    /// The shell exited non-zero or could not start.
    Failed,
    /// The session was killed.
    Interrupted,
    /// State unknown: the daemon is unreachable.
    Disconnected,
}

impl SessionState {
    /// Every state, in declaration order. Handy for exhaustive tests.
    pub const ALL: [SessionState; 9] = [
        SessionState::Created,
        SessionState::Idle,
        SessionState::Running,
        SessionState::Waiting,
        SessionState::Stalled,
        SessionState::Completed,
        SessionState::Failed,
        SessionState::Interrupted,
        SessionState::Disconnected,
    ];

    /// True for end states: the shell is gone and nothing can change any more.
    pub fn is_finished(self) -> bool {
        matches!(
            self,
            SessionState::Completed | SessionState::Failed | SessionState::Interrupted
        )
    }

    /// True while a command is in progress (running, waiting or stalled).
    pub fn is_busy(self) -> bool {
        matches!(
            self,
            SessionState::Running | SessionState::Waiting | SessionState::Stalled
        )
    }

    /// Whether a session may move from `self` to `to`.
    ///
    /// Moving to the same state is not a transition and returns `false`.
    pub fn can_transition_to(self, to: SessionState) -> bool {
        use SessionState::*;
        if self == to || self.is_finished() || to == Created {
            return false;
        }
        match self {
            Created => matches!(to, Idle | Failed | Interrupted | Disconnected),
            Idle => matches!(
                to,
                Running | Completed | Failed | Interrupted | Disconnected
            ),
            Running | Waiting | Stalled => to != Created, // any live or end state
            Disconnected => true,                         // reconnect reveals the real state
            Completed | Failed | Interrupted => false,
        }
    }
}

/// A persistent terminal on one machine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Session {
    /// ID, unique on this machine.
    pub id: SessionId,
    /// Machine the session runs on.
    pub machine_id: MachineId,
    /// Project this session belongs to, if any.
    pub project_id: Option<ProjectId>,
    /// Optional user-given name, e.g. `"Qwen Training"`.
    pub title: Option<String>,
    /// Shell program, e.g. `"/bin/zsh"`.
    pub shell: String,
    /// Current working directory, as last reported by the shell.
    pub cwd: String,
    /// Current lifecycle state.
    pub state: SessionState,
    /// The command running right now, if any.
    pub current_command: Option<CommandId>,
    /// A short name for that command, such as `python3 serve.py`, made by
    /// [`command_label`]; it names an untitled Session while it runs (Q12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_command_label: Option<String>,
    /// How this Session entered Sentinal.
    #[serde(default)]
    pub origin: SessionOrigin,
    /// Observation and control capability for this Session.
    #[serde(default)]
    pub capture: CaptureLevel,
    /// OS process-tree root, or `None` when no trustworthy root is known.
    #[serde(default)]
    pub pid: Option<u32>,
    /// OS-observed root-process start time, used to detect PID reuse.
    #[serde(default)]
    pub process_started_at: Option<Timestamp>,
    /// Known shell exit code; absent means running or outcome unknown.
    #[serde(default)]
    pub exit_code: Option<i32>,
    /// Read-only log file of an adopted process, if one is known.
    #[serde(default)]
    pub log: Option<SessionLog>,
    /// Direct predecessor in a linear continuation history, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continued_from: Option<SessionId>,
    /// Latest deterministic watcher Health, if observations have produced one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<Health>,
    /// Latest training numbers read from output, if the run looks like training.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub training: Option<crate::TrainingSummary>,
    /// The AI coding agent running here, if the Command started one (6.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coding_agent: Option<Box<crate::coding_agent::CodingAgentSummary>>,
    /// The owner let search read this Session's saved output (5.S, FULL only).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub output_search: bool,
    /// When the owner hid this finished Session; it stays searchable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dismissed_at: Option<Timestamp>,
    /// What an agent running here last reported (6.4); in memory only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_state: Option<Box<crate::AgentReportedState>>,
    /// Where the Session belongs, as a path of up to four parts, e.g.
    /// `layout-tests/gemma/job-12`. Sessions sharing the first part show
    /// together; set by an agent or the owner (`SET_GROUP`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Time left for the running Command, from its counts or its history
    /// (B1); in memory only, absent between Commands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate: Option<Box<crate::ProgressEstimate>>,
    /// Started with `sentinal watch --sandbox`: a separate working folder (6.4).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sandbox: bool,
    /// A keeper holds this Session's terminal, so it survives a daemon
    /// restart or update (T5). False for one that ends with the daemon.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub kept: bool,
    /// When the session was created.
    pub created_at: Timestamp,
    /// When `state` last changed.
    pub updated_at: Timestamp,
}

/// Longest [`command_label`], in characters.
pub const MAX_COMMAND_LABEL_CHARS: usize = 32;

/// Most words in a [`command_label`].
const MAX_COMMAND_LABEL_WORDS: usize = 3;

/// A short, safe name for a command line (Q12): the program's file name and
/// the plain words after it, such as `python3 serve.py` for
/// `/usr/bin/python3 ./tools/serve.py --port 8765`. It stops at the first
/// option or word holding anything but letters, digits and `._-+`, so values,
/// URLs, quotes and paths beyond a file name stay out. `None` when the line
/// starts with an assignment (`TOKEN=… cmd`) or has no plain program name.
pub fn command_label(text: &str) -> Option<String> {
    fn plain(word: &str) -> bool {
        !word.is_empty()
            && word
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
    }
    let mut words = text.split_whitespace();
    let program = words.next()?.rsplit('/').next()?;
    if !plain(program) || program.starts_with('-') {
        return None;
    }
    let mut label: String = program.chars().take(MAX_COMMAND_LABEL_CHARS).collect();
    for word in words.take(MAX_COMMAND_LABEL_WORDS - 1) {
        let name = word.rsplit('/').next().unwrap_or_default();
        if word.starts_with('-') || !plain(name) {
            break;
        }
        if label.chars().count() + 1 + name.chars().count() > MAX_COMMAND_LABEL_CHARS {
            break;
        }
        label.push(' ');
        label.push_str(name);
    }
    Some(label)
}

impl Session {
    /// A new session in the `CREATED` state.
    pub fn new(
        id: SessionId,
        machine_id: MachineId,
        shell: impl Into<String>,
        cwd: impl Into<String>,
        at: Timestamp,
    ) -> Self {
        Session {
            id,
            machine_id,
            project_id: None,
            title: None,
            shell: shell.into(),
            cwd: cwd.into(),
            state: SessionState::Created,
            current_command: None,
            current_command_label: None,
            origin: SessionOrigin::Ui,
            capture: CaptureLevel::Full,
            pid: None,
            process_started_at: None,
            exit_code: None,
            log: None,
            continued_from: None,
            health: None,
            training: None,
            coding_agent: None,
            output_search: false,
            dismissed_at: None,
            agent_state: None,
            group: None,
            estimate: None,
            sandbox: false,
            kept: false,
            created_at: at,
            updated_at: at,
        }
    }

    /// Validate capture, process identity, and lifecycle invariants.
    pub fn validate(&self) -> Result<(), ProtocolError> {
        let valid_capture = matches!(
            (self.origin, self.capture),
            (SessionOrigin::Ui, CaptureLevel::Full)
                | (SessionOrigin::Watch, CaptureLevel::Full)
                | (SessionOrigin::AutoWrap, CaptureLevel::Full)
                | (SessionOrigin::ShellHook, CaptureLevel::Commands)
                | (SessionOrigin::Adopted, CaptureLevel::Process)
                | (SessionOrigin::Adopted, CaptureLevel::ProcessLog)
        );
        if !valid_capture {
            return Err(ProtocolError::InvalidOriginCapture {
                origin: self.origin,
                capture: self.capture,
            });
        }
        if self.pid == Some(0) {
            return Err(ProtocolError::InvalidPid(0));
        }
        if self.pid.is_none() && self.process_started_at.is_some() {
            return Err(ProtocolError::ProcessStartedWithoutPid);
        }
        if let Some(log) = &self.log {
            if self.origin != SessionOrigin::Adopted {
                return Err(ProtocolError::LogWithoutAdoption {
                    origin: self.origin,
                });
            }
            if !log.path.starts_with('/') {
                return Err(ProtocolError::RelativeLogPath(log.path.clone()));
            }
        }
        if self.continued_from == Some(self.id) {
            return Err(ProtocolError::SelfContinuation(self.id));
        }
        if let Some(health) = &self.health {
            health.validate()?;
        }
        if let Some(exit_code) = self.exit_code {
            let valid_exit = matches!(
                (self.state, exit_code),
                (SessionState::Completed, 0) | (SessionState::Failed, 1..=i32::MAX)
            ) || matches!(self.state, SessionState::Failed) && exit_code < 0;
            if !valid_exit {
                return Err(ProtocolError::InvalidSessionExit {
                    state: self.state,
                    exit_code,
                });
            }
        }
        Ok(())
    }

    /// Move to a new state, or return `InvalidTransition` and change nothing.
    ///
    /// Setting the state it already has is a no-op and succeeds.
    /// When the session stops being busy, `current_command` is cleared.
    pub fn transition(&mut self, to: SessionState, at: Timestamp) -> Result<(), ProtocolError> {
        if self.state == to {
            return Ok(());
        }
        if !self.state.can_transition_to(to) {
            return Err(ProtocolError::InvalidTransition {
                from: self.state,
                to,
            });
        }
        self.state = to;
        self.updated_at = at;
        if !to.is_busy() && to != SessionState::Disconnected {
            self.current_command = None;
            self.current_command_label = None;
            // An agent's report (6.4) describes its Command; it ends with it.
            self.agent_state = None;
        }
        Ok(())
    }

    /// A new shell started in this finished Session: the only way out of an
    /// end state. What the Session is (its ID, name, project, folder, group
    /// and creation time) stays; what described the ended shell goes.
    pub fn resume(
        &mut self,
        pid: Option<u32>,
        kept: bool,
        at: Timestamp,
    ) -> Result<(), ProtocolError> {
        if !self.state.is_finished() {
            return Err(ProtocolError::InvalidTransition {
                from: self.state,
                to: SessionState::Idle,
            });
        }
        self.state = SessionState::Idle;
        self.updated_at = at;
        self.pid = pid;
        self.kept = kept;
        self.process_started_at = None;
        self.exit_code = None;
        self.current_command = None;
        self.current_command_label = None;
        self.health = None;
        self.training = None;
        self.coding_agent = None;
        self.agent_state = None;
        self.estimate = None;
        self.dismissed_at = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn an_agent_report_clears_when_the_command_or_session_ends_but_not_while_waiting() {
        let report = crate::AgentReportedState::new(crate::AgentStatus::Working, Timestamp(5));
        let mut session = session_in(SessionState::Running);
        session.agent_state = Some(Box::new(report.clone()));
        session
            .transition(SessionState::Waiting, Timestamp(6))
            .unwrap();
        assert!(session.agent_state.is_some(), "a question keeps it");
        session
            .transition(SessionState::Running, Timestamp(7))
            .unwrap();
        session
            .transition(SessionState::Idle, Timestamp(8))
            .unwrap();
        assert_eq!(session.agent_state, None, "back at the prompt");

        let mut session = session_in(SessionState::Running);
        session.agent_state = Some(Box::new(report));
        session
            .transition(SessionState::Interrupted, Timestamp(9))
            .unwrap();
        assert_eq!(session.agent_state, None, "the Session ended");
    }
    use super::*;
    use SessionState::*;

    fn test_session() -> Session {
        Session::new(SessionId(1), "rtx-pc".into(), "/bin/zsh", "~", Timestamp(0))
    }

    fn session_in(state: SessionState) -> Session {
        let mut s = test_session();
        s.state = state;
        s
    }

    #[test]
    fn new_session_starts_created() {
        assert_eq!(test_session().state, Created);
    }

    #[test]
    fn created_session_becomes_idle_when_shell_is_ready() {
        let mut s = test_session();
        s.transition(Idle, Timestamp(10)).unwrap();
        assert_eq!(s.state, Idle);
        assert_eq!(s.updated_at, Timestamp(10));
    }

    #[test]
    fn created_session_cannot_start_running_directly() {
        let mut s = test_session();
        let err = s.transition(Running, Timestamp(10)).unwrap_err();
        assert_eq!(
            err,
            ProtocolError::InvalidTransition {
                from: Created,
                to: Running
            }
        );
    }

    #[test]
    fn failed_transition_changes_nothing() {
        let mut s = test_session();
        let before = s.clone();
        let _ = s.transition(Running, Timestamp(10));
        assert_eq!(s, before);
    }

    #[test]
    fn running_session_can_be_interrupted() {
        let mut s = session_in(Running);
        s.transition(Interrupted, Timestamp(5)).unwrap();
        assert_eq!(s.state, Interrupted);
    }

    #[test]
    fn finished_states_cannot_go_anywhere() {
        for end in [Completed, Failed, Interrupted] {
            for to in SessionState::ALL {
                assert!(
                    !end.can_transition_to(to),
                    "{end:?} should not transition to {to:?}"
                );
            }
        }
    }

    #[test]
    fn a_resumed_session_keeps_what_it_is_and_forgets_its_old_shell() {
        let mut session = session_in(Running);
        session.title = Some("Qwen Training".into());
        session.group = Some("qwen/ft".into());
        session.pid = Some(7);
        session.process_started_at = Some(Timestamp(2));
        session.transition(Failed, Timestamp(5)).unwrap();
        session.exit_code = Some(3);
        session.dismissed_at = Some(Timestamp(6));
        let ended = session.clone();

        session.resume(Some(9), true, Timestamp(8)).unwrap();

        assert_eq!(session.validate(), Ok(()));
        assert_eq!(session.state, Idle);
        assert_eq!((session.pid, session.kept), (Some(9), true));
        assert_eq!((session.exit_code, session.dismissed_at), (None, None));
        assert_eq!(session.process_started_at, None);
        assert_eq!(session.updated_at, Timestamp(8));
        assert_eq!(session.id, ended.id);
        assert_eq!(session.title, ended.title);
        assert_eq!(session.group, ended.group);
        assert_eq!(session.created_at, ended.created_at);
    }

    #[test]
    fn a_live_session_cannot_be_resumed() {
        for state in [Idle, Running, Waiting, Stalled, Disconnected] {
            let mut session = session_in(state);
            let before = session.clone();
            assert!(session.resume(Some(9), true, Timestamp(8)).is_err());
            assert_eq!(session, before);
        }
    }

    #[test]
    fn nothing_can_return_to_created() {
        for from in SessionState::ALL {
            assert!(!from.can_transition_to(Created), "{from:?} -> Created");
        }
    }

    #[test]
    fn idle_cannot_be_waiting_or_stalled_without_a_command() {
        assert!(!Idle.can_transition_to(Waiting));
        assert!(!Idle.can_transition_to(Stalled));
    }

    #[test]
    fn busy_states_can_move_between_each_other() {
        for from in [Running, Waiting, Stalled] {
            for to in [Running, Waiting, Stalled] {
                if from != to {
                    assert!(from.can_transition_to(to), "{from:?} -> {to:?}");
                }
            }
        }
    }

    #[test]
    fn any_live_state_can_become_disconnected() {
        for from in [Created, Idle, Running, Waiting, Stalled] {
            assert!(
                from.can_transition_to(Disconnected),
                "{from:?} -> Disconnected"
            );
        }
    }

    #[test]
    fn disconnected_session_can_reconnect_to_real_state() {
        for to in [
            Idle,
            Running,
            Waiting,
            Stalled,
            Completed,
            Failed,
            Interrupted,
        ] {
            assert!(Disconnected.can_transition_to(to), "Disconnected -> {to:?}");
        }
    }

    #[test]
    fn transition_to_same_state_is_a_no_op() {
        let mut s = session_in(Idle);
        s.transition(Idle, Timestamp(99)).unwrap();
        assert_eq!(s.updated_at, Timestamp(0), "timestamp must not change");
    }

    #[test]
    fn returning_to_idle_clears_current_command() {
        let mut s = session_in(Running);
        s.current_command = Some(CommandId(7));
        s.transition(Idle, Timestamp(1)).unwrap();
        assert_eq!(s.current_command, None);
    }

    #[test]
    fn disconnecting_keeps_current_command() {
        let mut s = session_in(Running);
        s.current_command = Some(CommandId(7));
        s.transition(Disconnected, Timestamp(1)).unwrap();
        assert_eq!(s.current_command, Some(CommandId(7)));
    }

    #[test]
    fn busy_and_finished_flags_are_correct() {
        assert!(Running.is_busy() && Waiting.is_busy() && Stalled.is_busy());
        assert!(!Idle.is_busy());
        assert!(Completed.is_finished() && Failed.is_finished() && Interrupted.is_finished());
        assert!(!Disconnected.is_finished());
    }

    #[test]
    fn every_capture_level_has_the_approved_capabilities() {
        let full = CaptureLevel::Full.capabilities();
        assert!(full.can_attach);
        assert!(full.can_send_input);
        assert!(full.can_resize);
        assert!(full.can_kill_daemon_pty);
        assert!(full.exposes_commands);
        assert!(full.exposes_terminal_output);
        assert!(!full.exposes_log_output);
        assert!(full.exposes_metrics);

        let commands = CaptureLevel::Commands.capabilities();
        assert!(!commands.can_attach);
        assert!(!commands.can_send_input);
        assert!(!commands.can_resize);
        assert!(!commands.can_kill_daemon_pty);
        assert!(commands.exposes_commands);
        assert!(!commands.exposes_terminal_output);
        assert!(!commands.exposes_log_output);
        assert!(commands.exposes_metrics);

        let process_log = CaptureLevel::ProcessLog.capabilities();
        assert!(!process_log.can_attach);
        assert!(!process_log.can_send_input);
        assert!(!process_log.can_resize);
        assert!(!process_log.can_kill_daemon_pty);
        assert!(!process_log.exposes_commands);
        assert!(!process_log.exposes_terminal_output);
        assert!(process_log.exposes_log_output);
        assert!(process_log.exposes_metrics);

        let process = CaptureLevel::Process.capabilities();
        assert!(!process.can_attach);
        assert!(!process.can_send_input);
        assert!(!process.can_resize);
        assert!(!process.can_kill_daemon_pty);
        assert!(!process.exposes_commands);
        assert!(!process.exposes_terminal_output);
        assert!(!process.exposes_log_output);
        assert!(process.exposes_metrics);
    }

    #[test]
    fn legacy_session_json_receives_safe_defaults() {
        let json = r#"{
            "id":1,"machine_id":"test","project_id":null,"title":null,
            "shell":"/bin/sh","cwd":"/work","state":"IDLE",
            "current_command":null,"created_at":1,"updated_at":2
        }"#;
        let session: Session = serde_json::from_str(json).unwrap();
        assert_eq!(session.origin, SessionOrigin::Ui);
        assert_eq!(session.capture, CaptureLevel::Full);
        assert_eq!(session.pid, None);
        assert_eq!(session.process_started_at, None);
        assert_eq!(session.exit_code, None);
        assert_eq!(session.continued_from, None);
        assert_eq!(session.health, None);
        assert_eq!(session.validate(), Ok(()));
    }

    #[test]
    fn session_cannot_continue_itself() {
        let mut session = test_session();
        session.continued_from = Some(session.id);
        assert_eq!(
            session.validate(),
            Err(ProtocolError::SelfContinuation(session.id))
        );
    }

    #[test]
    fn invalid_origin_capture_and_process_identity_are_rejected() {
        let mut session = test_session();
        session.origin = SessionOrigin::ShellHook;
        assert!(session
            .validate()
            .unwrap_err()
            .to_string()
            .contains("SHELL_HOOK"));

        session.capture = CaptureLevel::Commands;
        session.pid = Some(0);
        assert!(session
            .validate()
            .unwrap_err()
            .to_string()
            .contains("pid 0"));

        session.pid = None;
        session.process_started_at = Some(Timestamp(10));
        assert!(session
            .validate()
            .unwrap_err()
            .to_string()
            .contains("process_started_at"));
    }

    #[test]
    fn log_metadata_is_only_valid_on_adopted_sessions_with_absolute_paths() {
        let mut session = test_session();
        session.log = Some(SessionLog {
            path: "/work/train.log".into(),
            source: crate::LogSource::Stdout,
        });
        assert!(session
            .validate()
            .unwrap_err()
            .to_string()
            .contains("ADOPTED"));

        session.origin = SessionOrigin::Adopted;
        session.capture = CaptureLevel::Process;
        assert_eq!(session.validate(), Ok(()));

        session.log = Some(SessionLog {
            path: "train.log".into(),
            source: crate::LogSource::Explicit,
        });
        assert!(session
            .validate()
            .unwrap_err()
            .to_string()
            .contains("absolute"));
    }
}

/// Most parts in a group path.
pub const MAX_GROUP_PARTS: usize = 4;
/// Most characters in one part of a group path.
pub const MAX_GROUP_PART_CHARS: usize = 40;

/// A group path: 1–4 parts split by `/`, each 1–40 letters, digits, spaces,
/// `.`, `_` or `-`, not starting or ending with a space.
pub fn validate_group(group: &str) -> Result<(), crate::ProtocolError> {
    let parts: Vec<&str> = group.split('/').collect();
    let part_ok = |part: &&str| {
        let count = part.chars().count();
        (1..=MAX_GROUP_PART_CHARS).contains(&count)
            && part.trim() == *part
            && part
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-'))
    };
    if parts.len() <= MAX_GROUP_PARTS && parts.iter().all(part_ok) {
        Ok(())
    } else {
        Err(crate::ProtocolError::InvalidAgentChat {
            field: "group",
            reason: "must be 1-4 parts of letters, digits, spaces, . _ -, split by /",
        })
    }
}

#[cfg(test)]
mod group_tests {
    use super::validate_group;

    #[test]
    fn group_paths_are_short_plain_parts() {
        for good in [
            "layout-tests",
            "layout-tests/gemma/job 12",
            "a/b/c/d",
            "run_2.1",
        ] {
            assert!(validate_group(good).is_ok(), "{good}");
        }
        for bad in [
            "",
            "a//b",
            "/a",
            "a/b/c/d/e",
            " a",
            "a\nb",
            "x".repeat(41).as_str(),
            "a/<b>",
        ] {
            assert!(validate_group(bad).is_err(), "{bad}");
        }
    }
}
