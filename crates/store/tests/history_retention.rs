//! X16: history past the age limit is deleted; running Sessions, recent
//! history and notifications still waiting to be delivered are kept.

#![allow(clippy::unwrap_used)]

use protocol::{
    Command, CommandId, Event, EventId, EventKind, MachineId, NotificationDeliveryState,
    NotificationFacts, NotificationIntent, NotificationIntentBatch, PushSubscriptionKeys,
    PushSubscriptionRequest, Resource, Session, SessionId, SessionState, Timestamp,
};
use store::{RawMetricSample, Store};

const DAY: i64 = 86_400_000;
const NOW: i64 = 1_800_000_000_000;
const CUTOFF: Timestamp = Timestamp(NOW - 90 * DAY);
const OLD: i64 = NOW - 100 * DAY;
const RECENT: i64 = NOW - DAY;

fn session(id: u64, state: SessionState, updated_at: i64) -> Session {
    let mut session = Session::new(
        SessionId(id),
        MachineId("m".into()),
        "/bin/sh",
        "/work",
        Timestamp(OLD),
    );
    session.state = state;
    session.updated_at = Timestamp(updated_at);
    session
}

/// A Session with `events` warning Events, one Command and one metric sample.
fn seed(store: &Store, id: u64, state: SessionState, updated_at: i64, events: u64) {
    store
        .insert_session(&session(id, state, updated_at))
        .unwrap();
    store
        .insert_command(&Command::start(
            CommandId(id * 100_000),
            SessionId(id),
            MachineId("m".into()),
            format!("train-{id}"),
            "/work",
            Timestamp(OLD),
        ))
        .unwrap();
    for n in 0..events {
        store
            .insert_event(&Event {
                id: EventId(id * 100_000 + n),
                session_id: SessionId(id),
                command_id: None,
                at: Timestamp(OLD),
                kind: EventKind::WarningDetected {
                    message: format!("warning {n}"),
                },
            })
            .unwrap();
    }
    store
        .insert_raw_metric(&RawMetricSample {
            session_id: Some(SessionId(id)),
            at: Timestamp(OLD),
            cpu_percent: 10.0,
            ram_used_bytes: 1,
            ram_total_bytes: 2,
            gpu_percent: None,
            vram_used_bytes: None,
            vram_total_bytes: None,
        })
        .unwrap();
}

#[test]
fn old_finished_history_goes_and_everything_else_stays() {
    let store = Store::open_in_memory().unwrap();
    // More Events than one batch, as a Session printing warnings makes.
    seed(&store, 1, SessionState::Completed, OLD, 4_500);
    seed(&store, 2, SessionState::Failed, RECENT, 3);
    seed(&store, 3, SessionState::Running, OLD, 3);
    store.downsample_metrics(Timestamp(NOW)).unwrap();
    let minutes_before = store.minute_metrics().unwrap().len();
    assert_eq!(minutes_before, 3);

    let report = store.prune_history(CUTOFF).unwrap();
    assert_eq!(report.sessions, 1);
    assert_eq!(report.events, 4_500);
    assert_eq!(report.commands, 1);

    // The old finished Session keeps its row but none of its history.
    assert!(store.session(SessionId(1)).unwrap().is_some());
    assert!(store
        .events(Some(SessionId(1)), None, 10)
        .unwrap()
        .is_empty());
    assert!(store.search_commands("train-1", 10).unwrap().is_empty());
    // A recently finished one and a running one keep theirs.
    assert_eq!(store.events(Some(SessionId(2)), None, 10).unwrap().len(), 3);
    assert_eq!(store.events(Some(SessionId(3)), None, 10).unwrap().len(), 3);
    assert_eq!(store.search_commands("train-3", 10).unwrap().len(), 1);
    // Minute metrics older than the limit go, whatever their Session.
    assert!(store.minute_metrics().unwrap().is_empty());
    assert_eq!(
        report.metric_minutes, 2,
        "Session 1's went with its history"
    );

    // Deleted IDs are never handed out again, and a second pass finds nothing.
    assert_eq!(store.next_event_id().unwrap(), 300_003);
    assert!(store.prune_history(CUTOFF).unwrap().is_empty());
}

#[test]
fn a_finished_session_newer_than_the_limit_is_untouched() {
    let store = Store::open_in_memory().unwrap();
    seed(&store, 1, SessionState::Interrupted, CUTOFF.0 + 1, 2);
    assert!(store.prune_history(CUTOFF).unwrap().is_empty());
    assert_eq!(store.events(Some(SessionId(1)), None, 10).unwrap().len(), 2);
}

fn intent(id: char, event: u64, at: i64) -> NotificationIntent {
    NotificationIntent {
        intent_id: format!("ni_{}", id.to_string().repeat(64)),
        event_id: EventId(event),
        session_id: SessionId(7),
        occurred_at: Timestamp(at),
        session_label: None,
        facts: NotificationFacts::ResourceHigh {
            resource: Resource::Gpu,
            percent: 96.0,
        },
    }
}

#[test]
fn old_control_notifications_go_unless_still_waiting_to_be_delivered() {
    let store = Store::open_in_memory().unwrap();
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
            Timestamp(OLD),
            16,
        )
        .unwrap();
    store
        .set_push_provider_mode(protocol::PushProviderMode::WebPush, Timestamp(OLD))
        .unwrap();
    let accept = |intent: NotificationIntent, at: i64| {
        let batch = NotificationIntentBatch {
            machine_id: MachineId("01J9Z3K8V6Q2T7M4X5C0RNB8DA".into()),
            sent_at: Timestamp(at),
            intents: vec![intent],
        };
        store
            .accept_notification_intents(&batch, Timestamp(at), 7 * DAY, 300_000)
            .unwrap();
    };
    // Old and delivered; old and still queued; recent and delivered.
    accept(intent('a', 1, OLD), OLD);
    accept(intent('b', 2, OLD + 600_000), OLD + 600_000);
    accept(intent('c', 3, RECENT), RECENT);
    let deliveries = store.push_delivery_history(10).unwrap();
    assert_eq!(deliveries.len(), 3);
    for delivery in &deliveries {
        if delivery.intent.event_id != EventId(2) {
            store
                .update_push_delivery(
                    delivery.id,
                    NotificationDeliveryState::Delivered,
                    1,
                    None,
                    None,
                    None,
                    "ps_one",
                    delivery.intent.occurred_at,
                )
                .unwrap();
        }
    }

    let report = store.prune_history(CUTOFF).unwrap();
    assert_eq!(report.notification_intents, 1);
    let mut left: Vec<u64> = store
        .push_delivery_history(10)
        .unwrap()
        .iter()
        .map(|delivery| delivery.intent.event_id.0)
        .collect();
    left.sort();
    assert_eq!(
        left,
        vec![2, 3],
        "the queued one waits; the recent one stays"
    );
}
