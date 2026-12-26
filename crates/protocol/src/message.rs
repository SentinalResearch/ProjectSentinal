//! Messages that travel over the WebSocket between clients and the daemon.
//!
//! Every JSON message is wrapped in an [`Envelope`] with a protocol version.
//! Raw terminal bytes do **not** use these types; they go in binary frames.

use crate::{
    link::{
        normalize_pairing_code, validate_control_url, validate_display_name, ConnectionReport,
        ControlUrlPolicy, Secret,
    },
    Command, Event, Machine, MachineId, MachineMetrics, NotificationJournalEntry,
    NotificationRuleSet, NotificationRules, NotificationStatus, ProtocolError, Recipe, Session,
    SessionId, SessionMetrics, SessionOrigin, Timestamp,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;

/// Current protocol version. Bump when a change breaks old clients.
pub const PROTOCOL_VERSION: u32 = 1;
/// Maximum JSON body accepted on the private local socket.
pub const MAX_LOCAL_FRAME_BYTES: usize = 65_536;
/// Maximum UTF-8 bytes in externally reported Command text.
pub const MAX_COMMAND_TEXT_BYTES: usize = 49_152;
const MAX_TITLE_BYTES: usize = 256;
const MAX_PATH_BYTES: usize = 4_096;
const MAX_ARGUMENT_BYTES: usize = 16_384;
const MAX_ARGUMENTS_BYTES: usize = 49_152;

/// A versioned wrapper around any message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Envelope<T> {
    /// Protocol version the sender speaks.
    pub version: u32,
    /// The message itself.
    pub payload: T,
}

impl<T: Serialize + DeserializeOwned> Envelope<T> {
    /// Wrap a message with the current protocol version.
    pub fn new(payload: T) -> Self {
        Envelope {
            version: PROTOCOL_VERSION,
            payload,
        }
    }

    /// Serialize to a JSON string.
    pub fn encode(&self) -> Result<String, ProtocolError> {
        Ok(serde_json::to_string(self)?)
    }

    /// Parse JSON, rejecting versions this build does not speak.
    ///
    /// The version is checked before the payload, so a newer client gets a
    /// clear "unsupported version" error instead of a confusing parse error.
    pub fn decode(json: &str) -> Result<Self, ProtocolError> {
        #[derive(Deserialize)]
        struct VersionOnly {
            version: u32,
        }
        let VersionOnly { version } = serde_json::from_str(json)?;
        if version != PROTOCOL_VERSION {
            return Err(ProtocolError::UnsupportedVersion {
                got: version,
                supported: PROTOCOL_VERSION,
            });
        }
        Ok(serde_json::from_str(json)?)
    }
}

/// Requests a client (web UI, CLI, agent) sends to the daemon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ClientRequest {
    /// Ask for the machine description.
    GetMachine,
    /// Ask for all sessions on this machine.
    ListSessions,
    /// Start a new session.
    CreateSession {
        /// Shell to run; `None` uses the user's default shell.
        shell: Option<String>,
        /// Starting directory; `None` uses the home directory.
        cwd: Option<String>,
        /// Terminal width in columns.
        cols: u16,
        /// Terminal height in rows.
        rows: u16,
        /// How this daemon-owned Session was requested.
        #[serde(default)]
        origin: SessionOrigin,
        /// Optional user-visible Session title.
        #[serde(default)]
        title: Option<String>,
        /// Optional initial Command represented as executable plus exact arguments.
        #[serde(default)]
        command: Option<Vec<String>>,
        /// The starting terminal's environment (AUTO_WRAP and WATCH only), so
        /// the shell sees the same PATH and variables as that terminal.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        env: Option<Vec<(String, String)>>,
        /// Start in its own working folder (`sentinal watch --sandbox`, 6.4).
        /// Not a security boundary: the shell still runs as the owner.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
        sandbox: bool,
    },
    /// Start a new shell in a finished FULL Session: the same Session goes on
    /// with its saved text. Its programs and shell variables are gone.
    ResumeSession {
        /// Finished Session.
        session_id: SessionId,
    },
    /// Continue one finished FULL Session as a distinct generation. Older
    /// clients send this; newer ones send `RESUME_SESSION`.
    ContinueSession {
        /// Finished source Session.
        session_id: SessionId,
    },
    /// Start streaming a session's output to this client.
    Attach {
        /// Session to attach to.
        session_id: SessionId,
        /// Send the Session's scrollback before the screen, so the viewer can
        /// scroll back. Off for viewers that draw into a real terminal (the CLI).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        history: bool,
        /// This viewer's box in columns (T3). With `rows`, it makes this a
        /// sized viewer, which gets `SESSION_SIZE`; without, an old client.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        cols: Option<u16>,
        /// This viewer's box in rows (T3). Sent together with `cols`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        rows: Option<u16>,
        /// `OBSERVE` never sets the size and may not type (T3). Default
        /// `INTERACTIVE`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        mode: Option<ViewerMode>,
    },
    /// This viewer's box changed, or it gained or lost focus (T3). Only for
    /// a Session this connection is attached to.
    ViewerState {
        /// The attached Session.
        session_id: SessionId,
        /// The viewer's box in columns.
        cols: u16,
        /// The viewer's box in rows.
        rows: u16,
        /// The owner is using this viewer now (focus or typing).
        active: bool,
    },
    /// Answer the question in Event `event_id`, refused with
    /// `PROMPT_CHANGED` once a newer question replaced it (T3.4).
    ///
    /// A menu is answered by `option`: the daemon checks the menu on screen
    /// is the one reported, then moves from the marked row to it and presses
    /// Enter. A line question (`[y/N]`) is answered by `text`, followed by
    /// Enter when `submit` is set. Exactly one of `option` and `text`.
    AnswerPrompt {
        /// The waiting Session.
        session_id: SessionId,
        /// The `WAITING_FOR_INPUT` Event that asked.
        event_id: crate::EventId,
        /// 0-based place of the chosen answer in that Event's `options`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        option: Option<u8>,
        /// The answer to a line question, at most
        /// [`MAX_ANSWER_TEXT_BYTES`] bytes and no control characters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        /// Press Enter after `text`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        submit: bool,
    },
    /// Stop streaming a session's output. The session keeps running.
    Detach {
        /// Session to detach from.
        session_id: SessionId,
    },
    /// Change the terminal size.
    Resize {
        /// Session to resize.
        session_id: SessionId,
        /// New width in columns.
        cols: u16,
        /// New height in rows.
        rows: u16,
    },
    /// Kill the session's shell and everything in it.
    Kill {
        /// Session to kill.
        session_id: SessionId,
    },
    /// Query stored command history, optionally restricted to one session.
    GetHistory {
        /// Session to restrict results to; `None` returns machine-wide history.
        session_id: Option<SessionId>,
        /// Maximum number of commands to return.
        limit: u32,
    },
    /// Put a Session in a group, or take it out with `None`; answered with
    /// the updated Session.
    SetGroup {
        /// The Session.
        session_id: SessionId,
        /// A path such as `layout-tests/gemma`, or `None`.
        group: Option<String>,
    },
    /// The conversation an agent Session's own file holds (AC1); answered
    /// with `CHAT`, empty and `linked: false` when no file is linked.
    GetChat {
        /// The agent Session.
        session_id: SessionId,
    },
    /// Query persisted Events, optionally restricted to one Session.
    GetEvents {
        /// Session to restrict results to; `None` returns machine-wide Events.
        session_id: Option<SessionId>,
        /// Return Events with IDs greater than this value.
        after: Option<crate::EventId>,
        /// Maximum number of Events, from 1 through 500.
        limit: u32,
    },
    /// Rank Command lines that start with `prefix` (5.A).
    Complete {
        /// The Session being typed into; its cwd and project apply.
        #[serde(default)]
        session_id: Option<SessionId>,
        /// What is on the line so far.
        prefix: String,
        /// The directory being typed in; overrides the Session's.
        #[serde(default)]
        cwd: Option<String>,
        /// Also offer Commands that never succeeded.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_failed: bool,
        /// Most completions, 1 through [`crate::complete::MAX_COMPLETE_LIMIT`].
        limit: u32,
    },
    /// Hide a finished Session (and its continuation chain) on every device.
    DismissSession {
        /// The finished Session.
        session_id: SessionId,
    },
    /// Show a hidden Session (and its continuation chain) again.
    RestoreSession {
        /// The hidden Session.
        session_id: SessionId,
    },
    /// Permanently erase a finished Session (and its continuation chain).
    DeleteSession {
        /// The finished Session.
        session_id: SessionId,
    },
    /// Let search read a FULL Session's saved output, or stop (5.S). Off by default.
    SetOutputSearch {
        /// The Session.
        session_id: SessionId,
        /// On or off.
        enabled: bool,
    },
    /// Say whether a failure's explanation was right (6.6). Saves that failure
    /// to an owner-only file on this Machine; the reply is `FAILURE_RATED`.
    RateFailure {
        /// The failed Command.
        command_id: crate::CommandId,
        /// The owner's answer.
        right: bool,
    },
    /// Search this Machine's Sessions, Commands, Events, and Recipes (5.S).
    Search {
        /// What the owner typed.
        query: String,
        /// Where to look; empty means everywhere.
        #[serde(default)]
        scopes: Vec<crate::search::SearchScope>,
        /// Optional narrowing.
        #[serde(default)]
        filters: crate::search::SearchFilters,
        /// Most hits to return, 1 through [`crate::search::MAX_SEARCH_LIMIT`].
        limit: u32,
    },
    /// Search command text using the daemon's full-text index.
    SearchCommands {
        /// Full-text query entered by the user.
        query: String,
        /// Maximum number of commands to return.
        limit: u32,
    },
    /// List Recipes available on this Machine.
    ListRecipes,
    /// Render and run a Recipe on this Machine.
    RunRecipe {
        /// Daemon-local Recipe ID.
        recipe_id: String,
        /// User values rendered through [`Recipe::render`].
        values: BTreeMap<String, String>,
        /// Existing Session to receive the command, or a new Session when absent.
        session_id: Option<SessionId>,
    },
    /// Validate and store a user Recipe on this Machine.
    SaveRecipe {
        /// Recipe definition to persist.
        recipe: Recipe,
    },
    /// List this Machine's Jobs. Every other Job request is answered the same
    /// way, with `JOBS`.
    ListJobs,
    /// Check a Job and put it at the end of the list. It starts nothing.
    AddJob {
        /// What to run.
        spec: Box<crate::JobSpec>,
    },
    /// Check every waiting Job again.
    CheckJobs,
    /// Start one waiting Job now, if its checks pass and nothing else runs.
    StartJob {
        /// The Job.
        job_id: crate::JobId,
    },
    /// The owner looked at a Job with `needs_accept`: it may start as it is now.
    AcceptJob {
        /// The Job.
        job_id: crate::JobId,
    },
    /// Move a waiting Job before another one, or to the end.
    MoveJob {
        /// The Job to move.
        job_id: crate::JobId,
        /// The waiting Job it goes before; `None` is the end.
        before: Option<crate::JobId>,
    },
    /// Cancel a Job that is not finished; one that runs is stopped.
    CancelJob {
        /// The Job.
        job_id: crate::JobId,
    },
    /// Take a finished Job off the list. Its Session stays.
    RemoveJob {
        /// The Job.
        job_id: crate::JobId,
    },
    /// Approve these Jobs together: this Machine starts them one at a time, in
    /// this order as far as each can start. It replaces an earlier list. Any
    /// Job that is not as the owner saw it refuses the whole approval.
    ApproveJobList {
        /// The Jobs as shown to the owner.
        jobs: Vec<crate::ListedJob>,
        /// Nothing starts from the list after this time.
        ends_at: Timestamp,
    },
    /// Start nothing more from the approved list. A running Job goes on.
    EndJobList,
    /// Tell the queue to start nothing until this is turned off again.
    SetHandsOff {
        /// On or off.
        on: bool,
    },
    /// Pause a running Job (J4).
    PauseJob {
        /// Which Job.
        job_id: crate::JobId,
        /// How.
        how: crate::PauseHow,
    },
    /// Let a paused Job go on, or drop a pause that has not begun to stop it.
    ResumeJob {
        /// Which Job.
        job_id: crate::JobId,
    },
    /// Answer the question a Job has open.
    AnswerJob {
        /// Which Job.
        job_id: crate::JobId,
        /// Its [`crate::JobQuestion::id`]; an answer to an older one is refused.
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        question_id: u64,
        /// The answer.
        answer: crate::JobAnswer,
    },
    /// "I'm using this": the queue starts nothing, the GPU is cleared, and the
    /// owner's model is started.
    TakeMachine,
    /// "I'm done": the model is ended, and the queue goes on.
    GiveBackMachine,
    /// Answer the question about the owner's model.
    AnswerMachineUse {
        /// Its [`crate::JobQuestion::id`].
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        question_id: u64,
        /// The answer.
        answer: crate::JobAnswer,
    },
    /// Choose what `TAKE_MACHINE` does.
    SetMachineUse {
        /// The choice.
        settings: crate::MachineUseSettings,
    },
    /// Choose when this Machine writes to the owner about its Jobs (J3.3).
    SetJobMessages {
        /// The times.
        messages: crate::JobMessages,
    },
    /// This Machine's local model. The next three are answered the same way,
    /// with `LOCAL_MODEL`.
    GetLocalModel,
    /// Turn the local model on with something the Machine already has, or off.
    SetLocalModel {
        /// The choice; `None` turns it off.
        choice: Option<crate::ModelChoice>,
    },
    /// Ask the local model a test question. Nothing of it is saved.
    TryLocalModel {
        /// A number the browser picks, to find the answer by.
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        id: u64,
        /// The command that failed.
        command: String,
        /// Its exit code.
        exit_code: i32,
        /// Its output, oldest line first.
        lines: Vec<String>,
    },
    /// Test the local model with every question whose answer Sentinal knows.
    /// The numbers are kept on the Machine.
    TestLocalModel {
        /// Start one, or stop the one that runs.
        run: bool,
    },
    /// Read default and per-Session notification rules.
    GetNotificationRules,
    /// Replace the default rule or one Session override.
    SetNotificationRule {
        /// `None` changes this Machine's default.
        session_id: Option<SessionId>,
        /// Complete rule value.
        rules: NotificationRuleSet,
    },
    /// Read the bounded, secret-free delivery journal.
    GetNotificationJournal,
    /// Host, daemon, link, and per-Session process facts for the Machine page.
    GetMachineDetails,
    /// Machine-wide CPU, RAM, and GPU history over `range`.
    GetMachineMetrics {
        /// How far back to reach.
        range: crate::MetricRange,
    },
}

/// How a viewer takes part in a Session's size (T3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ViewerMode {
    /// Types and may set the size.
    #[default]
    Interactive,
    /// Only looks (peek cards, read-only pages): never sets the size, and its
    /// input is refused.
    Observe,
}

impl ClientRequest {
    /// Check values that the type system cannot, like a zero terminal size.
    pub fn validate(&self) -> Result<(), ProtocolError> {
        match self {
            ClientRequest::Attach { cols, rows, .. } if cols.is_some() != rows.is_some() => {
                Err(ProtocolError::InvalidTerminalSize {
                    cols: cols.unwrap_or(0),
                    rows: rows.unwrap_or(0),
                })
            }
            ClientRequest::Attach {
                cols: Some(cols),
                rows: Some(rows),
                ..
            }
            | ClientRequest::CreateSession { cols, rows, .. }
            | ClientRequest::Resize { cols, rows, .. }
            | ClientRequest::ViewerState { cols, rows, .. }
                if *cols == 0 || *rows == 0 =>
            {
                Err(ProtocolError::InvalidTerminalSize {
                    cols: *cols,
                    rows: *rows,
                })
            }
            ClientRequest::AnswerPrompt { option, text, .. } => match (option, text) {
                (Some(_), None) => Ok(()),
                (None, Some(text)) => {
                    if text.len() > MAX_ANSWER_TEXT_BYTES || text.chars().any(char::is_control) {
                        Err(ProtocolError::InvalidAnswer(
                            "an answer is at most 256 bytes, with no control characters",
                        ))
                    } else {
                        Ok(())
                    }
                }
                _ => Err(ProtocolError::InvalidAnswer(
                    "answer with exactly one of option and text",
                )),
            },
            ClientRequest::CreateSession {
                shell,
                cwd,
                origin,
                title,
                command,
                env,
                sandbox,
                ..
            } => {
                if !matches!(
                    origin,
                    SessionOrigin::Ui | SessionOrigin::Watch | SessionOrigin::AutoWrap
                ) {
                    return Err(ProtocolError::InvalidOriginCapture {
                        origin: *origin,
                        capture: crate::CaptureLevel::Full,
                    });
                }
                if *sandbox && *origin != SessionOrigin::Watch {
                    return Err(ProtocolError::SandboxNeedsWatch);
                }
                validate_optional_text("shell", shell.as_deref(), MAX_PATH_BYTES)?;
                validate_optional_text("cwd", cwd.as_deref(), MAX_PATH_BYTES)?;
                validate_optional_text("title", title.as_deref(), MAX_TITLE_BYTES)?;
                if let Some(argv) = command {
                    validate_argv(argv)?;
                }
                crate::session_env::validate_session_env(*origin, env.as_deref())
            }
            ClientRequest::ContinueSession { session_id }
            | ClientRequest::ResumeSession { session_id }
                if session_id.0 == 0 =>
            {
                Err(ProtocolError::InvalidIdentifier {
                    field: "session_id",
                })
            }
            ClientRequest::AddJob { spec } => spec.validate(),
            ClientRequest::ApproveJobList { jobs, ends_at } => {
                crate::job_list::validate_approval(jobs, *ends_at)
            }
            ClientRequest::StartJob { job_id }
            | ClientRequest::AcceptJob { job_id }
            | ClientRequest::CancelJob { job_id }
            | ClientRequest::RemoveJob { job_id }
            | ClientRequest::PauseJob { job_id, .. }
            | ClientRequest::ResumeJob { job_id }
            | ClientRequest::AnswerJob { job_id, .. } => crate::job::validate_id(*job_id),
            ClientRequest::SetMachineUse { settings } => settings.validate(),
            ClientRequest::SetJobMessages { messages } => messages.validate(),
            ClientRequest::MoveJob { job_id, before } => {
                crate::job::validate_id(*job_id)?;
                before.map_or(Ok(()), crate::job::validate_id)
            }
            ClientRequest::SetGroup { session_id, group } => {
                if session_id.0 == 0 {
                    return Err(ProtocolError::InvalidIdentifier {
                        field: "session_id",
                    });
                }
                group
                    .as_deref()
                    .map_or(Ok(()), crate::session::validate_group)
            }
            ClientRequest::GetChat { session_id } if session_id.0 == 0 => {
                Err(ProtocolError::InvalidIdentifier {
                    field: "session_id",
                })
            }
            ClientRequest::GetEvents {
                session_id: Some(session_id),
                ..
            } if session_id.0 == 0 => Err(ProtocolError::InvalidIdentifier {
                field: "session_id",
            }),
            ClientRequest::GetEvents { limit, .. } if !(1..=500).contains(limit) => {
                Err(ProtocolError::InvalidQueryLimit {
                    field: "events",
                    actual: *limit,
                    maximum: 500,
                })
            }
            ClientRequest::Complete {
                prefix, cwd, limit, ..
            } => crate::complete::validate_request(prefix, cwd.as_deref(), *limit),
            ClientRequest::Search { query, .. }
                if query.len() > crate::search::MAX_SEARCH_QUERY_BYTES =>
            {
                Err(ProtocolError::FieldTooLong {
                    field: "query",
                    actual: query.len(),
                    maximum: crate::search::MAX_SEARCH_QUERY_BYTES,
                })
            }
            ClientRequest::Search { limit, .. }
                if !(1..=crate::search::MAX_SEARCH_LIMIT).contains(limit) =>
            {
                Err(ProtocolError::InvalidQueryLimit {
                    field: "search",
                    actual: *limit,
                    maximum: crate::search::MAX_SEARCH_LIMIT,
                })
            }
            _ => Ok(()),
        }
    }
}

/// Requests accepted only through the same-user private Unix socket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LocalRequest {
    /// Register an ordinary interactive shell for COMMANDS capture.
    RegisterShell {
        /// Root shell PID.
        pid: u32,
        /// Shell executable.
        shell: String,
        /// Current working directory.
        cwd: String,
        /// Optional display title.
        title: Option<String>,
    },
    /// Record an exact external-shell Command start.
    ShellCommandStarted {
        /// Registered shell Session.
        session_id: SessionId,
        /// Registered shell PID.
        pid: u32,
        /// Monotonic per-shell correlation sequence.
        sequence: u64,
        /// Exact Command text reported by the shell.
        text: String,
        /// Working directory at Command start.
        cwd: String,
        /// Shell-observed start timestamp.
        started_at: Timestamp,
    },
    /// Finish the external-shell Command with the matching sequence.
    ShellCommandFinished {
        /// Registered shell Session.
        session_id: SessionId,
        /// Registered shell PID.
        pid: u32,
        /// Sequence supplied at Command start.
        sequence: u64,
        /// Shell exit code.
        exit_code: i32,
        /// Shell-observed finish timestamp.
        finished_at: Timestamp,
    },
    /// Register an existing same-user process for read-only observation.
    AdoptProcess {
        /// Process-tree root PID.
        pid: u32,
        /// Optional display title.
        title: Option<String>,
        /// Optional explicit read-only log path.
        log_path: Option<String>,
    },
    /// Return this daemon's immutable Machine ID.
    GetIdentity,
    /// Pair this daemon with a control Machine using a one-time code.
    ConnectControl {
        /// Control origin, e.g. `https://sentinal-control.example.ts.net`.
        control_url: String,
        /// One-time code typed by the owner; never logged.
        pairing_code: Secret,
        /// Proposed display name; the hostname when absent.
        display_name: Option<String>,
    },
    /// Report this daemon's control link.
    ConnectionStatus,
    /// Remove this daemon's control link and tell the control when possible.
    DisconnectControl,
    /// Replace a corrupt or unwanted Machine identity with a new one.
    ResetIdentity,
    /// Ask a discovered control to approve this Machine (4.E §6).
    RequestApproval {
        /// Control origin.
        control_url: String,
        /// The control's Machine ID from discovery; a different answer is refused.
        control_machine_id: MachineId,
        /// Proposed display name; the hostname when absent.
        display_name: Option<String>,
        /// Moving from another control: keep the current link until this
        /// request is claimed (absent from older CLIs: false).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        keep_current_link: bool,
    },
    /// Try to claim the pending approval once.
    ClaimApproval,
    /// Withdraw the pending approval request.
    CancelApproval,
    /// On a control: list (`dry_run`) or move every active worker to another control.
    HandoffWorkers {
        /// The control to move them to; `None` only lists them (`dry_run`).
        target: Option<crate::pairing::LinkMoveRequest>,
        /// Only list the workers that would be moved.
        dry_run: bool,
    },
    /// On a control: write the 4.H health report to the data directory.
    WriteHealthReport {
        /// Range covered.
        range: crate::health_report::HealthRange,
        /// Whether Machines are named.
        names: crate::health_report::ReportNames,
    },
    /// An agent inside a Session reports what it is doing (6.4).
    ///
    /// The request names no process: the daemon asks the OS which process is
    /// calling and accepts only one running inside `session_id`.
    AgentState {
        /// The Session the agent runs in (from `SENTINAL_SESSION_ID`).
        session_id: SessionId,
        /// What the agent says it is doing.
        status: crate::AgentStatus,
        /// One owner-visible line, at most 200 characters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        /// The task, at most 80 characters (6.5).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task: Option<String>,
        /// The current step, at most `steps` (6.5).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<u32>,
        /// Steps in the plan, at most 10 000 (6.5).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        steps: Option<u32>,
        /// The agent's guess of seconds left, at most 7 days (6.5).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        eta_secs: Option<u32>,
        /// The calling process as the OS reported it; set by the socket
        /// layer after decoding, never read from the wire.
        #[serde(skip)]
        #[cfg_attr(feature = "ts", ts(skip))]
        caller_pid: Option<u32>,
    },
    /// `sentinal detach` from inside a Session: its attached terminals let go,
    /// as with the detach key. Accepted only from a process inside it.
    Detach {
        /// The Session (from `SENTINAL_SESSION_ID`).
        session_id: SessionId,
        /// The calling process as the OS reported it; set by the socket
        /// layer after decoding, never read from the wire.
        #[serde(skip)]
        #[cfg_attr(feature = "ts", ts(skip))]
        caller_pid: Option<u32>,
    },
    /// Put a Session in a group, or take it out (`sentinal group`).
    SetGroup {
        /// The Session.
        session_id: SessionId,
        /// A path such as `layout-tests/gemma`, or `None`.
        group: Option<String>,
    },
    /// An agent inside a Session names its own conversation file (AC1), from
    /// its start hook. Accepted, like `AGENT_STATE`, only from a process
    /// running inside `session_id`.
    AgentTranscript {
        /// The Session the agent runs in (from `SENTINAL_SESSION_ID`).
        session_id: SessionId,
        /// The conversation file, absolute.
        path: String,
        /// The calling process as the OS reported it; set by the socket
        /// layer after decoding, never read from the wire.
        #[serde(skip)]
        #[cfg_attr(feature = "ts", ts(skip))]
        caller_pid: Option<u32>,
    },
    /// Rank Command lines that start with `prefix` (5.A).
    Complete {
        /// The Session being typed into; its cwd and project apply.
        #[serde(default)]
        session_id: Option<SessionId>,
        /// What is on the line so far.
        prefix: String,
        /// The directory being typed in; overrides the Session's.
        #[serde(default)]
        cwd: Option<String>,
        /// Also offer Commands that never succeeded.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_failed: bool,
        /// Most completions, 1 through [`crate::complete::MAX_COMPLETE_LIMIT`].
        limit: u32,
    },
    /// Turn the local model on, or off with `None` (6.6 step 2).
    SetThink {
        /// The model file and the program that runs it.
        settings: Option<crate::ThinkSettings>,
    },
    /// Whether the local model is on.
    GetThink,
    /// The program that asks the model takes the next unexplained failure.
    /// Answered only for the program this daemon started: the reply holds output.
    NextFailure {
        /// The calling process as the OS reported it; set by the socket
        /// layer after decoding, never read from the wire.
        #[serde(skip)]
        #[cfg_attr(feature = "ts", ts(skip))]
        caller_pid: Option<u32>,
    },
    /// The model's answer about the failure taken last.
    AnswerFailure {
        /// The Command it was handed.
        command_id: crate::CommandId,
        /// The line that shows the cause, from 1; `None` when no line does.
        line: Option<u32>,
        /// The model could not answer, so `line` says nothing.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        failed: bool,
        /// How long the model took, without loading.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional, type = "number"))]
        took_ms: Option<u64>,
        /// How long the model that answered took to load.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional, type = "number"))]
        load_ms: Option<u64>,
        /// The calling process as the OS reported it; set by the socket
        /// layer after decoding, never read from the wire.
        #[serde(skip)]
        #[cfg_attr(feature = "ts", ts(skip))]
        caller_pid: Option<u32>,
    },
}

impl LocalRequest {
    /// Validate fields before local dispatch mutates structured state.
    pub fn validate(&self) -> Result<(), ProtocolError> {
        match self {
            LocalRequest::RegisterShell {
                pid,
                shell,
                cwd,
                title,
            } => {
                validate_pid(*pid)?;
                validate_text("shell", shell, MAX_PATH_BYTES)?;
                validate_text("cwd", cwd, MAX_PATH_BYTES)?;
                validate_optional_text("title", title.as_deref(), MAX_TITLE_BYTES)
            }
            LocalRequest::ShellCommandStarted {
                session_id,
                pid,
                sequence,
                text,
                cwd,
                ..
            } => {
                validate_local_identity(*session_id, *pid, *sequence)?;
                validate_text("command text", text, MAX_COMMAND_TEXT_BYTES)?;
                validate_text("cwd", cwd, MAX_PATH_BYTES)
            }
            LocalRequest::ShellCommandFinished {
                session_id,
                pid,
                sequence,
                ..
            } => validate_local_identity(*session_id, *pid, *sequence),
            LocalRequest::AdoptProcess {
                pid,
                title,
                log_path,
            } => {
                validate_pid(*pid)?;
                validate_optional_text("title", title.as_deref(), MAX_TITLE_BYTES)?;
                validate_optional_text("log_path", log_path.as_deref(), MAX_PATH_BYTES)
            }
            LocalRequest::ConnectControl {
                control_url,
                pairing_code,
                display_name,
            } => {
                validate_control_url(control_url, ControlUrlPolicy::Development)
                    .or_else(|_| validate_control_url(control_url, ControlUrlPolicy::Production))?;
                normalize_pairing_code(pairing_code.expose())?;
                display_name
                    .as_deref()
                    .map(validate_display_name)
                    .transpose()?;
                Ok(())
            }
            LocalRequest::RequestApproval {
                control_url,
                control_machine_id,
                display_name,
                ..
            } => {
                validate_control_url(control_url, ControlUrlPolicy::Development)
                    .or_else(|_| validate_control_url(control_url, ControlUrlPolicy::Production))?;
                if !control_machine_id.is_ulid() {
                    return Err(ProtocolError::InvalidPairingRequest(
                        "control Machine ID is not a ULID",
                    ));
                }
                display_name
                    .as_deref()
                    .map(validate_display_name)
                    .transpose()?;
                Ok(())
            }
            LocalRequest::ClaimApproval | LocalRequest::CancelApproval => Ok(()),
            LocalRequest::HandoffWorkers { target, dry_run } => match target {
                Some(target) => target.validate(ControlUrlPolicy::Development),
                None if *dry_run => Ok(()),
                None => Err(ProtocolError::InvalidPairingRequest(
                    "a handoff needs a control to move the workers to",
                )),
            },
            LocalRequest::GetIdentity
            | LocalRequest::ConnectionStatus
            | LocalRequest::DisconnectControl
            | LocalRequest::ResetIdentity
            | LocalRequest::GetThink
            | LocalRequest::NextFailure { .. }
            | LocalRequest::AnswerFailure { .. }
            | LocalRequest::SetThink { settings: None }
            | LocalRequest::WriteHealthReport { .. } => Ok(()),
            LocalRequest::SetThink {
                settings: Some(settings),
            } => {
                validate_text("model", &settings.model, MAX_PATH_BYTES)?;
                validate_text("server", &settings.server, MAX_PATH_BYTES)
            }
            LocalRequest::Complete {
                prefix, cwd, limit, ..
            } => crate::complete::validate_request(prefix, cwd.as_deref(), *limit),
            LocalRequest::Detach { session_id, .. } if session_id.0 == 0 => {
                Err(ProtocolError::InvalidIdentifier {
                    field: "session_id",
                })
            }
            LocalRequest::Detach { .. } => Ok(()),
            LocalRequest::SetGroup { session_id, group } => {
                if session_id.0 == 0 {
                    return Err(ProtocolError::InvalidIdentifier {
                        field: "session_id",
                    });
                }
                group
                    .as_deref()
                    .map_or(Ok(()), crate::session::validate_group)
            }
            LocalRequest::AgentTranscript {
                session_id, path, ..
            } => {
                if session_id.0 == 0 {
                    return Err(ProtocolError::InvalidIdentifier {
                        field: "session_id",
                    });
                }
                crate::agent_chat::validate_transcript_path(path)
            }
            LocalRequest::AgentState {
                session_id,
                detail,
                task,
                step,
                steps,
                eta_secs,
                ..
            } => {
                if session_id.0 == 0 {
                    return Err(ProtocolError::InvalidIdentifier {
                        field: "session_id",
                    });
                }
                crate::agent_state::validate_agent_detail(detail.as_deref())?;
                crate::agent_state::validate_agent_progress(
                    task.as_deref(),
                    *step,
                    *steps,
                    *eta_secs,
                )
            }
        }
    }
}

/// Stable categories for private local-ingress errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LocalErrorCode {
    /// JSON or field validation failed.
    InvalidRequest,
    /// Peer identity did not authorize the request.
    Forbidden,
    /// Referenced process or Session was not found.
    NotFound,
    /// Existing state conflicts with the request.
    Conflict,
    /// The operation belongs to a later Milestone 1b stage.
    Unavailable,
    /// An internal operation failed safely.
    Internal,
    /// The control rejected the pairing code, or pairing is locked.
    CodeRejected,
    /// The control could not be reached or is not a control.
    ControlUnreachable,
    /// This daemon already has a control link.
    AlreadyConnected,
    /// This daemon has no control link.
    NotConnected,
    /// The Machine identity file is unreadable or invalid.
    IdentityCorrupt,
}

/// Replies emitted by the private local Unix socket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LocalResponse {
    /// A local Session was registered or found.
    Session {
        /// Current Session state (boxed: it is far larger than the other replies).
        session: Box<Session>,
    },
    /// A local Command was recorded or updated.
    Command {
        /// Current Command state.
        command: Command,
    },
    /// This daemon's Machine identity.
    Identity {
        /// Immutable Machine ID.
        machine_id: MachineId,
        /// Hostname, the default display name.
        hostname: String,
    },
    /// This daemon's control link.
    Connection {
        /// Link state without secrets.
        connection: ConnectionReport,
    },
    /// The control recorded and verified an approval request.
    ApprovalRequested {
        /// `pr_` handle.
        request_id: String,
        /// Words the owner must see on the control too.
        verification_words: Vec<String>,
        /// When the request expires.
        expires_at: Timestamp,
    },
    /// The approval request has not produced a link (yet, or ever).
    ApprovalState {
        /// `PENDING` (ask again), `REJECTED`, `CANCELLED`, or `EXPIRED`.
        state: crate::pairing::PairingRequestState,
    },
    /// Workers listed or moved by a handoff.
    Handoff {
        /// One entry per active worker.
        workers: Vec<crate::pairing::WorkerHandoff>,
    },
    /// Reply to `COMPLETE`, best first.
    Completions {
        /// Ranked completions.
        completions: Vec<crate::complete::Completion>,
    },
    /// The local model's settings and state.
    Think {
        /// The state.
        status: crate::ThinkStatus,
    },
    /// Reply to `NEXT_FAILURE`.
    UnexplainedFailure {
        /// `None` when nothing waits.
        failure: Option<crate::UnexplainedFailure>,
    },
    /// The model's answer was taken.
    FailureAnswered {
        /// The Command.
        command_id: crate::CommandId,
    },
    /// The health report was written (owner-only file in the data directory).
    HealthReportWritten {
        /// Absolute path of the report.
        path: String,
        /// Its size.
        bytes: u64,
    },
    /// Request failed without stopping the listener.
    Error {
        /// Stable error category.
        code: LocalErrorCode,
        /// Bounded human-readable description.
        message: String,
    },
}

fn validate_pid(pid: u32) -> Result<(), ProtocolError> {
    if pid == 0 {
        Err(ProtocolError::InvalidPid(pid))
    } else {
        Ok(())
    }
}

fn validate_local_identity(
    session_id: SessionId,
    pid: u32,
    sequence: u64,
) -> Result<(), ProtocolError> {
    if session_id.0 == 0 {
        return Err(ProtocolError::InvalidIdentifier {
            field: "session_id",
        });
    }
    validate_pid(pid)?;
    if sequence == 0 {
        return Err(ProtocolError::InvalidCommandSequence(sequence));
    }
    Ok(())
}

pub(crate) fn validate_argv(argv: &[String]) -> Result<(), ProtocolError> {
    let Some(executable) = argv.first() else {
        return Err(ProtocolError::EmptyCommandArgv);
    };
    if executable.is_empty() {
        return Err(ProtocolError::EmptyCommandExecutable);
    }
    let mut total = 0_usize;
    for argument in argv {
        if argument.len() > MAX_ARGUMENT_BYTES {
            return Err(ProtocolError::FieldTooLong {
                field: "command argument",
                actual: argument.len(),
                maximum: MAX_ARGUMENT_BYTES,
            });
        }
        total = total.saturating_add(argument.len());
    }
    if total > MAX_ARGUMENTS_BYTES {
        return Err(ProtocolError::CommandArgumentsTooLong {
            actual: total,
            maximum: MAX_ARGUMENTS_BYTES,
        });
    }
    Ok(())
}

fn validate_optional_text(
    field: &'static str,
    value: Option<&str>,
    maximum: usize,
) -> Result<(), ProtocolError> {
    value.map_or(Ok(()), |value| validate_text(field, value, maximum))
}

fn validate_text(field: &'static str, value: &str, maximum: usize) -> Result<(), ProtocolError> {
    if value.is_empty() {
        return Err(ProtocolError::EmptyField { field });
    }
    if value.len() > maximum {
        return Err(ProtocolError::FieldTooLong {
            field,
            actual: value.len(),
            maximum,
        });
    }
    Ok(())
}

/// Messages the daemon sends to clients.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DaemonMessage {
    /// Description of this machine.
    Machine {
        /// The machine.
        machine: Machine,
    },
    /// Full list of sessions (reply to `LIST_SESSIONS`).
    Sessions {
        /// All sessions on this machine.
        sessions: Vec<Session>,
    },
    /// This Machine's Jobs (reply to every Job request): those that wait in
    /// their order, then the rest, newest first.
    Jobs {
        /// The Jobs.
        jobs: Vec<crate::Job>,
        /// What the queue does by itself; absent from a daemon without one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        queue: Option<crate::JobQueue>,
    },
    /// This Machine's local model (reply to its three requests).
    LocalModel {
        /// What it is and does.
        local_model: crate::LocalModel,
    },
    /// These Sessions were permanently erased (reply to `DELETE_SESSION`).
    SessionsDeleted {
        /// Every erased generation.
        session_ids: Vec<SessionId>,
    },
    /// A session was created or changed.
    SessionUpdated {
        /// The session's new state.
        session: Session,
    },
    /// A command started or finished.
    CommandUpdated {
        /// The command's new state.
        command: Command,
    },
    /// An answer to "Was this right?" was saved (reply to `RATE_FAILURE`).
    FailureRated {
        /// The failed Command.
        command_id: crate::CommandId,
    },
    /// Something happened.
    Event {
        /// The event.
        event: Event,
    },
    /// Bounded persisted Events ordered oldest first.
    Events {
        /// Events matching the request.
        events: Vec<Event>,
    },
    /// The Session's terminal size (T3), to sized viewers only: on attach,
    /// before the snapshot, and on every change, followed at once by a
    /// reset and a snapshot at this size. Viewers draw at it.
    SessionSize {
        /// The Session.
        session_id: SessionId,
        /// Columns.
        cols: u16,
        /// Rows.
        rows: u16,
        /// This viewer's report set the size.
        owner: bool,
    },
    /// Terminals attached to this Session should detach now, as if the
    /// detach key was pressed (`sentinal detach`). Web viewers ignore it.
    DetachRequested {
        /// The Session.
        session_id: SessionId,
    },
    /// An agent Session's conversation (AC1): every kept entry in reply to
    /// `GET_CHAT` (`from_start`), then new entries as the agent writes them.
    Chat {
        /// The agent Session.
        session_id: SessionId,
        /// Whether a conversation file is linked to the Session.
        linked: bool,
        /// True when `entries` replaces what the viewer had.
        from_start: bool,
        /// Oldest first, at most `MAX_CHAT_ENTRIES`.
        entries: Vec<crate::ChatEntry>,
    },
    /// Current resource measurements for the machine.
    MachineMetrics {
        /// The machine measurements.
        metrics: MachineMetrics,
    },
    /// Current aggregate resource measurements for a session.
    SessionMetrics {
        /// The session measurements.
        metrics: SessionMetrics,
    },
    /// Stored commands ordered from newest to oldest.
    History {
        /// Commands matching the history request.
        commands: Vec<Command>,
    },
    /// Reply to `COMPLETE`, best first.
    Completions {
        /// Ranked completions.
        completions: Vec<crate::complete::Completion>,
    },
    /// Reply to `SEARCH`, best first.
    SearchResults {
        /// Ranked hits from this Machine.
        hits: Vec<crate::search::SearchHit>,
    },
    /// Recipes available on this Machine.
    Recipes {
        /// Valid built-in and user Recipes.
        recipes: Vec<Recipe>,
    },
    /// Current notification rules and safe delivery configuration.
    NotificationRules {
        /// Rules stored by this Machine.
        rules: NotificationRules,
        /// Secret-free ntfy configuration state.
        status: NotificationStatus,
    },
    /// Reply to `GET_MACHINE_DETAILS`.
    MachineDetails {
        /// Facts for the Machine page.
        details: crate::MachineDetails,
    },
    /// Reply to `GET_MACHINE_METRICS`, oldest point first.
    MachineMetricsHistory {
        /// The requested range.
        range: crate::MetricRange,
        /// Bucketed averages.
        points: Vec<crate::MachineMetricPoint>,
    },
    /// Bounded notification delivery journal.
    NotificationJournal {
        /// Newest attempted deliveries first.
        entries: Vec<NotificationJournalEntry>,
    },
    /// A request failed.
    Error {
        /// Human-readable reason.
        message: String,
        /// Why, when a client can act on it; absent for most failures.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<RequestErrorCode>,
    },
}

/// Why a request failed, for the failures a client handles differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RequestErrorCode {
    /// The Session is not waiting for an answer any more.
    NotWaiting,
    /// A newer question replaced the one answered; nothing was typed.
    PromptChanged,
    /// The menu on screen is not the one reported; nothing was typed.
    MenuChanged,
    /// No menu option is marked on screen; nothing was typed.
    NothingMarked,
    /// The chosen option is not in the menu.
    NoSuchOption,
}

/// Longest line answer `ANSWER_PROMPT` types, in bytes.
pub const MAX_ANSWER_TEXT_BYTES: usize = 256;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_round_trips_through_json() {
        let original = Envelope::new(ClientRequest::ListSessions);
        let decoded = Envelope::<ClientRequest>::decode(&original.encode().unwrap()).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn decode_rejects_other_protocol_versions() {
        let json = r#"{"version": 999, "payload": {"type": "LIST_SESSIONS"}}"#;
        assert_eq!(
            Envelope::<ClientRequest>::decode(json),
            Err(ProtocolError::UnsupportedVersion {
                got: 999,
                supported: PROTOCOL_VERSION
            })
        );
    }

    #[test]
    fn decode_reports_version_error_even_if_payload_is_unknown() {
        let json = r#"{"version": 2, "payload": {"type": "SOMETHING_NEW"}}"#;
        assert!(matches!(
            Envelope::<ClientRequest>::decode(json),
            Err(ProtocolError::UnsupportedVersion { got: 2, .. })
        ));
    }

    #[test]
    fn decode_rejects_unknown_request_type() {
        let json = r#"{"version": 1, "payload": {"type": "FORMAT_DISK"}}"#;
        assert!(matches!(
            Envelope::<ClientRequest>::decode(json),
            Err(ProtocolError::Json(_))
        ));
    }

    #[test]
    fn decode_rejects_malformed_json() {
        assert!(matches!(
            Envelope::<ClientRequest>::decode("{not json"),
            Err(ProtocolError::Json(_))
        ));
    }

    #[test]
    fn resize_to_zero_is_invalid() {
        let req = ClientRequest::Resize {
            session_id: SessionId(1),
            cols: 0,
            rows: 24,
        };
        assert_eq!(
            req.validate(),
            Err(ProtocolError::InvalidTerminalSize { cols: 0, rows: 24 })
        );
    }

    #[test]
    fn create_session_with_zero_rows_is_invalid() {
        let req = ClientRequest::CreateSession {
            shell: None,
            cwd: None,
            cols: 80,
            rows: 0,
            origin: SessionOrigin::Ui,
            title: None,
            command: None,
            env: None,
            sandbox: false,
        };
        assert!(req.validate().is_err());
    }

    #[test]
    fn smallest_terminal_is_valid() {
        let req = ClientRequest::Resize {
            session_id: SessionId(1),
            cols: 1,
            rows: 1,
        };
        assert_eq!(req.validate(), Ok(()));
    }

    #[test]
    fn continuation_requires_a_nonzero_session_id() {
        for request in [
            ClientRequest::ContinueSession {
                session_id: SessionId(0),
            },
            ClientRequest::ResumeSession {
                session_id: SessionId(0),
            },
        ] {
            assert_eq!(
                request.validate(),
                Err(ProtocolError::InvalidIdentifier {
                    field: "session_id"
                })
            );
        }
    }

    #[test]
    fn event_queries_require_a_bounded_limit_and_valid_session() {
        let valid = ClientRequest::GetEvents {
            session_id: Some(SessionId(1)),
            after: Some(crate::EventId(0)),
            limit: 500,
        };
        assert_eq!(valid.validate(), Ok(()));

        let zero = ClientRequest::GetEvents {
            session_id: None,
            after: None,
            limit: 0,
        };
        assert!(matches!(
            zero.validate(),
            Err(ProtocolError::InvalidQueryLimit { actual: 0, .. })
        ));

        let bad_session = ClientRequest::GetEvents {
            session_id: Some(SessionId(0)),
            after: None,
            limit: 1,
        };
        assert!(matches!(
            bad_session.validate(),
            Err(ProtocolError::InvalidIdentifier {
                field: "session_id"
            })
        ));
    }

    #[test]
    fn legacy_create_session_receives_ui_defaults() {
        let json = r#"{"version":1,"payload":{"type":"CREATE_SESSION","shell":null,"cwd":"/tmp","cols":80,"rows":24}}"#;
        let envelope = Envelope::<ClientRequest>::decode(json).unwrap();
        assert!(matches!(
            envelope.payload,
            ClientRequest::CreateSession {
                origin: SessionOrigin::Ui,
                title: None,
                command: None,
                ..
            }
        ));
    }

    #[test]
    fn create_session_validates_origin_cwd_and_structured_command() {
        let request = ClientRequest::CreateSession {
            shell: None,
            cwd: Some(String::new()),
            cols: 80,
            rows: 24,
            origin: SessionOrigin::Watch,
            title: None,
            command: Some(vec!["python".into(), "train.py".into()]),
            env: None,
            sandbox: false,
        };
        assert!(request.validate().unwrap_err().to_string().contains("cwd"));

        let empty = ClientRequest::CreateSession {
            shell: None,
            cwd: None,
            cols: 80,
            rows: 24,
            origin: SessionOrigin::Watch,
            title: None,
            command: Some(Vec::new()),
            env: None,
            sandbox: false,
        };
        assert!(empty.validate().unwrap_err().to_string().contains("argv"));

        let executable = ClientRequest::CreateSession {
            shell: None,
            cwd: None,
            cols: 80,
            rows: 24,
            origin: SessionOrigin::Watch,
            title: None,
            command: Some(vec![String::new()]),
            env: None,
            sandbox: false,
        };
        assert!(executable
            .validate()
            .unwrap_err()
            .to_string()
            .contains("executable"));
    }

    #[test]
    fn local_requests_validate_pid_sequence_and_bounded_text() {
        let bad_pid = LocalRequest::RegisterShell {
            pid: 0,
            shell: "/bin/zsh".into(),
            cwd: "/tmp".into(),
            title: None,
        };
        assert!(bad_pid
            .validate()
            .unwrap_err()
            .to_string()
            .contains("pid 0"));

        let bad_sequence = LocalRequest::ShellCommandStarted {
            session_id: SessionId(1),
            pid: 10,
            sequence: 0,
            text: "true".into(),
            cwd: "/tmp".into(),
            started_at: crate::Timestamp(1),
        };
        assert!(bad_sequence
            .validate()
            .unwrap_err()
            .to_string()
            .contains("sequence 0"));

        let oversized = LocalRequest::ShellCommandStarted {
            session_id: SessionId(1),
            pid: 10,
            sequence: 1,
            text: "x".repeat(MAX_COMMAND_TEXT_BYTES + 1),
            cwd: "/tmp".into(),
            started_at: crate::Timestamp(1),
        };
        assert!(oversized
            .validate()
            .unwrap_err()
            .to_string()
            .contains("command text"));
    }
}
