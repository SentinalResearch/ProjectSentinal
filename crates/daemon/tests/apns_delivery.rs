//! The iPhone app's pushes through APNs (`docs/NATIVE_APP_DESIGN.md` §3),
//! with fake DNS and a fake provider: no network.

#![allow(clippy::unwrap_used)]

use daemon::push::{
    apns::{ApnsEnvironment, ApnsKey, ApnsSettings},
    delivery::{PushSendFuture, PushSendResult, PushTransport},
    gateway::{PushGateway, PushGatewayError, PushGatewaySettings, ResolveFuture},
    provider::BuiltPushRequest,
};
use protocol::{
    ApnsDeviceRequest, EventId, MachineId, NotificationFacts, NotificationIntent,
    NotificationIntentBatch, PushProvider, PushProviderMode, PushSubscriptionKeys,
    PushSubscriptionRequest, PushSubscriptionState, SessionId, Timestamp,
};
use std::{
    fs,
    io::Write,
    net::{IpAddr, Ipv4Addr},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};
use store::Store;
use web_push_native::jwt_simple::prelude::{
    ECDSAP256PublicKeyLike, ES256KeyPair, ES256PublicKey, NoCustomClaims,
};

static NEXT: AtomicU64 = AtomicU64::new(1);
const TOKEN: &str = "740F4707BEBCF74F9B7C25D48E3358945F6AA01DA5DDB387462C7EAF61BB78AD";
const APPLE: IpAddr = IpAddr::V4(Ipv4Addr::new(17, 188, 166, 29));
const NOW: Timestamp = Timestamp(1_790_000_000_000);

struct Recorder {
    sent: Mutex<Vec<(BuiltPushRequest, Vec<IpAddr>)>>,
    answer: PushSendResult,
}

impl PushTransport for Recorder {
    fn send(&self, request: BuiltPushRequest, addresses: Vec<IpAddr>) -> PushSendFuture {
        self.sent.lock().unwrap().push((request, addresses));
        let answer = self.answer;
        Box::pin(async move { answer })
    }
}

struct Fixture {
    dir: PathBuf,
    store: Arc<Store>,
    gateway: PushGateway,
    transport: Arc<Recorder>,
    public: ES256PublicKey,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn temp_dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "sentinal-apns-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

fn write_key(path: &Path, pem: &str, mode: u32) {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)
        .unwrap();
    file.write_all(pem.as_bytes()).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn settings(dir: &Path) -> ApnsSettings {
    ApnsSettings {
        key_file: dir.join("push-apns.p8"),
        key_id: "ABC123DEFG".into(),
        team_id: "TEAM123456".into(),
        bundle_id: "com.sentinalresearch.Sentinal".into(),
        environment: ApnsEnvironment::Sandbox,
        owner_uid: fs::metadata(dir).unwrap().uid(),
    }
}

fn fixture(apns: bool, resolved: IpAddr, answer: PushSendResult) -> Fixture {
    let dir = temp_dir();
    let pair = ES256KeyPair::generate();
    let public = pair.public_key();
    write_key(&dir.join("push-apns.p8"), &pair.to_pem().unwrap(), 0o600);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let transport = Arc::new(Recorder {
        sent: Mutex::new(Vec::new()),
        answer,
    });
    let resolver = Arc::new(move |_: String, _: u16| -> ResolveFuture {
        Box::pin(async move { Ok(vec![resolved]) })
    });
    let gateway = PushGateway::with_dependencies(
        store.clone(),
        PushGatewaySettings {
            key_file: dir.join("push-vapid.json"),
            subject_origin: "https://control.example.ts.net".into(),
            owner_uid: fs::metadata(&dir).unwrap().uid(),
        },
        Arc::new(|| NOW),
        resolver,
        transport.clone(),
    )
    .with_apns(apns.then(|| settings(&dir)));
    Fixture {
        dir,
        store,
        gateway,
        transport,
        public,
    }
}

fn iphone() -> ApnsDeviceRequest {
    ApnsDeviceRequest {
        device_label: "iPhone app".into(),
        device_token: TOKEN.into(),
    }
}

fn browser(store: &Store) {
    store
        .upsert_push_subscription(
            "ps_0123456789abcdef",
            "browser-hash",
            &PushSubscriptionRequest {
                device_label: "Laptop".into(),
                endpoint: "https://push.example.invalid/opaque".into(),
                expiration_time: None,
                keys: PushSubscriptionKeys {
                    p256dh: "B".repeat(87),
                    auth: "A".repeat(22),
                },
            },
            NOW,
            16,
        )
        .unwrap();
}

fn waiting(store: &Store) {
    store
        .accept_notification_intents(
            &NotificationIntentBatch {
                machine_id: MachineId("01J9Y0WORKER00000000000000".into()),
                sent_at: NOW,
                intents: vec![NotificationIntent {
                    intent_id: format!("ni_{}", "a".repeat(64)),
                    event_id: EventId(7),
                    session_id: SessionId(4),
                    occurred_at: NOW,
                    session_label: Some("deploy-question".into()),
                    facts: NotificationFacts::Waiting,
                }],
            },
            NOW,
            10_000,
            10_000,
        )
        .unwrap();
}

#[tokio::test]
async fn a_waiting_question_reaches_the_iphone_through_apple_and_carries_no_output() {
    let fixture = fixture(true, APPLE, PushSendResult::Accepted);
    // A browser is subscribed but Web Push is off: only the phone is reached.
    browser(&fixture.store);
    assert!(!fixture.gateway.notification_ingress());
    let info = fixture.gateway.register_apns_device(iphone()).unwrap();
    assert_eq!(info.provider, PushProvider::Apns);
    assert_eq!(info.device_label, "iPhone app");
    assert!(
        fixture.gateway.notification_ingress(),
        "a registered iPhone opens notification ingress"
    );
    waiting(&fixture.store);

    assert_eq!(fixture.gateway.deliver_due_once().await.unwrap(), 1);
    let sent = fixture.transport.sent.lock().unwrap();
    assert_eq!(
        sent.len(),
        1,
        "the browser gets nothing while Web Push is off"
    );
    let (request, addresses) = &sent[0];
    assert_eq!(addresses, &vec![APPLE]);
    assert_eq!(request.provider(), PushProvider::Apns);
    assert_eq!(request.host(), "api.sandbox.push.apple.com");
    assert_eq!(
        request.url(),
        format!(
            "https://api.sandbox.push.apple.com/3/device/{}",
            TOKEN.to_lowercase()
        )
    );
    assert_eq!(
        request.header("apns-topic"),
        Some("com.sentinalresearch.Sentinal")
    );
    assert_eq!(request.header("apns-push-type"), Some("alert"));
    assert_eq!(request.header("apns-priority"), Some("10"));
    assert_eq!(
        request.header("apns-expiration"),
        Some((NOW.0 / 1_000 + 3_600).to_string().as_str())
    );
    let bearer = request
        .header("authorization")
        .unwrap()
        .strip_prefix("bearer ")
        .unwrap();
    let claims = fixture
        .public
        .verify_token::<NoCustomClaims>(bearer, None)
        .unwrap();
    assert_eq!(claims.issuer.as_deref(), Some("TEAM123456"));

    let body: serde_json::Value = serde_json::from_slice(request.body()).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "aps": {
                "alert": {
                    "title": "Sentinal · Machine",
                    "body": "deploy-question — waiting for input"
                },
                "thread-id": "01J9Y0WORKER00000000000000",
                "interruption-level": "time-sensitive",
                "sound": "default",
                "category": "SENTINAL_WAITING",
                "mutable-content": 1
            },
            "route": {
                "machine_id": "01J9Y0WORKER00000000000000",
                "session_id": 4,
                "event_id": 7
            }
        })
    );
    drop(sent);
    let history = fixture.gateway.delivery_history().unwrap();
    assert_eq!(history.len(), 1);
    assert!(history[0].delivered);
    // The token is a device secret: never in owner-visible lists.
    let listed = serde_json::to_string(&fixture.gateway.subscriptions().unwrap()).unwrap();
    assert!(!listed.to_lowercase().contains(&TOKEN.to_lowercase()));
    assert!(!serde_json::to_string(&history)
        .unwrap()
        .to_lowercase()
        .contains(&TOKEN.to_lowercase()));
}

#[tokio::test]
async fn registering_the_same_token_twice_keeps_one_device() {
    let fixture = fixture(true, APPLE, PushSendResult::Accepted);
    let first = fixture.gateway.register_apns_device(iphone()).unwrap();
    let mut lower = iphone();
    lower.device_token = TOKEN.to_lowercase();
    lower.device_label = "Renamed".into();
    let second = fixture.gateway.register_apns_device(lower).unwrap();
    assert_eq!(first.subscription_id, second.subscription_id);
    let devices = fixture.gateway.subscriptions().unwrap().devices;
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].device_label, "Renamed");
}

#[tokio::test]
async fn apple_saying_the_token_is_gone_stops_pushes_to_that_phone() {
    let fixture = fixture(true, APPLE, PushSendResult::Expired);
    let info = fixture.gateway.register_apns_device(iphone()).unwrap();
    waiting(&fixture.store);
    assert_eq!(fixture.gateway.deliver_due_once().await.unwrap(), 0);
    let devices = fixture.gateway.subscriptions().unwrap().devices;
    assert_eq!(devices[0].subscription_id, info.subscription_id);
    assert_eq!(devices[0].state, PushSubscriptionState::Expired);
    assert!(
        !fixture.gateway.notification_ingress(),
        "with no phone left, workers stop sending intents"
    );
}

#[tokio::test]
async fn a_private_dns_answer_for_apple_is_refused_without_sending() {
    let fixture = fixture(
        true,
        IpAddr::V4(Ipv4Addr::new(100, 101, 102, 103)),
        PushSendResult::Accepted,
    );
    fixture.gateway.register_apns_device(iphone()).unwrap();
    waiting(&fixture.store);
    assert_eq!(fixture.gateway.deliver_due_once().await.unwrap(), 0);
    assert!(fixture.transport.sent.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_control_without_an_apns_key_refuses_the_iphone() {
    let fixture = fixture(false, APPLE, PushSendResult::Accepted);
    assert_eq!(
        fixture.gateway.register_apns_device(iphone()),
        Err(PushGatewayError::ApnsNotConfigured)
    );
    let missing = fixture.dir.join("absent");
    fs::create_dir_all(&missing).unwrap();
    let gateway = fixture.gateway.clone().with_apns(Some(settings(&missing)));
    assert_eq!(
        gateway.register_apns_device(iphone()),
        Err(PushGatewayError::ApnsNotConfigured)
    );
    assert!(fixture.gateway.subscriptions().unwrap().devices.is_empty());
}

#[test]
fn ntfy_keeps_notifications_to_itself_even_with_an_iphone() {
    let fixture = fixture(true, APPLE, PushSendResult::Accepted);
    fixture.gateway.register_apns_device(iphone()).unwrap();
    fixture
        .store
        .set_push_provider_mode(PushProviderMode::NtfyLegacy, NOW)
        .unwrap();
    assert!(!fixture.gateway.notification_ingress());
    // An iPhone alone does not count as a browser for Web Push.
    assert_eq!(
        fixture
            .gateway
            .set_provider_mode(PushProviderMode::WebPush)
            .unwrap_err(),
        PushGatewayError::NoDevices
    );
}

#[test]
fn the_apns_key_must_be_an_owner_only_es256_file() {
    let dir = temp_dir();
    let uid = fs::metadata(&dir).unwrap().uid();
    let pem = ES256KeyPair::generate().to_pem().unwrap();
    let good = dir.join("good.p8");
    write_key(&good, &pem, 0o600);
    let key = ApnsKey::load(&good, uid).unwrap();
    assert_eq!(format!("{key:?}"), "ApnsKey([redacted])");

    let open = dir.join("open.p8");
    write_key(&open, &pem, 0o644);
    assert!(ApnsKey::load(&open, uid).is_err());

    let link = dir.join("link.p8");
    std::os::unix::fs::symlink(&good, &link).unwrap();
    assert!(ApnsKey::load(&link, uid).is_err());

    let garbage = dir.join("garbage.p8");
    write_key(&garbage, "not a key", 0o600);
    assert!(ApnsKey::load(&garbage, uid).is_err());

    assert!(ApnsKey::load(&good, uid.wrapping_add(1)).is_err());
    assert!(ApnsKey::load(&dir.join("missing.p8"), uid).is_err());
    fs::remove_dir_all(dir).unwrap();
}
