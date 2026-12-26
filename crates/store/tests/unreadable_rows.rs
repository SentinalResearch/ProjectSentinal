//! T0.12: one stored row this build cannot read (written by a newer release,
//! before a rollback) is skipped and logged; the query returns the rest.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use protocol::{
    Event, EventId, EventKind, Job, JobId, JobSpec, JobState, MachineId, Session, SessionId,
    SessionState, Timestamp,
};
use store::Store;

fn session(id: u64) -> Session {
    let mut session = Session::new(
        SessionId(id),
        MachineId("test-machine".into()),
        "/bin/sh",
        "/work",
        Timestamp(100),
    );
    session
        .transition(SessionState::Idle, Timestamp(101))
        .unwrap();
    session
}

fn database(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("sentinal-unreadable-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("sentinal.db")
}

#[test]
fn a_session_from_a_newer_release_is_skipped_not_fatal() {
    let path = database("sessions");
    let store = Store::open(&path).unwrap();
    store.insert_session(&session(1)).unwrap();
    store.insert_session(&session(2)).unwrap();
    // As a newer release would store it: a coding agent this build does not know.
    let raw = rusqlite::Connection::open(&path).unwrap();
    let json: String = raw
        .query_row("SELECT json FROM sessions WHERE id=2", [], |row| row.get(0))
        .unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["coding_agent"] = serde_json::json!({ "agent": "FUTURE_AGENT" });
    raw.execute(
        "UPDATE sessions SET json=?1 WHERE id=2",
        [value.to_string()],
    )
    .unwrap();

    let ids: Vec<u64> = store.sessions().unwrap().iter().map(|s| s.id.0).collect();
    assert_eq!(ids, vec![1]);
    let live: Vec<u64> = store
        .live_sessions()
        .unwrap()
        .iter()
        .map(|s| s.id.0)
        .collect();
    assert_eq!(live, vec![1]);
    assert!(store.interrupt_orphaned_sessions(Timestamp(200)).is_ok());
}

#[test]
fn an_event_kind_from_a_newer_release_is_skipped_not_fatal() {
    let path = database("events");
    let store = Store::open(&path).unwrap();
    store.insert_session(&session(1)).unwrap();
    for id in 1..=3 {
        store
            .insert_event(&Event {
                id: EventId(id),
                session_id: SessionId(1),
                command_id: None,
                at: Timestamp(300 + id as i64),
                kind: EventKind::WarningDetected {
                    message: format!("warning {id}"),
                },
            })
            .unwrap();
    }
    let raw = rusqlite::Connection::open(&path).unwrap();
    raw.execute(
        "UPDATE events SET kind_json='{\"type\":\"FUTURE_EVENT\",\"x\":1}' WHERE id=2",
        [],
    )
    .unwrap();

    let ids: Vec<u64> = store
        .events(Some(SessionId(1)), None, 10)
        .unwrap()
        .iter()
        .map(|event| event.id.0)
        .collect();
    assert_eq!(ids, vec![1, 3]);
}

// X15: after a rollback from a newer release, every stored value that release
// may have written is read as unknown or skipped; no query fails because of it.

fn raw(path: &std::path::Path) -> rusqlite::Connection {
    rusqlite::Connection::open(path).unwrap()
}

#[test]
fn a_command_class_from_a_newer_release_reads_as_no_class() {
    let path = database("command-class");
    let store = Store::open(&path).unwrap();
    store.insert_session(&session(1)).unwrap();
    store
        .insert_command(&protocol::Command::start(
            protocol::CommandId(1),
            SessionId(1),
            MachineId("test-machine".into()),
            "make train",
            "/work",
            Timestamp(300),
        ))
        .unwrap();
    raw(&path)
        .execute("UPDATE commands SET class='\"FUTURE_CLASS\"'", [])
        .unwrap();
    let commands = store.search_commands("make", 10).unwrap();
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].class, None);
}

#[test]
fn a_machine_with_a_newer_capability_or_os_is_still_listed() {
    use protocol::link::{MachineCapability, MachineRole};
    use store::registry::{RegistryRow, RegistryState};
    let path = database("registry");
    let store = Store::open(&path).unwrap();
    store
        .upsert_control_machine(&RegistryRow {
            machine_id: MachineId("01J9Y0CTRL0000000000000000".into()),
            display_name: "Desk".into(),
            role: MachineRole::Control,
            os: Some(protocol::Os::Linux),
            daemon_version: None,
            capabilities: vec![MachineCapability::Sessions],
            endpoint: None,
            state: RegistryState::Active,
            paired_at: Timestamp(10),
            last_seen: None,
            last_sequence: 0,
        })
        .unwrap();
    raw(&path)
        .execute(
            "UPDATE registry_machines SET os='\"FUTURE_OS\"',
             capabilities_json='[\"SESSIONS\",\"FUTURE_CAPABILITY\"]'",
            [],
        )
        .unwrap();
    let machines = store.registry_machines().unwrap();
    assert_eq!(machines.len(), 1);
    assert_eq!(machines[0].os, None);
    assert_eq!(machines[0].capabilities, vec![MachineCapability::Sessions]);
}

#[test]
fn the_control_read_model_skips_rows_from_a_newer_release() {
    let path = database("read-model");
    let store = Store::open(&path).unwrap();
    let machine = MachineId("worker".into());
    let good =
        serde_json::to_string(&protocol::ProjectedSession::from_session(&session(1))).unwrap();
    let mut future: serde_json::Value = serde_json::from_str(&good).unwrap();
    future["id"] = serde_json::json!(2);
    future["state"] = serde_json::json!("FUTURE_STATE");
    let db = raw(&path);
    for (id, json) in [(1, good), (2, future.to_string())] {
        db.execute(
            "INSERT INTO control_projection_sessions(machine_id,session_id,session_json,updated_at)
             VALUES ('worker',?1,?2,1)",
            rusqlite::params![id, json],
        )
        .unwrap();
    }
    db.execute(
        "INSERT INTO control_projection_events(machine_id,event_id,session_id,at,event_json)
         VALUES ('worker',1,1,1,'{\"category\":\"FUTURE\"}')",
        [],
    )
    .unwrap();
    let sessions = store.projected_sessions(&machine, 10).unwrap();
    assert_eq!(sessions.iter().map(|s| s.id.0).collect::<Vec<_>>(), vec![1]);
    assert!(store.projected_events(&machine, 10).unwrap().is_empty());
}

#[test]
fn an_outbox_change_from_a_newer_release_asks_for_a_snapshot() {
    use protocol::{ProjectedSession, ProjectionChange};
    let path = database("outbox");
    let store = Store::open(&path).unwrap();
    let machine = MachineId("worker".into());
    for id in 1..=2 {
        store
            .record_projection_change(
                &machine,
                "pe_1",
                &ProjectionChange::SessionUpsert {
                    cursor: id,
                    session: ProjectedSession::from_session(&session(id)),
                },
                Timestamp(1),
                store::ProjectionOutboxLimits::default(),
            )
            .unwrap();
    }
    let db = raw(&path);
    db.execute(
        "UPDATE projection_outbox SET change_json='{\"type\":\"FUTURE_CHANGE\",\"cursor\":2}' WHERE cursor=2",
        [],
    )
    .unwrap();
    db.execute(
        "UPDATE worker_projection_records SET change_json='{\"type\":\"FUTURE_CHANGE\",\"cursor\":2}'
         WHERE record_key='session:2'",
        [],
    )
    .unwrap();

    assert!(store
        .projection_changes_after(&machine, "pe_1", 0, 10)
        .unwrap()
        .is_empty());
    assert!(
        store
            .projection_sync_report(&machine, "pe_1")
            .unwrap()
            .snapshot_required
    );
    let snapshot = store.worker_projection_snapshot(&machine, "pe_1").unwrap();
    assert_eq!(
        snapshot.len(),
        1,
        "the snapshot carries what this build can read"
    );
}

#[test]
fn a_push_delivery_from_a_newer_release_fails_instead_of_blocking_the_queue() {
    use protocol::{
        EventId, NotificationFacts, NotificationIntent, NotificationIntentBatch,
        PushSubscriptionKeys, PushSubscriptionRequest, Resource,
    };
    let path = database("push");
    let store = Store::open(&path).unwrap();
    store
        .upsert_push_subscription(
            "ps_one",
            "hash-one",
            &PushSubscriptionRequest {
                device_label: "Phone".into(),
                endpoint: "https://push.example.invalid/a".into(),
                expiration_time: None,
                keys: PushSubscriptionKeys {
                    p256dh: "BBO8P4XQnN8nJzC5xwLZW7SkHV4gTBS3H3Yc4XAv9kvfnK_wvVdLR0HiMyPmVL7XdnO2jLB6zM7DczAELuKQzYU".into(),
                    auth: "AAECAwQFBgcICQoLDA0ODw".into(),
                },
            },
            Timestamp(1_000),
            16,
        )
        .unwrap();
    store
        .set_push_provider_mode(protocol::PushProviderMode::WebPush, Timestamp(1_000))
        .unwrap();
    let intent = |id: char, event: u64| NotificationIntent {
        intent_id: format!("ni_{}", id.to_string().repeat(64)),
        event_id: EventId(event),
        // Different Sessions, so the second is not folded into the first.
        session_id: SessionId(event),
        occurred_at: Timestamp(1_900),
        session_label: None,
        facts: NotificationFacts::ResourceHigh {
            resource: Resource::Gpu,
            percent: 96.0,
        },
    };
    store
        .accept_notification_intents(
            &NotificationIntentBatch {
                machine_id: MachineId("01J9Z3K8V6Q2T7M4X5C0RNB8DA".into()),
                sent_at: Timestamp(2_000),
                intents: vec![intent('a', 1), intent('b', 2)],
            },
            Timestamp(2_000),
            86_400_000,
            300_000,
        )
        .unwrap();
    raw(&path)
        .execute(
            "UPDATE control_notification_intents SET facts_json='{\"kind\":\"FUTURE\"}' WHERE event_id=1",
            [],
        )
        .unwrap();

    assert_eq!(store.push_delivery_history(10).unwrap().len(), 1);
    let due = store.due_push_deliveries(Timestamp(2_000), 32).unwrap();
    assert_eq!(
        due.iter().map(|d| d.intent.event_id.0).collect::<Vec<_>>(),
        vec![2]
    );
    let state: String = raw(&path)
        .query_row(
            "SELECT d.state FROM push_deliveries d
             JOIN control_notification_intents i ON i.id=d.control_intent_id WHERE i.event_id=1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(state, "PERMANENTLY_FAILED");
}

#[test]
fn a_job_from_a_newer_release_is_skipped_not_fatal() {
    let path = database("jobs");
    let store = Store::open(&path).unwrap();
    let job = |name: &str| Job {
        id: JobId(0),
        spec: JobSpec {
            name: name.into(),
            cwd: "/work".into(),
            command: "true".into(),
            inputs: Vec::new(),
            after: Vec::new(),
            gpu_memory_bytes: None,
            proof: None,
            retries: None,
            time_limit_ms: None,
        },
        state: JobState::Queued,
        reasons: Vec::new(),
        notes: Vec::new(),
        code: None,
        needs_accept: false,
        session_id: None,
        exit_code: None,
        added_at: Timestamp(1),
        started_at: None,
        ended_at: None,
        usual_ms: None,
        fingerprint: None,
        runs: Vec::new(),
        list_id: None,
        retry_at: None,
        stopping_at: None,
    };
    for name in ["a", "b", "c"] {
        store.insert_job(&job(name)).unwrap();
    }
    // As a newer release would store it: a state this build does not know.
    let raw = rusqlite::Connection::open(&path).unwrap();
    raw.execute(
        "UPDATE jobs SET state='FUTURE', json=json_set(json, '$.state', 'FUTURE') WHERE id=2",
        [],
    )
    .unwrap();

    let names = |store: &Store| -> Vec<String> {
        let jobs = store.jobs().unwrap();
        jobs.into_iter().map(|job| job.spec.name).collect()
    };
    assert_eq!(names(&store), ["a", "c"]);
    store.order_jobs(&[JobId(3), JobId(1)]).unwrap();
    assert_eq!(names(&store), ["c", "a"]);
    // It is still there for the newer release.
    let kept: i64 = raw
        .query_row("SELECT count(*) FROM jobs", [], |row| row.get(0))
        .unwrap();
    assert_eq!(kept, 3);
}
