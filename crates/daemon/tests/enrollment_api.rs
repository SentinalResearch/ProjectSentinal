//! Enrollment routes on the full daemon router: owner-only pairing, origins,
//! password interplay, Tailscale Serve identity, and the worker identity route.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use axum::{
    body::{to_bytes, Body},
    extract::connect_info::MockConnectInfo,
    http::{HeaderMap, Request, StatusCode},
    Router,
};
use daemon::{
    api::{router, AppState},
    audit::AuditLog,
    auth::AuthManager,
    control::{ControlService, ControlSettings},
    origin::OriginPolicy,
    pty::FakePty,
    session_manager::{SessionManager, SessionManagerConfig},
};
use protocol::{
    link::{PairingCode, PairingCodeState, PairingCodeStatus, RegistryMachines},
    Machine, MachineId, MachineStatus, Os, Timestamp,
};
use serde_json::{json, Value};
use std::{
    fs,
    net::SocketAddr,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};
use store::Store;
use tower::ServiceExt;

const TOKEN: &str = "machine-token-for-tests";
const PASSWORD: &str = "a-long-owner-password";
const ORIGIN: &str = "https://sentinal-control.example.ts.net";

static NEXT: AtomicU64 = AtomicU64::new(1);

struct Daemon {
    app: Router,
    dir: PathBuf,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn daemon(control: bool, behind_serve: bool, peer: &str) -> Daemon {
    daemon_with_read_model(control, behind_serve, peer, true)
}

fn daemon_with_read_model(
    control: bool,
    behind_serve: bool,
    peer: &str,
    read_model_enabled: bool,
) -> Daemon {
    let dir = std::env::temp_dir().join(format!(
        "sentinal-enroll-api-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    let store = Arc::new(Store::open_in_memory().unwrap());
    let sessions = SessionManager::with_store(
        Arc::new(FakePty::new()),
        SessionManagerConfig {
            machine_id: MachineId("01J9Y0CTRL0000000000000000".into()),
            data_dir: dir.clone(),
            scrollback_lines: 10,
            clock: Arc::new(|| Timestamp(1)),
        },
        AuditLog::new(&dir),
        store.clone(),
    )
    .unwrap();
    let control = control.then(|| {
        ControlService::open(
            store,
            ControlSettings {
                public_url: ORIGIN.into(),
                heartbeat_interval_ms: 30_000,
                development: false,
                machine_id: MachineId("01J9Y0CTRL0000000000000000".into()),
                display_name: "Control".into(),
                discovery_name: None,
                package_dir: None,
                os: Os::Macos,
                daemon_version: "0.0.1".into(),
                secrets_file: dir.join("machine-credentials.json"),
                audit_dir: dir.clone(),
                read_model_enabled,
            },
            Arc::new(|| Timestamp(1_790_900_000_000)),
        )
        .unwrap()
    });
    let machine = Machine {
        id: MachineId("01J9Y0CTRL0000000000000000".into()),
        name: "control".into(),
        os: Os::Macos,
        cpu: "c".into(),
        cpu_cores: 1,
        ram_bytes: 1,
        gpus: vec![],
        status: MachineStatus::Online,
        last_seen: Timestamp(1),
        role: None,
    };
    let auth = AuthManager::load(&dir.join("auth.json"), TOKEN.into()).unwrap();
    let state = AppState::new(sessions, machine, auth)
        .with_origins(OriginPolicy::new(&[ORIGIN.to_string()], false).unwrap())
        .with_control(control)
        .with_tailscale_serve(behind_serve);
    let peer: SocketAddr = peer.parse().unwrap();
    Daemon {
        app: router(state).layer(MockConnectInfo(peer)),
        dir,
    }
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Daemon {
    async fn send(
        &self,
        method: &str,
        path: &str,
        bearer: Option<&str>,
        headers: &[(&str, &str)],
        body: Option<Value>,
    ) -> Reply {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(bearer) = bearer {
            request = request.header("authorization", format!("Bearer {bearer}"));
        }
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = match body {
            Some(body) => request
                .header("content-type", "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        }
        .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        Reply {
            status,
            headers,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn owner_session(&self) -> String {
        let setup = self
            .send(
                "POST",
                "/api/v1/auth/setup",
                Some(TOKEN),
                &[],
                Some(json!({ "password": PASSWORD })),
            )
            .await;
        assert_eq!(setup.status, StatusCode::OK);
        setup.body["token"].as_str().unwrap().to_string()
    }
}

#[tokio::test]
async fn pairing_codes_need_an_owner_browser_session_not_the_machine_token() {
    let d = daemon(true, false, "100.64.0.2:5000");
    assert_eq!(
        d.send("POST", "/api/v1/pairing/codes", None, &[], None)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    let session = d.owner_session().await;
    let with_token = d
        .send("POST", "/api/v1/pairing/codes", Some(TOKEN), &[], None)
        .await;
    assert_eq!(with_token.status, StatusCode::FORBIDDEN);

    let created = d
        .send("POST", "/api/v1/pairing/codes", Some(&session), &[], None)
        .await;

    assert_eq!(created.status, StatusCode::OK);
    let code: PairingCode = serde_json::from_value(created.body).unwrap();
    assert!(!code.connect_command.contains(code.code.expose()));
    let status = d
        .send(
            "GET",
            &format!("/api/v1/pairing/codes/{}", code.code_id),
            Some(&session),
            &[],
            None,
        )
        .await;
    let status: PairingCodeStatus = serde_json::from_value(status.body).unwrap();
    assert_eq!(status.state, PairingCodeState::Waiting);
    assert!(!serde_json::to_string(&status)
        .unwrap()
        .contains(code.code.expose()));
    let registry = d
        .send("GET", "/api/v1/machines", Some(&session), &[], None)
        .await;
    let registry: RegistryMachines = serde_json::from_value(registry.body).unwrap();
    assert_eq!(registry.machines.len(), 1, "the control registers itself");
}

#[tokio::test]
async fn control_projection_snapshot_is_one_bounded_owner_resource() {
    let d = daemon(true, false, "100.64.0.2:5000");
    assert_eq!(
        d.send("GET", "/api/v1/control/snapshot", None, &[], None)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        d.send("GET", "/api/v1/control/snapshot", Some(TOKEN), &[], None,)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let session = d.owner_session().await;
    let response = d
        .send("GET", "/api/v1/control/snapshot", Some(&session), &[], None)
        .await;
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(
        response.headers.get("cache-control").unwrap(),
        "no-store, private"
    );
    assert_eq!(
        response.headers.get("x-content-type-options").unwrap(),
        "nosniff"
    );
    let timing = response
        .headers
        .get("server-timing")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(
        timing.starts_with("auth;dur=") && timing.contains(", snapshot;dur="),
        "{timing}"
    );
    let registry = d
        .send("GET", "/api/v1/machines", Some(&session), &[], None)
        .await;
    let timing = registry
        .headers
        .get("server-timing")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(timing.contains("registry;dur="), "{timing}");
    let snapshot: protocol::ControlProjectionSnapshot =
        serde_json::from_value(response.body).unwrap();
    assert_eq!(snapshot.machines.len(), 1);
    assert_eq!(
        snapshot.machines[0].freshness,
        protocol::ProjectionFreshness::Stale
    );
    assert!(snapshot.machines[0].sessions.is_empty());
    assert!(!snapshot.machines[0].projection_available);
}

/// `sentinal login` (T4.2) signs in exactly as a browser does: the token from
/// `/api/v1/auth/login` reads every Machine's Sessions; the Machine token
/// never does.
#[tokio::test]
async fn the_owner_token_sentinal_login_gets_reads_the_control_snapshot() {
    let d = daemon(true, false, "100.64.0.2:5000");
    d.owner_session().await;
    let login = d
        .send(
            "POST",
            "/api/v1/auth/login",
            None,
            &[],
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(login.status, StatusCode::OK);
    let token = login.body["token"].as_str().unwrap().to_string();
    assert!(login.body["expires_at"].as_i64().is_some());
    let snapshot = d
        .send("GET", "/api/v1/control/snapshot", Some(&token), &[], None)
        .await;
    assert_eq!(snapshot.status, StatusCode::OK);
    let logout = d
        .send("POST", "/api/v1/auth/logout", Some(&token), &[], None)
        .await;
    assert!(logout.status.is_success());
    let after = d
        .send("GET", "/api/v1/control/snapshot", Some(&token), &[], None)
        .await;
    assert_eq!(after.status, StatusCode::UNAUTHORIZED, "logout ends it");
}

#[tokio::test]
async fn disabled_control_read_model_returns_fallback_status() {
    let d = daemon_with_read_model(true, false, "100.64.0.2:5000", false);
    let session = d.owner_session().await;
    let response = d
        .send("GET", "/api/v1/control/snapshot", Some(&session), &[], None)
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert_eq!(response.body["code"], "NOT_FOUND");
    assert_eq!(response.body["message"], "control read model is disabled");
}

#[tokio::test]
async fn a_daemon_without_the_control_role_answers_not_control() {
    let d = daemon(false, false, "100.64.0.2:5000");
    let session = d.owner_session().await;
    for (method, path) in [
        ("POST", "/api/v1/pairing/codes"),
        ("GET", "/api/v1/machines"),
        ("POST", "/api/v1/link/exchange"),
    ] {
        let body = (method == "POST" && path.contains("exchange")).then(|| json!({}));
        let reply = d.send(method, path, Some(&session), &[], body).await;
        if path.contains("exchange") {
            assert!(reply.status.is_client_error(), "{path}");
        } else {
            assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
            assert_eq!(reply.body["code"], "NOT_CONTROL");
        }
    }
}

#[tokio::test]
async fn origins_are_enforced_on_every_route_including_websocket_upgrades() {
    let d = daemon(true, false, "100.64.0.2:5000");
    let session = d.owner_session().await;
    let evil = [("origin", "https://sentinal-control.example.ts.net.evil.com")];
    for path in ["/api/v1/auth/status", "/api/v1/health", "/api/v1/machines"] {
        let reply = d.send("GET", path, Some(&session), &evil, None).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(reply.body["code"], "ORIGIN_REJECTED");
    }
    let upgrade = [
        ("origin", "null"),
        ("connection", "upgrade"),
        ("upgrade", "websocket"),
        ("sec-websocket-version", "13"),
        ("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ=="),
    ];
    let ws = d
        .send(
            "GET",
            &format!("/api/v1/ws?token={session}"),
            None,
            &upgrade,
            None,
        )
        .await;
    assert_eq!(ws.status, StatusCode::FORBIDDEN);
    let good = d
        .send(
            "GET",
            "/api/v1/machines",
            Some(&session),
            &[("origin", ORIGIN)],
            None,
        )
        .await;
    assert_eq!(good.status, StatusCode::OK);
}

#[tokio::test]
async fn only_the_owner_deletes_a_machine_and_never_the_control_itself() {
    let d = daemon(true, false, "100.64.0.2:5000");
    let session = d.owner_session().await;
    let list = d
        .send("GET", "/api/v1/machines", Some(&session), &[], None)
        .await;
    let control = list.body["machines"][0]["machine_id"].as_str().unwrap();
    let path = format!("/api/v1/machines/{control}/delete");

    let stranger = d.send("POST", &path, None, &[], None).await;
    assert_eq!(stranger.status, StatusCode::UNAUTHORIZED);
    let refused = d.send("POST", &path, Some(&session), &[], None).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    let unknown = d
        .send(
            "POST",
            "/api/v1/machines/01J9NOBODY0000000000000000/delete",
            Some(&session),
            &[],
            None,
        )
        .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn changing_the_owner_password_cancels_outstanding_codes() {
    let d = daemon(true, false, "100.64.0.2:5000");
    let session = d.owner_session().await;
    let created = d
        .send("POST", "/api/v1/pairing/codes", Some(&session), &[], None)
        .await;
    let code_id = created.body["code_id"].as_str().unwrap().to_string();

    let changed = d
        .send(
            "POST",
            "/api/v1/auth/password",
            Some(&session),
            &[],
            Some(json!({ "current_password": PASSWORD, "new_password": "another-long-password" })),
        )
        .await;
    assert_eq!(changed.status, StatusCode::OK);
    let fresh = changed.body["token"].as_str().unwrap();

    let status = d
        .send(
            "GET",
            &format!("/api/v1/pairing/codes/{code_id}"),
            Some(fresh),
            &[],
            None,
        )
        .await;
    assert_eq!(status.body["state"], "CANCELLED");
}

async fn fail_logins(d: &Daemon, user: &str, times: usize) {
    for _ in 0..times {
        d.send(
            "POST",
            "/api/v1/auth/login",
            None,
            &[("tailscale-user-login", user)],
            Some(json!({ "password": "wrong-password-xx" })),
        )
        .await;
    }
}

async fn login_status(d: &Daemon, user: &str) -> StatusCode {
    d.send(
        "POST",
        "/api/v1/auth/login",
        None,
        &[("tailscale-user-login", user)],
        Some(json!({ "password": PASSWORD })),
    )
    .await
    .status
}

#[tokio::test]
async fn behind_tailscale_serve_one_users_lockout_does_not_lock_out_another() {
    let d = daemon(false, true, "127.0.0.1:5000");
    d.owner_session().await;
    fail_logins(&d, "mallory@example.com", 5).await;

    assert_eq!(
        login_status(&d, "mallory@example.com").await,
        StatusCode::LOCKED
    );
    assert_eq!(login_status(&d, "owner@example.com").await, StatusCode::OK);
}

#[tokio::test]
async fn the_tailscale_header_is_ignored_unless_configured_and_from_loopback() {
    for (behind_serve, peer) in [(false, "127.0.0.1:5000"), (true, "100.64.0.9:5000")] {
        let d = daemon(false, behind_serve, peer);
        d.owner_session().await;
        fail_logins(&d, "mallory@example.com", 5).await;
        assert_eq!(
            login_status(&d, "owner@example.com").await,
            StatusCode::LOCKED,
            "spoofed header must not dodge the lockout ({behind_serve}, {peer})"
        );
    }
}

#[tokio::test]
async fn link_identity_requires_the_control_credential() {
    let d = daemon(false, false, "100.64.0.2:5000");
    let reply = d
        .send(
            "GET",
            "/api/v1/link/identity",
            Some(&"a".repeat(64)),
            &[],
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
}

impl Daemon {
    async fn send_text(&self, path: &str, bearer: &str, body: String) -> StatusCode {
        let request = Request::builder()
            .method("POST")
            .uri(path)
            .header("authorization", format!("Bearer {bearer}"))
            .header("content-type", "text/plain;charset=UTF-8")
            .body(Body::from(body))
            .unwrap();
        self.app.clone().oneshot(request).await.unwrap().status()
    }
}

const NOW: i64 = 1_790_900_000_000;

fn echo_sample(machine: &str) -> Value {
    json!({ "machine_id": machine, "metric": "TYPING_ECHO_MS", "at": NOW, "value": 12.5 })
}

#[tokio::test]
async fn browser_health_samples_need_the_owner_and_only_take_browser_metrics() {
    let d = daemon(true, false, "100.64.0.2:5000");
    let control = "01J9Y0CTRL0000000000000000";
    let path = "/api/v1/health/samples";
    let batch = json!({ "samples": [echo_sample(control)] });
    assert_eq!(
        d.send("POST", path, None, &[], Some(batch.clone()))
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        d.send("POST", path, Some(TOKEN), &[], Some(batch.clone()))
            .await
            .status,
        StatusCode::FORBIDDEN
    );

    let session = d.owner_session().await;
    let stored = d.send("POST", path, Some(&session), &[], Some(batch)).await;
    assert_eq!(stored.status, StatusCode::OK);
    assert_eq!(
        stored.body,
        json!({ "stored": 1, "dropped": 0, "unknown_machine": 0 })
    );

    // A daemon-only metric, an unknown metric, and a bad value refuse the whole batch.
    for sample in [
        json!({ "machine_id": control, "metric": "DAEMON_RSS_BYTES", "at": NOW, "value": 1.0 }),
        json!({ "machine_id": control, "metric": "KEYSTROKES", "at": NOW, "value": 1.0 }),
        json!({ "machine_id": control, "metric": "TYPING_ECHO_MS", "at": NOW, "value": -1.0 }),
        json!({ "machine_id": control, "metric": "TYPING_ECHO_MS", "at": NOW, "value": 1.0, "text": "ls" }),
    ] {
        let refused = d
            .send(
                "POST",
                path,
                Some(&session),
                &[],
                Some(json!({ "samples": [sample.clone()] })),
            )
            .await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{sample}");
    }

    // A Machine the owner does not have is left out and counted.
    let foreign =
        json!({ "samples": [echo_sample("01JUNKNOWN0000000000000000"), echo_sample(control)] });
    let mixed = d
        .send("POST", path, Some(&session), &[], Some(foreign))
        .await;
    assert_eq!(
        mixed.body,
        json!({ "stored": 1, "dropped": 0, "unknown_machine": 1 })
    );

    // sendBeacon's text/plain works; more than 64 KiB does not.
    let beacon = json!({ "samples": [echo_sample(control)] }).to_string();
    assert_eq!(d.send_text(path, &session, beacon).await, StatusCode::OK);
    let huge = format!(
        "{{\"samples\":[{}]}}",
        vec![echo_sample(control).to_string(); 700].join(",")
    );
    assert!(huge.len() > 64 * 1024);
    assert_eq!(
        d.send_text(path, &session, huge).await,
        StatusCode::PAYLOAD_TOO_LARGE
    );
}

#[tokio::test]
async fn the_health_summary_incidents_and_anonymous_report_are_owner_only() {
    let d = daemon(true, false, "100.64.0.2:5000");
    let control = "01J9Y0CTRL0000000000000000";
    for path in [
        "/api/v1/health/summary",
        "/api/v1/health/incidents",
        "/api/v1/health/report",
    ] {
        assert_eq!(
            d.send("GET", path, None, &[], None).await.status,
            StatusCode::UNAUTHORIZED,
            "{path}"
        );
    }
    let session = d.owner_session().await;
    let batch = json!({ "samples": [echo_sample(control), echo_sample(control)] });
    d.send(
        "POST",
        "/api/v1/health/samples",
        Some(&session),
        &[],
        Some(batch),
    )
    .await;

    let summary = d
        .send(
            "GET",
            "/api/v1/health/summary?range=1h",
            Some(&session),
            &[],
            None,
        )
        .await;
    assert_eq!(summary.status, StatusCode::OK);
    assert_eq!(
        summary.headers.get("cache-control").unwrap(),
        "no-store, private"
    );
    assert!(summary.headers.get("server-timing").is_some());
    let summary: protocol::health_report::HealthSummary =
        serde_json::from_value(summary.body).unwrap();
    assert_eq!(summary.machines[0].machine_id.0, control);
    assert!(!summary.machines[0].reports_health, "no daemon report yet");
    let echo = summary.machines[0]
        .stats
        .iter()
        .find(|stat| stat.metric == protocol::observability::HealthMetric::TypingEchoMs)
        .unwrap();
    assert_eq!(echo.stat.count, 2);
    assert_eq!(summary.machines[0].series[0].points.len(), 1);

    let incidents = d
        .send(
            "GET",
            "/api/v1/health/incidents?range=7d",
            Some(&session),
            &[],
            None,
        )
        .await;
    assert_eq!(incidents.body, json!({ "incidents": [] }));

    let report = d
        .send(
            "GET",
            "/api/v1/health/report?range=24h",
            Some(&session),
            &[],
            None,
        )
        .await;
    assert_eq!(report.status, StatusCode::OK);
    assert_eq!(
        report.headers.get("content-disposition").unwrap(),
        "attachment; filename=\"sentinal-health-24h.json\""
    );
    let text = report.body.to_string();
    assert!(text.contains("\"Machine 1\""));
    assert!(
        !text.contains(control),
        "an anonymous report has no Machine ID"
    );
    assert!(!text.contains("\"Control\""), "nor the display name");
    let named = d
        .send(
            "GET",
            "/api/v1/health/report?range=24h&names=real",
            Some(&session),
            &[],
            None,
        )
        .await;
    assert_eq!(named.body["machines"][0]["name"], "Control");
    assert_eq!(
        d.send(
            "GET",
            "/api/v1/health/summary?range=2y",
            Some(&session),
            &[],
            None
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
}
