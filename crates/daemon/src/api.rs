//! Axum HTTP and WebSocket API for daemon clients.

mod attach;
pub mod auth_routes;
#[cfg(test)]
mod capture_tests;
mod output;

use crate::insights::MachineInsights;
use crate::{
    auth::AuthManager,
    control::{routes::ControlRoutes, ControlService},
    framing::{decode_terminal_frame, encode_terminal_frame},
    link::LinkManager,
    notifications::NotificationService,
    origin::OriginPolicy,
    push::gateway::PushGateway,
    recipes::RecipeCatalog,
    session_manager::{Attachment, CreateSession, SessionManager},
};
use attach::AttachedOutput;
use axum::{
    extract::{
        connect_info::ConnectInfo,
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade},
        Extension, Request, State,
    },
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{any, get},
    Json, Router,
};
use protocol::{ClientRequest, DaemonMessage, Envelope, Machine, SessionId, PROTOCOL_VERSION};
use serde::Serialize;
use std::{collections::HashMap, net::SocketAddr};
use tokio::{sync::mpsc, task::JoinHandle};

/// Shared state used by every daemon API route.
#[derive(Clone)]
pub struct AppState {
    /// Persistent sessions controlled by this daemon.
    pub sessions: SessionManager,
    /// Description returned by the machine endpoint.
    pub machine: Machine,
    auth: AuthManager,
    control: Option<ControlService>,
    link: Option<LinkManager>,
    origins: OriginPolicy,
    behind_tailscale_serve: bool,
    development: bool,
    recipes: RecipeCatalog,
    completer: crate::complete::Completer,
    notifications: Option<NotificationService>,
    push: Option<PushGateway>,
    release: Option<crate::control::ControlRelease>,
    insights: Option<MachineInsights>,
    jobs: Option<crate::jobs::Jobs>,
    worker_updater: Option<crate::worker_update::WorkerUpdater>,
}

impl AppState {
    /// Build API state with persistent single-user authentication.
    ///
    /// No browser origin is allowed until [`AppState::with_origins`] says so.
    pub fn new(sessions: SessionManager, machine: Machine, auth: AuthManager) -> Self {
        let (recipes, _) = RecipeCatalog::load(None);
        AppState {
            sessions,
            machine,
            auth,
            control: None,
            link: None,
            origins: OriginPolicy::new(&[], false)
                .unwrap_or_else(|_| unreachable!("empty list is valid")),
            behind_tailscale_serve: false,
            development: false,
            recipes,
            completer: crate::complete::Completer::default(),
            notifications: None,
            push: None,
            release: None,
            insights: None,
            jobs: None,
            worker_updater: None,
        }
    }

    /// Exact browser origins allowed on every route.
    pub fn with_origins(mut self, origins: OriginPolicy) -> Self {
        self.origins = origins;
        self
    }

    /// Enable the control role.
    pub fn with_control(mut self, control: Option<ControlService>) -> Self {
        self.control = control;
        self
    }

    /// Let the control start this worker's self-update (4.E §11).
    pub fn with_worker_updater(mut self, updater: crate::worker_update::WorkerUpdater) -> Self {
        self.worker_updater = Some(updater);
        self
    }

    /// Attach this daemon's worker link.
    pub fn with_link(mut self, link: LinkManager) -> Self {
        self.link = Some(link);
        self
    }

    /// Trust `Tailscale-User-Login` from loopback peers (Tailscale Serve).
    pub fn with_tailscale_serve(mut self, enabled: bool) -> Self {
        self.behind_tailscale_serve = enabled;
        self
    }

    /// Enable development-only authentication compatibility such as query tokens.
    pub fn with_development(mut self, enabled: bool) -> Self {
        self.development = enabled;
        self
    }

    /// Rank completions with these settings (5.A).
    pub fn with_completer(mut self, completer: crate::complete::Completer) -> Self {
        self.completer = completer;
        self
    }

    /// Install the Recipe catalog loaded for this daemon.
    pub fn with_recipes(mut self, recipes: RecipeCatalog) -> Self {
        self.recipes = recipes;
        self
    }

    /// Install the Machine page's host facts, process trees, and history.
    pub fn with_insights(mut self, insights: MachineInsights) -> Self {
        self.insights = Some(insights);
        self
    }

    /// Install this Machine's Jobs (J2).
    pub fn with_jobs(mut self, jobs: crate::jobs::Jobs) -> Self {
        self.jobs = Some(jobs);
        self
    }

    /// Install local notification rules and delivery for this daemon.
    pub fn with_notifications(mut self, notifications: NotificationService) -> Self {
        self.notifications = Some(notifications);
        self
    }

    /// Install the control-owned native Push gateway.
    pub fn with_push(mut self, push: Option<PushGateway>) -> Self {
        self.push = push;
        self
    }

    /// Install the control's owner-signed release service.
    pub fn with_release(mut self, release: Option<crate::control::ControlRelease>) -> Self {
        self.release = release;
        self
    }

    /// Who is logging in: the Tailscale user behind Serve, else the peer IP.
    pub(crate) fn client_key(
        &self,
        headers: &axum::http::HeaderMap,
        address: SocketAddr,
    ) -> String {
        if self.behind_tailscale_serve && address.ip().is_loopback() {
            if let Some(login) = headers
                .get("tailscale-user-login")
                .and_then(|value| value.to_str().ok())
                .filter(|login| !login.is_empty() && login.len() <= 256)
            {
                return format!("tailscale:{login}");
            }
        }
        address.ip().to_string()
    }

    /// Decode, validate, and dispatch one WebSocket text frame, from a
    /// connection with no attachments.
    pub async fn dispatch_text(&self, text: &str) -> WsAction {
        self.dispatch_on(text, &Connection::default()).await
    }

    /// [`dispatch_text`](Self::dispatch_text) for one connection: its
    /// address and the viewer it is for each attached Session (T3).
    pub(crate) async fn dispatch_on(&self, text: &str, connection: &Connection) -> WsAction {
        let request = match Envelope::<ClientRequest>::decode(text) {
            Ok(envelope) => envelope.payload,
            Err(error) => return error_action(error),
        };
        if let Err(error) = request.validate() {
            return error_action(error);
        }

        match request {
            ClientRequest::GetMachine => WsAction::Reply(DaemonMessage::Machine {
                machine: self.machine.clone(),
            }),
            ClientRequest::ListSessions => match self.sessions.list() {
                Ok(sessions) => WsAction::Reply(DaemonMessage::Sessions { sessions }),
                Err(error) => error_action(error),
            },
            ClientRequest::CreateSession {
                shell,
                cwd,
                cols,
                rows,
                origin,
                title,
                command,
                env,
                sandbox,
            } => {
                let request = CreateSession {
                    shell,
                    cwd: cwd.map(Into::into),
                    cols,
                    rows,
                    origin,
                    title,
                    command,
                    env,
                    sandbox,
                };
                match self.sessions.create(request).await {
                    Ok(session) => WsAction::Reply(DaemonMessage::SessionUpdated { session }),
                    Err(error) => error_action(error),
                }
            }
            ClientRequest::ResumeSession { session_id } => {
                match self.sessions.resume_session(session_id).await {
                    Ok(session) => WsAction::Reply(DaemonMessage::SessionUpdated { session }),
                    Err(error) => error_action(error),
                }
            }
            ClientRequest::ContinueSession { session_id } => {
                match self.sessions.continue_session(session_id).await {
                    Ok(session) => WsAction::Reply(DaemonMessage::SessionUpdated { session }),
                    Err(error) => error_action(error),
                }
            }
            ClientRequest::Attach {
                session_id,
                history,
                cols,
                rows,
                mode,
            } => match self.sessions.attach_viewer(
                session_id,
                history,
                crate::session_manager::ViewerOptions {
                    size: cols.zip(rows),
                    mode: mode.unwrap_or_default(),
                    client_addr: connection.client_addr.clone(),
                },
            ) {
                Ok(attachment) => WsAction::Attach {
                    session_id,
                    attachment,
                },
                Err(error) => error_action(error),
            },
            ClientRequest::Detach { session_id } => WsAction::Detach(session_id),
            ClientRequest::Resize {
                session_id,
                cols,
                rows,
            } => match self.sessions.legacy_resize(
                session_id,
                connection.viewers.get(&session_id).copied(),
                cols,
                rows,
                &connection.client_addr,
            ) {
                Ok(()) => match session_reply(&self.sessions, session_id) {
                    WsAction::Reply(message) => WsAction::Resize {
                        session_id,
                        message,
                    },
                    action => action,
                },
                Err(error) => error_action(error),
            },
            ClientRequest::ViewerState {
                session_id,
                cols,
                rows,
                active,
            } => match connection.viewers.get(&session_id) {
                Some(viewer) => {
                    match self
                        .sessions
                        .viewer_state(session_id, *viewer, cols, rows, active)
                    {
                        Ok(()) => WsAction::Confirm(session_id),
                        Err(error) => error_action(error),
                    }
                }
                None => error_action(format!("attach to session {session_id} first")),
            },
            ClientRequest::AnswerPrompt {
                session_id,
                event_id,
                option,
                text,
                submit,
            } => {
                let answered = match (option, text) {
                    (Some(option), None) => self.sessions.answer_prompt(
                        session_id,
                        event_id,
                        option,
                        &connection.source(),
                    ),
                    (None, Some(text)) => self.sessions.answer_line(
                        session_id,
                        event_id,
                        &text,
                        submit,
                        &connection.source(),
                    ),
                    // `validate` refused this before dispatch.
                    _ => return error_action("answer with exactly one of option and text"),
                };
                match answered {
                    Ok(()) => session_reply(&self.sessions, session_id),
                    Err(error) => WsAction::Reply(DaemonMessage::Error {
                        message: error.to_string(),
                        code: error.request_code(),
                    }),
                }
            }
            ClientRequest::Kill { session_id } => match self.sessions.kill(session_id) {
                Ok(()) => session_reply(&self.sessions, session_id),
                Err(error) => error_action(error),
            },
            ClientRequest::GetHistory { session_id, limit } => {
                match self.sessions.history(session_id, limit.min(1_000)) {
                    Ok(commands) => WsAction::Reply(DaemonMessage::History { commands }),
                    Err(error) => error_action(error),
                }
            }
            ClientRequest::GetChat { session_id } => match self.sessions.chat(session_id) {
                Ok((linked, entries)) => WsAction::Reply(DaemonMessage::Chat {
                    session_id,
                    linked,
                    from_start: true,
                    entries,
                }),
                Err(error) => error_action(error),
            },
            ClientRequest::GetEvents {
                session_id,
                after,
                limit,
            } => match self.sessions.events(session_id, after, limit.min(500)) {
                Ok(events) => WsAction::Reply(DaemonMessage::Events { events }),
                Err(error) => error_action(error),
            },
            ClientRequest::SearchCommands { query, limit } => {
                match self.sessions.search_commands(&query, limit.min(1_000)) {
                    Ok(commands) => WsAction::Reply(DaemonMessage::History { commands }),
                    Err(error) => error_action(error),
                }
            }
            ClientRequest::Complete {
                session_id,
                prefix,
                cwd,
                include_failed,
                limit,
            } => {
                let args = crate::complete::CompleteArgs {
                    session_id,
                    prefix: &prefix,
                    cwd: cwd.as_deref(),
                    include_failed,
                    limit,
                };
                match self
                    .completer
                    .answer(&self.sessions, &self.recipes.list(), &args)
                {
                    Ok(completions) => WsAction::Reply(DaemonMessage::Completions { completions }),
                    Err(error) => error_action(error),
                }
            }
            ClientRequest::SetGroup { session_id, group } => {
                match self.sessions.set_group(session_id, group) {
                    Ok(session) => WsAction::Reply(DaemonMessage::SessionUpdated { session }),
                    Err(error) => error_action(error),
                }
            }
            ClientRequest::DismissSession { session_id } => match self.sessions.dismiss(session_id)
            {
                Ok(session) => WsAction::Reply(DaemonMessage::SessionUpdated { session }),
                Err(error) => error_action(error),
            },
            ClientRequest::RestoreSession { session_id } => match self.sessions.restore(session_id)
            {
                Ok(session) => WsAction::Reply(DaemonMessage::SessionUpdated { session }),
                Err(error) => error_action(error),
            },
            ClientRequest::DeleteSession { session_id } => match self.sessions.delete(session_id) {
                Ok(session_ids) => WsAction::Reply(DaemonMessage::SessionsDeleted { session_ids }),
                Err(error) => error_action(error),
            },
            ClientRequest::RateFailure { command_id, right } => {
                match self.sessions.rate_failure(command_id, right) {
                    Ok(()) => WsAction::Reply(DaemonMessage::FailureRated { command_id }),
                    Err(error) => error_action(error),
                }
            }
            ClientRequest::SetOutputSearch {
                session_id,
                enabled,
            } => match self.sessions.set_output_search(session_id, enabled) {
                Ok(session) => WsAction::Reply(DaemonMessage::SessionUpdated { session }),
                Err(error) => error_action(error),
            },
            ClientRequest::Search {
                query,
                scopes,
                filters,
                limit,
            } => {
                let request = crate::search::SearchRequest {
                    query: &query,
                    scopes: &scopes,
                    filters,
                    limit,
                };
                match self.sessions.search(&self.recipes.list(), &request) {
                    Ok(hits) => WsAction::Reply(DaemonMessage::SearchResults { hits }),
                    Err(error) => error_action(error),
                }
            }
            ClientRequest::ListRecipes => WsAction::Reply(DaemonMessage::Recipes {
                recipes: self.recipes.list(),
            }),
            ClientRequest::RunRecipe {
                recipe_id,
                values,
                session_id,
            } => {
                let recipe = match self.recipes.get(&recipe_id) {
                    Ok(recipe) => recipe,
                    Err(error) => return error_action(error),
                };
                if recipe
                    .machine_id
                    .as_ref()
                    .is_some_and(|id| id != &self.machine.id)
                {
                    return error_action(format!(
                        "recipe '{}' is restricted to Machine '{}'",
                        recipe.id,
                        recipe.machine_id.as_ref().map_or("", |id| id.0.as_str())
                    ));
                }
                let rendered = match recipe.render(&values) {
                    Ok(rendered) => rendered,
                    Err(error) => return error_action(error),
                };
                if let Some(session_id) = session_id {
                    let mut bytes = rendered.into_bytes();
                    bytes.push(b'\r');
                    match self.sessions.write_input(session_id, &bytes, "recipe") {
                        Ok(()) => session_reply(&self.sessions, session_id),
                        Err(error) => error_action(error),
                    }
                } else {
                    let cwd = recipe.project.as_ref().map(Into::into);
                    match self
                        .sessions
                        .create_recipe(rendered, cwd, recipe.name.clone())
                        .await
                    {
                        Ok(session) => WsAction::Reply(DaemonMessage::SessionUpdated { session }),
                        Err(error) => error_action(error),
                    }
                }
            }
            ClientRequest::SaveRecipe { recipe } => match self.recipes.save(recipe) {
                Ok(()) => WsAction::Reply(DaemonMessage::Recipes {
                    recipes: self.recipes.list(),
                }),
                Err(error) => error_action(error),
            },
            request @ (ClientRequest::ListJobs
            | ClientRequest::AddJob { .. }
            | ClientRequest::CheckJobs
            | ClientRequest::StartJob { .. }
            | ClientRequest::AcceptJob { .. }
            | ClientRequest::MoveJob { .. }
            | ClientRequest::CancelJob { .. }
            | ClientRequest::RemoveJob { .. }
            | ClientRequest::ApproveJobList { .. }
            | ClientRequest::EndJobList
            | ClientRequest::SetHandsOff { .. }
            | ClientRequest::PauseJob { .. }
            | ClientRequest::ResumeJob { .. }
            | ClientRequest::AnswerJob { .. }
            | ClientRequest::TakeMachine
            | ClientRequest::GiveBackMachine
            | ClientRequest::AnswerMachineUse { .. }
            | ClientRequest::SetMachineUse { .. }
            | ClientRequest::SetJobMessages { .. }) => match &self.jobs {
                Some(jobs) => match jobs.answer(request, &connection.source()).await {
                    Ok((jobs, queue)) => WsAction::Reply(DaemonMessage::Jobs {
                        jobs,
                        queue: Some(queue),
                    }),
                    Err(error) => error_action(error),
                },
                None => error_action("Jobs are not available on this daemon"),
            },
            request @ (ClientRequest::GetLocalModel
            | ClientRequest::SetLocalModel { .. }
            | ClientRequest::TryLocalModel { .. }
            | ClientRequest::TestLocalModel { .. }) => {
                let thinking = self.sessions.thinking();
                let by = connection.source();
                // Reads whole model files, which takes seconds.
                match tokio::task::spawn_blocking(move || thinking.answer(request, &by)).await {
                    Ok(Ok(local_model)) => {
                        WsAction::Reply(DaemonMessage::LocalModel { local_model })
                    }
                    Ok(Err(error)) => error_action(error),
                    Err(error) => error_action(error),
                }
            }
            ClientRequest::GetNotificationRules => match &self.notifications {
                Some(notifications) => WsAction::Reply(DaemonMessage::NotificationRules {
                    rules: notifications.rules(),
                    status: notifications.status(),
                }),
                None => error_action("notifications are not configured"),
            },
            ClientRequest::SetNotificationRule { session_id, rules } => match &self.notifications {
                Some(notifications) => match notifications.set_rule(session_id, rules) {
                    Ok(()) => WsAction::Reply(DaemonMessage::NotificationRules {
                        rules: notifications.rules(),
                        status: notifications.status(),
                    }),
                    Err(error) => error_action(error),
                },
                None => error_action("notifications are not configured"),
            },
            ClientRequest::GetMachineDetails => match &self.insights {
                Some(insights) => WsAction::Reply(DaemonMessage::MachineDetails {
                    details: insights
                        .details(self.link.as_ref().and_then(|link| link.status().ok())),
                }),
                None => error_action("Machine details are not available on this daemon"),
            },
            ClientRequest::GetMachineMetrics { range } => match &self.insights {
                Some(insights) => match insights.history(range, current_time()) {
                    Ok(points) => {
                        WsAction::Reply(DaemonMessage::MachineMetricsHistory { range, points })
                    }
                    Err(error) => error_action(error),
                },
                None => error_action("Machine metrics history is not available on this daemon"),
            },
            ClientRequest::GetNotificationJournal => match &self.notifications {
                Some(notifications) => WsAction::Reply(DaemonMessage::NotificationJournal {
                    entries: notifications.journal(),
                }),
                None => error_action("notifications are not configured"),
            },
        }
    }
}

/// Side effect requested by one valid or invalid WebSocket control message.
pub enum WsAction {
    /// Send one structured daemon reply.
    Reply(DaemonMessage),
    /// `VIEWER_STATE`: the viewer has its screen (the attachment
    /// acknowledgement of sized viewers, as `RESIZE` is of old ones); nothing
    /// to send.
    Confirm(SessionId),
    /// Send a screen snapshot and begin forwarding live output.
    Attach {
        /// Session being attached.
        session_id: SessionId,
        /// Snapshot and output subscription.
        attachment: Attachment,
    },
    /// Confirm a delivered attachment and send the resize response.
    Resize {
        /// Session whose snapshot the client acknowledged.
        session_id: SessionId,
        /// Updated Session response.
        message: DaemonMessage,
    },
    /// Stop forwarding one session to this client.
    Detach(SessionId),
}

/// What one WebSocket connection brings to a request (T3).
#[derive(Debug, Default)]
pub(crate) struct Connection {
    /// For the audit log.
    pub(crate) client_addr: String,
    /// The signed-in app on the other end, for the audit log (4.N).
    pub(crate) device: Option<crate::audit::AuditDevice>,
    /// The viewer this connection is, for each Session it is attached to.
    pub(crate) viewers: HashMap<SessionId, crate::session_manager::ViewerId>,
}

#[derive(Serialize)]
struct Health {
    ok: bool,
    version: u32,
}

#[derive(Clone)]
struct AuthorizedToken(String);

impl Connection {
    /// Where this connection's input comes from.
    pub(crate) fn source(&self) -> crate::audit::InputSource {
        crate::audit::InputSource {
            client_addr: self.client_addr.clone(),
            device: self.device.clone(),
        }
    }
}

/// The signed-in app behind `token`: its own device sign-in, or the device a
/// control names in headers beside its link credential. Anyone else's
/// device headers are ignored.
fn input_device(
    state: &AppState,
    token: &str,
    headers: &axum::http::HeaderMap,
) -> Option<crate::audit::AuditDevice> {
    if let Ok(Some((id, name))) = state.auth.device_of(token) {
        return crate::audit::AuditDevice::new(&id, &name);
    }
    state
        .link
        .as_ref()
        .and_then(|link| link.verify_control_credential(token))?;
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
    crate::audit::AuditDevice::from_header_values(
        header(crate::audit::DEVICE_ID_HEADER),
        header(crate::audit::DEVICE_NAME_HEADER),
    )
}

/// Build the complete versioned HTTP and WebSocket router.
pub fn router(state: AppState) -> Router {
    let protected = Router::new()
        .route("/api/v1/machine", get(machine))
        .route("/api/v1/sessions", get(sessions))
        .route("/api/v1/sessions/{session_id}/output", get(output::output))
        .route("/api/v1/sessions/{session_id}/prompt", get(output::prompt))
        .route("/api/v1/ws", any(websocket))
        .route_layer(middleware::from_fn_with_state(state.clone(), authorize));

    let control = ControlRoutes::new(
        state.control.clone(),
        state.auth.clone(),
        state.behind_tailscale_serve,
        state.development,
    )
    .with_push(state.push.clone())
    .with_release(state.release.clone())
    .router();
    let origins = state.origins.clone();
    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/link/identity", get(link_identity))
        .route("/api/v1/pairing/proof/{request_id}", get(pairing_proof))
        .route("/api/v1/link/update", axum::routing::post(link_update))
        .route("/api/v1/link/move", axum::routing::post(link_move))
        .merge(auth_routes::routes())
        .merge(protected)
        .with_state(state)
        .merge(control)
        .layer(middleware::from_fn_with_state(
            origins,
            crate::origin::enforce,
        ))
}

/// The control asks this worker to update itself; only the control's
/// credential for this link is accepted.
async fn link_update(State(state): State<AppState>, request: Request) -> Response {
    let authorized = state.link.as_ref().is_some_and(|link| {
        auth_routes::bearer_from_headers(request.headers())
            .and_then(|bearer| link.verify_control_credential(bearer))
            .is_some()
    });
    if !authorized {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(updater) = state.worker_updater.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let body = match axum::body::to_bytes(request.into_body(), 4096).await {
        Ok(body) => body,
        Err(_) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
    };
    let Ok(update) = serde_json::from_slice::<protocol::worker_update::WorkerUpdateRequest>(&body)
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match updater.start(&update) {
        Ok(status) => (StatusCode::ACCEPTED, Json(status)).into_response(),
        Err((status, failure)) => (
            StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            Json(failure),
        )
            .into_response(),
    }
}

/// The current control hands this worker to another control (it is stepping
/// down). Only this link's control credential is accepted.
async fn link_move(State(state): State<AppState>, request: Request) -> Response {
    let Some(link) = state.link.clone() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let authorized = auth_routes::bearer_from_headers(request.headers())
        .and_then(|bearer| link.verify_control_credential(bearer))
        .is_some();
    if !authorized {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let body = match axum::body::to_bytes(request.into_body(), 4096).await {
        Ok(body) => body,
        Err(_) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
    };
    let Ok(target) = serde_json::from_slice::<protocol::pairing::LinkMoveRequest>(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match link.begin_move(target) {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(message) => (StatusCode::BAD_REQUEST, message).into_response(),
    }
}

/// Approval pairing callback: proof that this worker made the open request.
async fn pairing_proof(
    State(state): State<AppState>,
    axum::extract::Path(request_id): axum::extract::Path<String>,
) -> Response {
    match state
        .link
        .as_ref()
        .and_then(|link| link.pairing_proof(&request_id))
    {
        Some(proof) => Json(proof).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The control proves its link: its bearer must hash to the stored value.
async fn link_identity(State(state): State<AppState>, request: Request) -> Response {
    let identity = state.link.as_ref().and_then(|link| {
        auth_routes::bearer_from_headers(request.headers())
            .and_then(|bearer| link.verify_control_credential(bearer))
    });
    match identity {
        Some(identity) => Json(identity).into_response(),
        None => StatusCode::UNAUTHORIZED.into_response(),
    }
}

async fn health() -> Json<Health> {
    Json(Health {
        ok: true,
        version: PROTOCOL_VERSION,
    })
}

async fn machine(State(state): State<AppState>) -> Json<Envelope<DaemonMessage>> {
    Json(Envelope::new(DaemonMessage::Machine {
        machine: state.machine,
    }))
}

async fn sessions(State(state): State<AppState>) -> Json<Envelope<DaemonMessage>> {
    let message = match state.sessions.list() {
        Ok(sessions) => DaemonMessage::Sessions { sessions },
        Err(error) => DaemonMessage::Error {
            message: error.to_string(),
            code: None,
        },
    };
    Json(Envelope::new(message))
}

async fn authorize(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let credential = auth_routes::credential_from_headers(request.headers(), state.development);
    let query_token = (state.development && request.uri().path() == "/api/v1/ws")
        .then(|| request.uri().query())
        .flatten()
        .and_then(token_from_query);
    let supplied = credential.or_else(|| query_token.map(str::to_string));
    match supplied.as_deref() {
        Some(token) if api_token_authorized(&state, token) => {
            if let Some(token) = supplied {
                request.extensions_mut().insert(AuthorizedToken(token));
            }
            Ok(next.run(request).await)
        }
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}

fn api_token_authorized(state: &AppState, token: &str) -> bool {
    match state.auth.authorize(token) {
        Ok(Some(_)) => true,
        Ok(None) => state
            .link
            .as_ref()
            .and_then(|link| link.verify_control_credential(token))
            .is_some(),
        Err(error) => {
            tracing::error!(%error, "authentication state failed");
            false
        }
    }
}

fn token_from_query(query: &str) -> Option<&str> {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("token="))
}

async fn websocket(
    upgrade: WebSocketUpgrade,
    State(state): State<AppState>,
    ConnectInfo(address): ConnectInfo<SocketAddr>,
    Extension(token): Extension<AuthorizedToken>,
    headers: axum::http::HeaderMap,
) -> Response {
    let source = crate::audit::InputSource {
        client_addr: address.to_string(),
        device: input_device(&state, &token.0, &headers),
    };
    upgrade
        .on_upgrade(move |socket| handle_socket(socket, state, source, token.0))
        .into_response()
}

async fn handle_socket(
    mut socket: WebSocket,
    state: AppState,
    source: crate::audit::InputSource,
    token: String,
) {
    let client_addr = source.client_addr.clone();
    let (output_tx, mut output_rx) = mpsc::channel::<AttachedOutput>(256);
    let mut attachments: HashMap<SessionId, AttachedForwarder> = HashMap::new();
    let mut observations = state.sessions.observe();

    loop {
        tokio::select! {
            observed = observations.recv() => {
                match observed {
                    Ok(message) => {
                        if !connection_authorized(&state, &token) {
                            close_expired(&mut socket).await;
                            break;
                        }
                        if !send_daemon_message(&mut socket, message).await {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                        tracing::warn!(%client_addr, skipped, "observation client lagged");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        observations = state.sessions.observe();
                    }
                }
            }
            incoming = socket.recv() => {
                if !connection_authorized(&state, &token) {
                    close_expired(&mut socket).await;
                    break;
                }
                let Some(incoming) = incoming else { break; };
                let message = match incoming {
                    Ok(message) => message,
                    Err(error) => {
                        tracing::debug!(%client_addr, %error, "websocket client disconnected");
                        break;
                    }
                };
                if !handle_client_message(
                    &mut socket,
                    &state,
                    &source,
                    &output_tx,
                    &mut attachments,
                    message,
                ).await {
                    break;
                }
            }
            outgoing = output_rx.recv() => {
                if !connection_authorized(&state, &token) {
                    close_expired(&mut socket).await;
                    break;
                }
                let Some(frame) = outgoing else { break; };
                let sent = match frame {
                    AttachedOutput::Binary(bytes) => socket.send(Message::Binary(bytes.into())).await.is_ok(),
                    AttachedOutput::Structured(message) => send_daemon_message(&mut socket, *message).await,
                };
                if !sent {
                    break;
                }
            }
        }
    }

    for (_, attachment) in attachments {
        attachment.task.abort();
    }
}

async fn close_expired(socket: &mut WebSocket) {
    let _ = socket
        .send(Message::Close(Some(CloseFrame {
            code: 4_001,
            reason: "browser session expired".into(),
        })))
        .await;
}

fn connection_authorized(state: &AppState, token: &str) -> bool {
    api_token_authorized(state, token)
}

async fn handle_client_message(
    socket: &mut WebSocket,
    state: &AppState,
    source: &crate::audit::InputSource,
    output_tx: &mpsc::Sender<AttachedOutput>,
    attachments: &mut HashMap<SessionId, AttachedForwarder>,
    message: Message,
) -> bool {
    match message {
        Message::Text(text) => {
            let connection = Connection {
                client_addr: source.client_addr.clone(),
                device: source.device.clone(),
                viewers: attachments
                    .iter()
                    .filter_map(|(session, attached)| Some((*session, attached.viewer?)))
                    .collect(),
            };
            let action = state.dispatch_on(text.as_str(), &connection).await;
            apply_action(socket, output_tx, attachments, action).await
        }
        Message::Binary(frame) => {
            let result = decode_terminal_frame(&frame)
                .map_err(|error| error.to_string())
                .and_then(|(session_id, bytes)| {
                    if let Some(viewer) = attachments.get(&session_id).and_then(|a| a.viewer) {
                        // An observer may not type; typing makes a viewer the
                        // one that sets the size (T3).
                        if !state
                            .sessions
                            .viewer_may_type(session_id, viewer)
                            .map_err(|error| error.to_string())?
                        {
                            return Err("this viewer only observes".to_string());
                        }
                        state
                            .sessions
                            .viewer_input(session_id, viewer)
                            .map_err(|error| error.to_string())?;
                    }
                    state
                        .sessions
                        .write_input_from(session_id, bytes, source)
                        .map_err(|error| error.to_string())
                });
            if let Err(message) = result {
                return send_daemon_message(
                    socket,
                    DaemonMessage::Error {
                        message,
                        code: None,
                    },
                )
                .await;
            }
            true
        }
        Message::Ping(bytes) => socket.send(Message::Pong(bytes)).await.is_ok(),
        Message::Close(_) => false,
        Message::Pong(_) => true,
    }
}

async fn apply_action(
    socket: &mut WebSocket,
    output_tx: &mpsc::Sender<AttachedOutput>,
    attachments: &mut HashMap<SessionId, AttachedForwarder>,
    action: WsAction,
) -> bool {
    match action {
        WsAction::Reply(message) => send_daemon_message(socket, message).await,
        WsAction::Confirm(session_id) => {
            if let Some(attachment) = attachments.get(&session_id) {
                attachment
                    .confirmation
                    .store(true, std::sync::atomic::Ordering::SeqCst);
            }
            true
        }
        WsAction::Resize {
            session_id,
            message,
        } => {
            if let Some(attachment) = attachments.get(&session_id) {
                attachment
                    .confirmation
                    .store(true, std::sync::atomic::Ordering::SeqCst);
            }
            send_daemon_message(socket, message).await
        }
        WsAction::Attach {
            session_id,
            attachment,
        } => {
            // A sized viewer learns the Session's size before its screen.
            if let Some(viewer) = attachment.viewer.as_ref().filter(|viewer| viewer.sized) {
                if !send_daemon_message(socket, viewer.size_message(session_id)).await {
                    return false;
                }
            }
            if socket
                .send(Message::Binary(
                    encode_terminal_frame(session_id, &attachment.screen).into(),
                ))
                .await
                .is_err()
            {
                return false;
            }
            if let Some(previous) = attachments.remove(&session_id) {
                previous.task.abort();
            }
            let confirmation = attachment.confirmation.clone();
            let viewer = attachment.viewer.as_ref().map(|viewer| viewer.id);
            let task = attach::spawn_forwarder(session_id, attachment, output_tx.clone());
            attachments.insert(
                session_id,
                AttachedForwarder {
                    task,
                    confirmation,
                    viewer,
                },
            );
            true
        }
        WsAction::Detach(session_id) => {
            if let Some(task) = attachments.remove(&session_id) {
                task.task.abort();
            }
            true
        }
    }
}

struct AttachedForwarder {
    task: JoinHandle<()>,
    confirmation: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The viewer this attachment is (T3).
    viewer: Option<crate::session_manager::ViewerId>,
}

async fn send_daemon_message(socket: &mut WebSocket, message: DaemonMessage) -> bool {
    let text = match Envelope::new(message).encode() {
        Ok(text) => text,
        Err(error) => {
            tracing::error!(%error, "failed to encode daemon message");
            return false;
        }
    };
    socket.send(Message::Text(text.into())).await.is_ok()
}

fn session_reply(sessions: &SessionManager, session_id: SessionId) -> WsAction {
    match sessions.session(session_id) {
        Ok(session) => WsAction::Reply(DaemonMessage::SessionUpdated { session }),
        Err(error) => error_action(error),
    }
}

fn error_action(error: impl std::fmt::Display) -> WsAction {
    WsAction::Reply(DaemonMessage::Error {
        message: error.to_string(),
        code: None,
    })
}

fn current_time() -> protocol::Timestamp {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    protocol::Timestamp(i64::try_from(millis).unwrap_or(i64::MAX))
}
