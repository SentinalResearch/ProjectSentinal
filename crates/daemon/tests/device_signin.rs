//! Device sign-ins: a named sign-in for an app on a phone or Mac that lasts
//! 30 days from its last use, unlike a browser's 24 hours.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use daemon::auth::{AuthError, AuthManager, CredentialKind};
use protocol::Timestamp;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicI64, AtomicU64, Ordering},
        Arc,
    },
};

const PASSWORD: &str = "correct horse battery staple";
const DAY: i64 = 24 * 60 * 60 * 1_000;
const START: i64 = 1_790_000_000_000;

static NEXT: AtomicU64 = AtomicU64::new(1);

struct Owner {
    dir: PathBuf,
    now: Arc<AtomicI64>,
    auth: AuthManager,
}

impl Owner {
    async fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "terminal-agent-device-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let now = Arc::new(AtomicI64::new(START));
        let auth = load(&dir, &now);
        auth.setup("bootstrap-token", PASSWORD).await.unwrap();
        Self { dir, now, auth }
    }

    fn advance(&self, millis: i64) {
        self.now.fetch_add(millis, Ordering::Relaxed);
    }

    fn now(&self) -> i64 {
        self.now.load(Ordering::Relaxed)
    }

    /// The same daemon after a restart.
    fn restart(&mut self) {
        self.auth = load(&self.dir, &self.now);
    }

    fn signed_in(&self, token: &str) -> bool {
        self.auth.authorize(token).unwrap() == Some(CredentialKind::BrowserSession)
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn load(dir: &Path, now: &Arc<AtomicI64>) -> AuthManager {
    let now = now.clone();
    AuthManager::load_with_clock(
        &dir.join("auth.json"),
        "bootstrap-token".into(),
        DAY,
        Arc::new(move || Timestamp(now.load(Ordering::Relaxed))),
    )
    .unwrap()
}

#[tokio::test]
async fn a_device_sign_in_lasts_30_days_from_its_last_use() {
    let owner = Owner::new("lasts").await;
    let phone = owner
        .auth
        .login_device("100.64.0.2", PASSWORD, "Sohith's iPhone")
        .await
        .unwrap();
    assert_eq!(phone.expires_at, Timestamp(START + 30 * DAY));

    // Used every few weeks, it never ends.
    for _ in 0..6 {
        owner.advance(29 * DAY);
        assert!(owner.signed_in(&phone.token));
    }
    assert_eq!(
        owner.auth.session_info(&phone.token).unwrap().expires_at,
        Timestamp(owner.now() + 30 * DAY)
    );

    // Left unused for 30 days, it ends.
    owner.advance(30 * DAY);
    assert!(!owner.signed_in(&phone.token));
}

#[tokio::test]
async fn a_browser_sign_in_still_ends_after_a_day() {
    let owner = Owner::new("browser").await;
    let browser = owner.auth.login("100.64.0.2", PASSWORD).await.unwrap();
    owner.advance(DAY / 2);
    assert!(owner.signed_in(&browser.token));
    owner.advance(DAY / 2);
    assert!(!owner.signed_in(&browser.token));
}

#[tokio::test]
async fn a_renewed_device_sign_in_survives_a_restart() {
    let mut owner = Owner::new("restart").await;
    let phone = owner
        .auth
        .login_device("100.64.0.2", PASSWORD, "iPad")
        .await
        .unwrap();
    owner.advance(20 * DAY);
    assert!(owner.signed_in(&phone.token));

    // Past the first 30 days, kept alive only by the renewal written above.
    owner.restart();
    owner.advance(20 * DAY);
    assert!(owner.signed_in(&phone.token));
}

#[tokio::test]
async fn devices_are_listed_by_name_and_can_be_revoked() {
    let owner = Owner::new("list").await;
    let phone = owner
        .auth
        .login_device("100.64.0.2", PASSWORD, "Sohith's iPhone")
        .await
        .unwrap();
    owner.advance(DAY);
    let mac = owner
        .auth
        .login_device("100.64.0.3", PASSWORD, "MacBook")
        .await
        .unwrap();
    let browser = owner.auth.login("100.64.0.4", PASSWORD).await.unwrap();

    let devices = owner.auth.devices().unwrap();
    let names: Vec<_> = devices.iter().map(|device| device.name.as_str()).collect();
    assert_eq!(
        names,
        ["MacBook", "Sohith's iPhone"],
        "newest first, no browsers"
    );
    let iphone = &devices[1];
    assert_eq!(iphone.created_at, Timestamp(START));
    assert_eq!(iphone.last_active_at, Timestamp(START));

    owner.auth.revoke_device(&iphone.id).unwrap();
    assert!(!owner.signed_in(&phone.token));
    assert!(owner.signed_in(&mac.token));
    assert!(owner.signed_in(&browser.token));
    // Revoking again, or something unknown, is not an error.
    owner.auth.revoke_device(&iphone.id).unwrap();
    owner.auth.revoke_device("not-a-device").unwrap();

    assert_eq!(owner.auth.devices().unwrap().len(), 1);
}

#[tokio::test]
async fn signing_out_everywhere_and_a_new_password_end_device_sign_ins() {
    let owner = Owner::new("everywhere").await;
    let phone = owner
        .auth
        .login_device("100.64.0.2", PASSWORD, "iPhone")
        .await
        .unwrap();
    let browser = owner.auth.login("100.64.0.3", PASSWORD).await.unwrap();
    owner.auth.logout_all(&browser.token).unwrap();
    assert!(!owner.signed_in(&phone.token));

    let phone = owner
        .auth
        .login_device("100.64.0.2", PASSWORD, "iPhone")
        .await
        .unwrap();
    let browser = owner.auth.login("100.64.0.3", PASSWORD).await.unwrap();
    owner
        .auth
        .change_password(&browser.token, PASSWORD, "a brand new owner password")
        .await
        .unwrap();
    assert!(!owner.signed_in(&phone.token));
    assert!(owner.auth.devices().unwrap().is_empty());
}

#[tokio::test]
async fn many_browser_sign_ins_never_push_out_a_device() {
    let owner = Owner::new("crowd").await;
    let phone = owner
        .auth
        .login_device("100.64.0.2", PASSWORD, "iPhone")
        .await
        .unwrap();
    for _ in 0..80 {
        owner.advance(1);
        owner.auth.login("100.64.0.3", PASSWORD).await.unwrap();
    }
    assert!(owner.signed_in(&phone.token));
}

#[tokio::test]
async fn a_device_needs_a_short_printable_name() {
    let owner = Owner::new("names").await;
    let long = "x".repeat(65);
    for name in ["", "   ", "iPh\none", "bad\u{7}bell", long.as_str()] {
        let result = owner.auth.login_device("100.64.0.2", PASSWORD, name).await;
        assert!(
            matches!(result, Err(AuthError::InvalidDeviceName { .. })),
            "{name:?}: {result:?}"
        );
    }
    let trimmed = owner
        .auth
        .login_device("100.64.0.2", PASSWORD, "  Sohith’s iPhone 15  ")
        .await
        .unwrap();
    assert!(owner.signed_in(&trimmed.token));
    assert_eq!(owner.auth.devices().unwrap()[0].name, "Sohith’s iPhone 15");
}

#[tokio::test]
async fn a_wrong_password_counts_against_the_same_lockout() {
    let owner = Owner::new("lockout").await;
    for _ in 0..5 {
        let _ = owner
            .auth
            .login_device("100.64.0.2", "wrong password", "iPhone")
            .await;
    }
    assert!(matches!(
        owner
            .auth
            .login_device("100.64.0.2", PASSWORD, "iPhone")
            .await,
        Err(AuthError::Locked { .. })
    ));
}
