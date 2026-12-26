//! Shared wire types for terminal-agent.
//!
//! This crate is the contract between the daemon, the web UI, the CLI and the
//! intelligence layer. It contains only data types and small, pure helper
//! functions — no I/O, no async, no clocks.
//!
//! Module map:
//! - [`ids`]      — typed IDs (`SessionId`, `CommandId`, ...)
//! - [`time`]     — `Timestamp` and `DurationMs`
//! - [`machine`]  — a computer running the daemon
//! - [`session`]  — a persistent terminal and its state machine
//! - [`command`]  — one command typed into a session
//! - [`session_log`] — log metadata for adopted processes
//! - [`failure`]  — why a Command failed and the line that proves it
//! - [`command_line`] — rendering structured Watch argv as quoted shell input
//! - [`event`]    — structured things that happened (the system's common language)
//! - [`health`]   — deterministic current Session assessment
//! - [`recipe`]   — reusable command templates
//! - [`job`]      — work waiting for its turn on a Machine
//! - [`process`]  — OS processes and aggregate resource use
//! - [`metric`]   — machine and session resource measurements
//! - [`message`]  — what travels over the WebSocket, wrapped in an [`Envelope`]
//! - [`local`]    — private local socket location
//! - [`auth`]     — single-user password authentication over HTTP
//! - [`link`]     — Machine enrollment, the control registry, and worker links
//! - [`search`]   — search everywhere and its shared ranking (5.S)
//! - [`complete`] — autocomplete and its frecency formula (5.A)
//! - [`coding_agent`] — AI coding agents running in a Session (6.1)

pub mod agent;
pub mod agent_chat;
pub mod agent_state;
pub mod auth;
pub mod coding_agent;
pub mod command;
pub mod command_line;
pub mod complete;
pub mod error;
pub mod estimate;
pub mod event;
pub mod evidence;
pub mod failure;
pub mod health;
pub mod health_report;
pub mod ids;
pub mod job;
pub mod job_list;
pub mod job_messages;
pub mod job_pause;
pub mod link;
pub mod local;
pub mod machine;
pub mod machine_details;
pub mod machine_use;
pub mod message;
pub mod metric;
pub mod notification;
pub mod observability;
pub mod pairing;
mod pairing_words;
pub mod process;
pub mod projection;
pub mod recipe;
pub mod release;
pub mod search;
pub mod session;
pub mod session_env;
pub mod session_log;
mod think;
pub mod time;
pub mod training;
pub mod worker_update;

pub use agent_chat::{ChatEntry, ChatItem};
pub use agent_state::{parse_agent_eta, validate_agent_progress};
pub use agent_state::{
    AgentReportedState, AgentStatus, MAX_AGENT_DETAIL_CHARS, MAX_AGENT_ETA_SECS, MAX_AGENT_STEPS,
    MAX_AGENT_TASK_CHARS,
};
pub use auth::{
    AuthChangePasswordRequest, AuthFailure, AuthFailureCode, AuthLoginRequest, AuthSession,
    AuthSessionInfo, AuthSetupRequest, AuthStatus, DeviceSignIn, DeviceSignIns,
};
pub use command::{Command, CommandClass, CommandStatus};
pub use command_line::{render_command_line, ShellDialect, MAX_RENDERED_COMMAND_BYTES};
pub use error::ProtocolError;
pub use estimate::{EstimateBasis, EstimateConfidence, ProgressEstimate};
pub use event::{
    Event, EventKind, PromptKind, PromptOption, Resource, SessionPrompt, Severity,
    MAX_SESSION_PROMPT_BYTES,
};
pub use failure::{failed_text, ChangedOption, CommandFailure, FailureReason, FailureSource};
pub use health::{
    Health, HealthLevel, HealthOverall, MAX_HEALTH_EVIDENCE, MAX_HEALTH_EVIDENCE_BYTES,
};
pub use ids::{CommandId, EventId, JobId, MachineId, ProjectId, SessionId};
pub use job::{CodeVersion, Job, JobRun, JobSpec, JobState};
pub use job_list::{JobList, JobListEnd, JobListEndReason, JobQueue, ListedJob};
pub use job_messages::JobMessages;
pub use job_pause::{
    JobAnswer, JobPause, JobProcess, JobProgress, JobQuestion, JobQuestionKind, PauseHow,
    PauseOption,
};
pub use link::{MachineCapability, MachineRole, Secret};
pub use machine::{Gpu, Machine, MachineStatus, Os};
pub use machine_details::{
    CheckpointSeen, GpuHolder, GpuUse, MachineDetails, MachineMetricPoint, MetricRange, PauseCheck,
    PauseVerdict, ProcessSummary, SessionProcesses,
};
pub use machine_use::{MachineUse, MachineUseSettings, MachineUseState};
pub use message::{
    ClientRequest, DaemonMessage, Envelope, LocalErrorCode, LocalRequest, LocalResponse,
    RequestErrorCode, ViewerMode, MAX_ANSWER_TEXT_BYTES, MAX_COMMAND_TEXT_BYTES,
    MAX_LOCAL_FRAME_BYTES, PROTOCOL_VERSION,
};
pub use metric::{GpuMetrics, MachineMetrics, SessionMetrics};
pub use notification::{
    ApnsDeviceRequest, NotificationCategory, NotificationConfigurationState,
    NotificationDeliveryState, NotificationFacts, NotificationIntent,
    NotificationIntentAcknowledgement, NotificationIntentBatch, NotificationIntentRejection,
    NotificationIntentRejectionCode, NotificationJournalEntry, NotificationResultClass,
    NotificationRuleSet, NotificationRules, NotificationStatus, PushProvider, PushProviderMode,
    PushProviderModeRequest, PushPublicKey, PushSubscriptionInfo, PushSubscriptionKeys,
    PushSubscriptionList, PushSubscriptionRequest, PushSubscriptionState, SessionNotificationRule,
    MAX_APNS_DEVICE_TOKEN_HEX, MIN_APNS_DEVICE_TOKEN_HEX,
};
pub use process::{tree_totals, Process, ProcessState, ProcessTotals};
pub use projection::{
    ControlProjectedMachine, ControlProjectionMessage, ControlProjectionSnapshot,
    ControlSnapshotReason, ProjectedCaptureCapabilities, ProjectedEventFacts,
    ProjectedEventSummary, ProjectedHealth, ProjectedMetricScope, ProjectedMetrics,
    ProjectedProgressUnit, ProjectedSession, ProjectionAcknowledgement,
    ProjectionAcknowledgementStatus, ProjectionBatch, ProjectionChange, ProjectionFreshness,
    ProjectionResyncReason, ProjectionSyncAction, ProjectionSyncDirective, ProjectionSyncReport,
    MAX_PROJECTION_BATCH_BYTES, MAX_PROJECTION_CHANGES, PROJECTION_SCHEMA_VERSION,
};
pub use recipe::{Recipe, RecipeParam};
pub use session::{
    command_label, CaptureCapabilities, CaptureLevel, Session, SessionOrigin, SessionState,
};
pub use session_log::{LogSource, SessionLog};
pub use think::{
    LocalModel, ModelChoice, ModelEngine, ModelFile, ModelTestProgress, ModelTestResult, ModelTry,
    ModelTryState, ThinkSettings, ThinkStatus, UnexplainedFailure,
};
pub use time::{DurationMs, Timestamp};
pub use training::{LossTrend, TrainingSummary};
