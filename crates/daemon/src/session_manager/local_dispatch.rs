//! Answering validated private local-socket requests.

use super::{SessionManager, SessionManagerError};
use protocol::{LocalErrorCode, LocalRequest, LocalResponse};

impl SessionManager {
    /// Dispatch one verified local-socket request.
    pub fn handle_local(&self, request: LocalRequest) -> LocalResponse {
        // The socket layer validates too; this keeps direct callers safe.
        if let Err(error) = request.validate() {
            return LocalResponse::Error {
                code: LocalErrorCode::InvalidRequest,
                message: error.to_string(),
            };
        }
        let result = match request {
            LocalRequest::RegisterShell {
                pid,
                shell,
                cwd,
                title,
            } => self
                .register_shell(pid, &shell, &cwd, title)
                .map(|session| LocalResponse::Session {
                    session: Box::new(session),
                }),
            LocalRequest::ShellCommandStarted {
                session_id,
                pid,
                sequence,
                text,
                cwd,
                started_at,
            } => self
                .report_shell_command_started(session_id, pid, sequence, &text, &cwd, started_at)
                .and_then(|started| match started {
                    Some(command) => Ok(LocalResponse::Command { command }),
                    None => self
                        .session(session_id)
                        .map(|session| LocalResponse::Session {
                            session: Box::new(session),
                        }),
                }),
            LocalRequest::ShellCommandFinished {
                session_id,
                pid,
                sequence,
                exit_code,
                finished_at,
            } => self
                .shell_command_finished(session_id, pid, sequence, exit_code, finished_at)
                .and_then(|finished| match finished {
                    Some(command) => Ok(LocalResponse::Command { command }),
                    None => self
                        .session(session_id)
                        .map(|session| LocalResponse::Session {
                            session: Box::new(session),
                        }),
                }),
            LocalRequest::AdoptProcess {
                pid,
                title,
                log_path,
            } => self
                .adopt_process(pid, title, log_path)
                .map(|session| LocalResponse::Session {
                    session: Box::new(session),
                }),
            LocalRequest::AgentState {
                session_id,
                status,
                detail,
                task,
                step,
                steps,
                eta_secs,
                caller_pid,
            } => self
                .report_agent_state(
                    session_id,
                    super::agent_state::AgentReport {
                        status: Some(status),
                        detail,
                        task,
                        step,
                        steps,
                        eta_secs,
                    },
                    caller_pid,
                )
                .map(|session| LocalResponse::Session {
                    session: Box::new(session),
                }),
            LocalRequest::Detach {
                session_id,
                caller_pid,
            } => {
                self.request_detach(session_id, caller_pid)
                    .map(|session| LocalResponse::Session {
                        session: Box::new(session),
                    })
            }
            LocalRequest::SetGroup { session_id, group } => {
                self.set_group(session_id, group)
                    .map(|session| LocalResponse::Session {
                        session: Box::new(session),
                    })
            }
            LocalRequest::AgentTranscript {
                session_id,
                path,
                caller_pid,
            } => self
                .link_agent_transcript(session_id, &path, caller_pid)
                .map(|session| LocalResponse::Session {
                    session: Box::new(session),
                }),
            LocalRequest::SetThink { settings } => self
                .inner
                .thinking
                .set(settings)
                .map(|status| LocalResponse::Think { status })
                .map_err(SessionManagerError::from),
            LocalRequest::GetThink => self
                .inner
                .thinking
                .status()
                .map(|status| LocalResponse::Think { status })
                .ok_or(crate::thinking::ThinkingError::Lock.into()),
            LocalRequest::NextFailure { caller_pid } => self
                .inner
                .thinking
                .started_here(caller_pid)
                .map(|()| LocalResponse::UnexplainedFailure {
                    failure: self.inner.thinking.next(),
                })
                .map_err(SessionManagerError::from),
            LocalRequest::AnswerFailure {
                command_id,
                line,
                failed,
                took_ms,
                load_ms,
                caller_pid,
            } => self
                .inner
                .thinking
                .started_here(caller_pid)
                .map_err(SessionManagerError::from)
                .and_then(|()| {
                    let thinking = &self.inner.thinking;
                    let answer = crate::thinking::Answer {
                        line,
                        failed,
                        took_ms,
                        load_ms,
                    };
                    if thinking.answered_try(command_id, answer) {
                        Ok(())
                    } else {
                        self.answer_failure(command_id, line)
                    }
                })
                .map(|()| LocalResponse::FailureAnswered { command_id }),
            // Machine identity and control links belong to the link manager.
            LocalRequest::GetIdentity
            | LocalRequest::ConnectControl { .. }
            | LocalRequest::ConnectionStatus
            | LocalRequest::DisconnectControl
            | LocalRequest::RequestApproval { .. }
            | LocalRequest::ClaimApproval
            | LocalRequest::CancelApproval
            | LocalRequest::HandoffWorkers { .. }
            | LocalRequest::WriteHealthReport { .. }
            | LocalRequest::Complete { .. }
            | LocalRequest::ResetIdentity => {
                return LocalResponse::Error {
                    code: LocalErrorCode::Unavailable,
                    message: "Machine links are handled by the link manager".into(),
                }
            }
        };
        result.unwrap_or_else(|error| LocalResponse::Error {
            code: error_code(&error),
            message: error.to_string(),
        })
    }
}

fn error_code(error: &SessionManagerError) -> LocalErrorCode {
    match error {
        SessionManagerError::UnknownSession(_)
        | SessionManagerError::NoFailure(_)
        | SessionManagerError::ProcessNotFound(_) => LocalErrorCode::NotFound,
        SessionManagerError::ProcessNotOwned { .. }
        | SessionManagerError::NotShellHook(_)
        | SessionManagerError::ShellPidMismatch { .. }
        | SessionManagerError::AgentCallerUnknown
        | SessionManagerError::Thinking(crate::thinking::ThinkingError::Stranger)
        | SessionManagerError::AgentOutsideSession { .. }
        | SessionManagerError::TranscriptRefused { .. } => LocalErrorCode::Forbidden,
        SessionManagerError::AgentReportsNotTaken(_)
        | SessionManagerError::AgentProgressInvalid(_) => LocalErrorCode::InvalidRequest,
        SessionManagerError::SequenceConflict { .. }
        | SessionManagerError::AlreadyAdopted { .. } => LocalErrorCode::Conflict,
        SessionManagerError::AdoptSelf(_) | SessionManagerError::InvalidLog { .. } => {
            LocalErrorCode::InvalidRequest
        }
        SessionManagerError::NoSuchLine { .. }
        | SessionManagerError::Thinking(crate::thinking::ThinkingError::Refused(_)) => {
            LocalErrorCode::InvalidRequest
        }
        SessionManagerError::ProcessProbeUnavailable => LocalErrorCode::Unavailable,
        SessionManagerError::Protocol(_) => LocalErrorCode::InvalidRequest,
        _ => LocalErrorCode::Internal,
    }
}
