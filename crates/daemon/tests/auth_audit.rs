//! Authentication and remote-input audit behaviour tests.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use daemon::{
    audit::{AuditLog, AuditRecord},
    auth::{constant_time_eq, load_or_create_token, AuthError, AuthManager, CredentialKind},
};
use protocol::{SessionId, Timestamp};
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicI64, AtomicU64, Ordering},
        Arc,
    },
};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(1);

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "terminal-agent-{name}-{}-{}",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    ))
}

#[test]
fn generated_token_is_persisted_and_reused() {
    let dir = temp_dir("token");
    let path = dir.join("token");

    let first = load_or_create_token(&path).unwrap();
    let second = load_or_create_token(&path).unwrap();

    assert_eq!(first, second);
    assert_eq!(first.len(), 64);
    assert!(first.bytes().all(|byte| byte.is_ascii_hexdigit()));
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn generated_token_is_owner_read_write_only() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("token-mode");
    let path = dir.join("token");
    load_or_create_token(&path).unwrap();

    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;

    assert_eq!(mode, 0o600);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn token_comparison_accepts_only_an_exact_match() {
    assert!(constant_time_eq("abc123", "abc123"));
    assert!(!constant_time_eq("abc123", "abc124"));
    assert!(!constant_time_eq("abc123", "abc1234"));
}

fn auth_manager(dir: &std::path::Path, now: Arc<AtomicI64>) -> AuthManager {
    AuthManager::load_with_clock(
        &dir.join("auth.json"),
        "bootstrap-token".into(),
        86_400_000,
        Arc::new(move || Timestamp(now.load(Ordering::Relaxed))),
    )
    .unwrap()
}

#[tokio::test]
async fn password_setup_persists_only_an_argon2id_hash() {
    let dir = temp_dir("password-setup");
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    let auth = auth_manager(&dir, now.clone());

    assert!(auth.setup_required().unwrap());
    let session = auth
        .setup("bootstrap-token", "correct horse battery staple")
        .await
        .unwrap();

    assert_eq!(
        auth.authorize(&session.token).unwrap(),
        Some(CredentialKind::BrowserSession)
    );
    let stored = fs::read_to_string(dir.join("auth.json")).unwrap();
    assert!(stored.contains("$argon2id$"));
    assert!(!stored.contains("correct horse battery staple"));

    let reloaded = auth_manager(&dir, now);
    assert!(!reloaded.setup_required().unwrap());
    assert!(reloaded
        .login("100.64.0.2", "correct horse battery staple")
        .await
        .is_ok());
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn password_file_is_owner_read_write_only() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("password-mode");
    let auth = auth_manager(&dir, Arc::new(AtomicI64::new(1_790_000_000_000)));
    auth.setup("bootstrap-token", "correct horse battery staple")
        .await
        .unwrap();

    let mode = fs::metadata(dir.join("auth.json"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn setup_requires_bootstrap_token_and_a_strong_password() {
    let dir = temp_dir("setup-validation");
    let auth = auth_manager(&dir, Arc::new(AtomicI64::new(1_790_000_000_000)));

    assert!(matches!(
        auth.setup("wrong-token", "correct horse battery staple")
            .await,
        Err(AuthError::InvalidBootstrap)
    ));
    assert!(matches!(
        auth.setup("bootstrap-token", "too-short").await,
        Err(AuthError::InvalidPassword { .. })
    ));
    assert!(auth.setup_required().unwrap());
}

#[tokio::test]
async fn fifth_bad_password_locks_only_that_client_until_clock_advances() {
    let dir = temp_dir("login-lockout");
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    let auth = auth_manager(&dir, now.clone());
    auth.setup("bootstrap-token", "correct horse battery staple")
        .await
        .unwrap();

    for remaining in (1..=4).rev() {
        assert!(matches!(
            auth.login("100.64.0.2", "wrong password").await,
            Err(AuthError::InvalidCredentials { attempts_remaining })
                if attempts_remaining == remaining
        ));
    }
    let retry_at = match auth.login("100.64.0.2", "wrong password").await {
        Err(AuthError::Locked { retry_at }) => retry_at,
        other => panic!("expected lockout, got {other:?}"),
    };
    assert!(matches!(
        auth.login("100.64.0.2", "correct horse battery staple")
            .await,
        Err(AuthError::Locked { .. })
    ));
    assert!(auth
        .login("100.64.0.3", "correct horse battery staple")
        .await
        .is_ok());

    now.store(retry_at.0 + 1, Ordering::Relaxed);
    assert!(auth
        .login("100.64.0.2", "correct horse battery staple")
        .await
        .is_ok());
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn rotating_client_keys_hit_a_global_failure_budget() {
    // F10: behind Tailscale Serve the client key is the loopback
    // `Tailscale-User-Login` header, which a local process can vary freely.
    let dir = temp_dir("login-global-budget");
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    let auth = auth_manager(&dir, now.clone());
    auth.setup("bootstrap-token", "correct horse battery staple")
        .await
        .unwrap();

    let mut locked_at = None;
    for attempt in 0..20 {
        match auth
            .login(&format!("rotating-{attempt}@example"), "wrong password")
            .await
        {
            Err(AuthError::InvalidCredentials { .. }) => {}
            Err(AuthError::Locked { retry_at }) => {
                locked_at = Some(retry_at);
                break;
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    let retry_at = locked_at.expect("20 failures across rotating keys must lock every client");
    assert!(matches!(
        auth.login("a-fresh-key@example", "correct horse battery staple")
            .await,
        Err(AuthError::Locked { .. })
    ));
    now.store(retry_at.0 + 1, Ordering::Relaxed);
    assert!(auth
        .login("a-fresh-key@example", "correct horse battery staple")
        .await
        .is_ok());
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn parallel_guesses_from_one_client_cannot_outrun_the_lockout() {
    // Lockout used to be checked before Argon2 and counted after it, so
    // concurrent requests all passed the check: the real password sent as
    // the 31st parallel guess still signed in.
    let dir = temp_dir("login-parallel-client");
    let auth = auth_manager(&dir, Arc::new(AtomicI64::new(1_790_000_000_000)));
    auth.setup("bootstrap-token", "correct horse battery staple")
        .await
        .unwrap();

    let guesses = (0..40).map(|attempt| {
        let auth = auth.clone();
        async move {
            let password = if attempt == 30 {
                "correct horse battery staple".to_string()
            } else {
                format!("wrong guess {attempt}")
            };
            auth.login("100.64.0.2", &password).await
        }
    });
    let results = futures_util::future::join_all(guesses).await;

    assert!(
        matches!(results[30], Err(AuthError::Locked { .. })),
        "the 31st parallel guess must be refused, got {:?}",
        results[30]
    );
    let checked = results
        .iter()
        .filter(|result| matches!(result, Err(AuthError::InvalidCredentials { .. })))
        .count();
    assert!(checked <= 4, "{checked} guesses were reported as checked");
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn parallel_guesses_across_rotating_keys_cannot_outrun_the_global_budget() {
    let dir = temp_dir("login-parallel-global");
    let auth = auth_manager(&dir, Arc::new(AtomicI64::new(1_790_000_000_000)));
    auth.setup("bootstrap-token", "correct horse battery staple")
        .await
        .unwrap();

    let guesses = (0..40).map(|attempt| {
        let auth = auth.clone();
        async move {
            let password = if attempt == 30 {
                "correct horse battery staple".to_string()
            } else {
                format!("wrong guess {attempt}")
            };
            auth.login(&format!("rotating-{attempt}@example"), &password)
                .await
        }
    });
    let results = futures_util::future::join_all(guesses).await;

    assert!(
        matches!(results[30], Err(AuthError::Locked { .. })),
        "a guess past the global budget must be refused, got {:?}",
        results[30]
    );
    assert!(matches!(
        auth.login("a-fresh-key@example", "correct horse battery staple")
            .await,
        Err(AuthError::Locked { .. })
    ));
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn wrong_current_passwords_on_password_change_lock_out() {
    // A browser Session must not become an unlimited password oracle.
    let dir = temp_dir("password-change-lockout");
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    let auth = auth_manager(&dir, now.clone());
    let session = auth
        .setup("bootstrap-token", "correct horse battery staple")
        .await
        .unwrap();

    for remaining in (1..=4).rev() {
        assert!(matches!(
            auth.change_password(&session.token, "wrong guess", "a different secure passphrase")
                .await,
            Err(AuthError::InvalidCredentials { attempts_remaining })
                if attempts_remaining == remaining
        ));
    }
    let retry_at = match auth
        .change_password(
            &session.token,
            "wrong guess",
            "a different secure passphrase",
        )
        .await
    {
        Err(AuthError::Locked { retry_at }) => retry_at,
        other => panic!("expected lockout, got {other:?}"),
    };
    assert!(matches!(
        auth.change_password(
            &session.token,
            "correct horse battery staple",
            "a different secure passphrase",
        )
        .await,
        Err(AuthError::Locked { .. })
    ));

    now.store(retry_at.0 + 1, Ordering::Relaxed);
    let session = auth
        .login("100.64.0.2", "correct horse battery staple")
        .await
        .unwrap();
    assert!(auth
        .change_password(
            &session.token,
            "correct horse battery staple",
            "a different secure passphrase",
        )
        .await
        .is_ok());
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn browser_session_expires_without_sleeping() {
    let dir = temp_dir("session-expiry");
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    let auth = auth_manager(&dir, now.clone());
    let session = auth
        .setup("bootstrap-token", "correct horse battery staple")
        .await
        .unwrap();

    now.store(session.expires_at.0, Ordering::Relaxed);

    assert_eq!(auth.authorize(&session.token).unwrap(), None);
    assert!(matches!(
        auth.session_info(&session.token),
        Err(AuthError::InvalidSession)
    ));
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn password_change_revokes_old_sessions_and_returns_a_new_one() {
    let dir = temp_dir("password-change");
    let auth = auth_manager(&dir, Arc::new(AtomicI64::new(1_790_000_000_000)));
    let old_session = auth
        .setup("bootstrap-token", "correct horse battery staple")
        .await
        .unwrap();

    let new_session = auth
        .change_password(
            &old_session.token,
            "correct horse battery staple",
            "a different secure passphrase",
        )
        .await
        .unwrap();

    assert_eq!(auth.authorize(&old_session.token).unwrap(), None);
    assert_eq!(
        auth.authorize(&new_session.token).unwrap(),
        Some(CredentialKind::BrowserSession)
    );
    assert!(matches!(
        auth.login("100.64.0.2", "correct horse battery staple")
            .await,
        Err(AuthError::InvalidCredentials { .. })
    ));
    assert!(auth
        .login("100.64.0.2", "a different secure passphrase")
        .await
        .is_ok());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn malformed_password_file_is_rejected_with_its_path() {
    let dir = temp_dir("malformed-password-file");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("auth.json");
    fs::write(&path, r#"{"password_hash":"not-an-argon-hash"}"#).unwrap();

    let error = match AuthManager::load(&path, "bootstrap-token".into()) {
        Ok(_) => panic!("malformed password file unexpectedly loaded"),
        Err(error) => error,
    };

    assert!(
        matches!(error, AuthError::PasswordData { ref path, .. } if path.ends_with("auth.json"))
    );
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn invalid_session_cannot_logout_or_change_password() {
    let dir = temp_dir("invalid-session");
    let auth = auth_manager(&dir, Arc::new(AtomicI64::new(1_790_000_000_000)));
    auth.setup("bootstrap-token", "correct horse battery staple")
        .await
        .unwrap();

    assert!(matches!(
        auth.logout("not-a-session"),
        Err(AuthError::InvalidSession)
    ));
    assert!(matches!(
        auth.change_password(
            "not-a-session",
            "correct horse battery staple",
            "a different secure passphrase",
        )
        .await,
        Err(AuthError::InvalidSession)
    ));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn audit_log_records_metadata_but_not_terminal_bytes() {
    let dir = temp_dir("audit");
    let log = AuditLog::new(&dir);
    let record = AuditRecord {
        timestamp: Timestamp(1_790_000_000_000),
        client_addr: "100.64.0.2:50123".into(),
        session_id: SessionId(7),
        byte_count: 19,
        resize: None,
        device: None,
        answered_event_id: None,
    };

    log.append(&record).unwrap();

    let line = fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    assert!(line.ends_with('\n'));
    assert!(line.contains("\"session_id\":7"));
    assert!(line.contains("\"byte_count\":19"));
    assert!(!line.contains("password=hunter2"));
    fs::remove_dir_all(dir).unwrap();
}

// --- X22: sign-ins survive a restart (`docs/BROWSER_SIGNIN_DESIGN.md`) ---

const PASSWORD: &str = "correct horse battery staple";

async fn signed_in(dir: &std::path::Path, now: Arc<AtomicI64>) -> (AuthManager, String) {
    let auth = auth_manager(dir, now);
    let session = auth.setup("bootstrap-token", PASSWORD).await.unwrap();
    (auth, session.token)
}

#[tokio::test]
async fn a_sign_in_survives_a_restart() {
    let dir = temp_dir("sessions-restart");
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    let (auth, setup_token) = signed_in(&dir, now.clone()).await;
    let login_token = auth.login("100.64.0.2", PASSWORD).await.unwrap().token;
    drop(auth);

    let restarted = auth_manager(&dir, now);
    for token in [&setup_token, &login_token] {
        assert_eq!(
            restarted.authorize(token).unwrap(),
            Some(CredentialKind::BrowserSession)
        );
    }
    assert!(restarted.session_info(&login_token).is_ok());
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn the_sessions_file_holds_no_token_and_is_owner_only() {
    let dir = temp_dir("sessions-file");
    let (_auth, token) = signed_in(&dir, Arc::new(AtomicI64::new(1_790_000_000_000))).await;
    let path = dir.join("browser-sessions.json");
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("token_sha256"));
    assert!(!text.contains(&token));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn signing_out_is_still_in_effect_after_a_restart() {
    let dir = temp_dir("sessions-logout");
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    let (auth, kept) = signed_in(&dir, now.clone()).await;
    let ended = auth.login("100.64.0.2", PASSWORD).await.unwrap().token;
    auth.logout(&ended).unwrap();
    drop(auth);

    let restarted = auth_manager(&dir, now);
    assert_eq!(restarted.authorize(&ended).unwrap(), None);
    assert!(restarted.authorize(&kept).unwrap().is_some());
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn signing_out_everywhere_ends_every_session_for_good() {
    let dir = temp_dir("sessions-logout-all");
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    let (auth, first) = signed_in(&dir, now.clone()).await;
    let second = auth.login("100.64.0.2", PASSWORD).await.unwrap().token;

    assert!(matches!(
        auth.logout_all("not-a-session"),
        Err(AuthError::InvalidSession)
    ));
    auth.logout_all(&second).unwrap();
    assert_eq!(auth.authorize(&first).unwrap(), None);
    assert_eq!(auth.authorize(&second).unwrap(), None);
    drop(auth);

    let restarted = auth_manager(&dir, now);
    assert_eq!(restarted.authorize(&first).unwrap(), None);
    assert_eq!(restarted.authorize(&second).unwrap(), None);
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn a_password_change_ends_old_sessions_across_a_restart() {
    let dir = temp_dir("sessions-password");
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    let (auth, old) = signed_in(&dir, now.clone()).await;
    let new = auth
        .change_password(&old, PASSWORD, "a different secure passphrase")
        .await
        .unwrap()
        .token;
    drop(auth);

    let restarted = auth_manager(&dir, now);
    assert_eq!(restarted.authorize(&old).unwrap(), None);
    assert!(restarted.authorize(&new).unwrap().is_some());
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn expired_sessions_do_not_come_back() {
    let dir = temp_dir("sessions-expired");
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    let (auth, token) = signed_in(&dir, now.clone()).await;
    drop(auth);

    now.fetch_add(86_400_000, Ordering::Relaxed);
    let restarted = auth_manager(&dir, now);
    assert_eq!(restarted.authorize(&token).unwrap(), None);
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn an_unreadable_sessions_file_means_signing_in_again() {
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    for (name, contents) in [
        ("garbage", "not json"),
        ("version", r#"{"version":99,"sessions":[]}"#),
        ("empty", ""),
    ] {
        let dir = temp_dir(&format!("sessions-{name}"));
        let (auth, token) = signed_in(&dir, now.clone()).await;
        drop(auth);
        fs::write(dir.join("browser-sessions.json"), contents).unwrap();

        let restarted = auth_manager(&dir, now.clone());
        assert_eq!(restarted.authorize(&token).unwrap(), None, "{name}");
        assert!(
            restarted.login("100.64.0.2", PASSWORD).await.is_ok(),
            "{name}"
        );
        fs::remove_dir_all(dir).unwrap();
    }
}

#[tokio::test]
async fn sessions_are_capped_and_the_oldest_goes() {
    let dir = temp_dir("sessions-cap");
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    let (auth, oldest) = signed_in(&dir, now.clone()).await;
    let mut newest = String::new();
    for _ in 0..64 {
        now.fetch_add(1, Ordering::Relaxed);
        newest = auth.login("100.64.0.2", PASSWORD).await.unwrap().token;
    }
    assert_eq!(auth.authorize(&oldest).unwrap(), None);
    drop(auth);

    let restarted = auth_manager(&dir, now);
    assert!(restarted.authorize(&newest).unwrap().is_some());
    let text = fs::read_to_string(dir.join("browser-sessions.json")).unwrap();
    assert_eq!(text.matches("token_sha256").count(), 64);
    fs::remove_dir_all(dir).unwrap();
}

/// Put something in the sessions file's place that can be neither replaced
/// nor removed, so every write fails; the real file is kept aside.
fn block_sessions_file(dir: &std::path::Path) -> PathBuf {
    let path = dir.join("browser-sessions.json");
    let aside = dir.join("aside.json");
    fs::rename(&path, &aside).unwrap();
    fs::create_dir(&path).unwrap();
    fs::write(path.join("in-the-way"), "x").unwrap();
    aside
}

fn unblock_sessions_file(dir: &std::path::Path, aside: &std::path::Path) {
    let path = dir.join("browser-sessions.json");
    fs::remove_dir_all(&path).unwrap();
    fs::rename(aside, &path).unwrap();
}

#[tokio::test]
async fn a_sign_out_that_could_not_be_saved_can_be_retried() {
    for everywhere in [false, true] {
        let dir = temp_dir("sessions-retry");
        let now = Arc::new(AtomicI64::new(1_790_000_000_000));
        let (auth, token) = signed_in(&dir, now.clone()).await;
        let end = |auth: &AuthManager| {
            if everywhere {
                auth.logout_all(&token)
            } else {
                auth.logout(&token)
            }
        };
        let aside = block_sessions_file(&dir);
        assert!(matches!(end(&auth), Err(AuthError::SessionFile { .. })));
        assert_eq!(auth.authorize(&token).unwrap(), None, "ended at once");
        assert!(matches!(end(&auth), Err(AuthError::SessionFile { .. })));
        unblock_sessions_file(&dir, &aside);

        end(&auth).unwrap();
        assert!(matches!(end(&auth), Err(AuthError::InvalidSession)));
        drop(auth);
        let restarted = auth_manager(&dir, now);
        assert_eq!(restarted.authorize(&token).unwrap(), None);
        fs::remove_dir_all(dir).unwrap();
    }
}

#[tokio::test]
async fn a_crash_between_the_password_and_the_sessions_file_revives_nobody() {
    let dir = temp_dir("sessions-crash");
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    let (auth, old) = signed_in(&dir, now.clone()).await;
    let path = dir.join("browser-sessions.json");
    let before = fs::read(&path).unwrap();
    auth.change_password(&old, PASSWORD, "a different secure passphrase")
        .await
        .unwrap();
    drop(auth);
    // As after a crash: the new password, the old sessions.
    fs::write(&path, before).unwrap();
    let restarted = auth_manager(&dir, now);
    assert_eq!(restarted.authorize(&old).unwrap(), None);
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn a_password_change_succeeds_when_only_the_sessions_file_fails() {
    let dir = temp_dir("sessions-password-unsaved");
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    let (auth, old) = signed_in(&dir, now.clone()).await;
    let aside = block_sessions_file(&dir);
    let new = auth
        .change_password(&old, PASSWORD, "a different secure passphrase")
        .await
        .unwrap();
    assert!(auth.authorize(&new.token).unwrap().is_some());
    assert_eq!(auth.authorize(&old).unwrap(), None);
    drop(auth);
    unblock_sessions_file(&dir, &aside);
    let restarted = auth_manager(&dir, now);
    assert_eq!(restarted.authorize(&old).unwrap(), None);
    fs::remove_dir_all(dir).unwrap();
}
