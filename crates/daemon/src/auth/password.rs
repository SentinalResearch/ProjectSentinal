//! Persistent owner password and browser sessions.
//!
//! Browser sessions survive a daemon restart (X22,
//! `docs/BROWSER_SIGNIN_DESIGN.md`): they are kept in
//! `browser-sessions.json` beside `auth.json`, as the SHA-256 of each token,
//! never the token itself. Signing in, out, out everywhere, and changing the
//! password write it; using a browser session never does.
//!
//! A device sign-in (an app on a phone or Mac, `login_device`) is the same
//! record with a name. It lasts [`DEVICE_LIFETIME_MS`] from its last use:
//! using it renews it, written at most once per [`DEVICE_RENEW_AFTER_MS`].

use super::{constant_time_eq, random_hex_token, secure_random, AuthError};
use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use protocol::{AuthSession, AuthSessionInfo, DeviceSignIn, Timestamp};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

const MIN_PASSWORD_BYTES: usize = 12;
const MAX_PASSWORD_BYTES: usize = 1_024;
const MAX_LOGIN_ATTEMPTS: u32 = 5;
const LOCKOUT_MS: i64 = 5 * 60 * 1_000;
/// Failed logins allowed across *all* client keys per window (F10): behind
/// Tailscale Serve the per-client key is a header a local process can vary.
const GLOBAL_MAX_FAILURES: usize = 20;
const GLOBAL_WINDOW_MS: i64 = 15 * 60 * 1_000;
/// Budget key for current-password checks made by a signed-in browser.
const PASSWORD_CHANGE_CLIENT: &str = "password-change";
/// Sessions kept at most; past it the oldest browser goes first.
const MAX_SESSIONS: usize = 64;
const DAY_MS: i64 = 24 * 60 * 60 * 1_000;
/// A device sign-in ends after this long unused.
pub const DEVICE_LIFETIME_MS: i64 = 30 * DAY_MS;
/// Using a device sign-in renews it once this much time has passed since
/// the last renewal, so a busy app writes the file at most once a day.
pub const DEVICE_RENEW_AFTER_MS: i64 = DAY_MS;
/// Longest device name, in characters.
const MAX_DEVICE_NAME_CHARS: usize = 64;
/// The sessions file's format.
const SESSIONS_VERSION: u32 = 2;
/// Where sessions are kept, beside the password file.
const SESSIONS_FILE: &str = "browser-sessions.json";

type Clock = Arc<dyn Fn() -> Timestamp + Send + Sync>;

/// Kind of bearer credential accepted by the daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialKind {
    /// Long-lived machine token used to bootstrap setup and by the local CLI.
    MachineToken,
    /// Expiring token issued to one signed-in browser.
    BrowserSession,
}

#[derive(Debug, Serialize, Deserialize)]
struct PasswordFile {
    password_hash: String,
}

/// One signed-in browser or `sentinal login`, as kept in memory and on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct BrowserSession {
    /// A short random label naming this session without its hash.
    id: String,
    /// Hex SHA-256 of the bearer token.
    token_sha256: String,
    created_at: Timestamp,
    expires_at: Timestamp,
    /// The device's name, for a device sign-in; none for a browser.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device: Option<String>,
    /// When a device sign-in was last renewed (signed in, or used).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    renewed_at: Option<Timestamp>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SessionsFile {
    version: u32,
    /// SHA-256 of the stored password hash these sessions were made under. A
    /// file from before a password change (a crash between the two writes)
    /// matches no longer, so its sessions end.
    password: String,
    sessions: Vec<BrowserSession>,
}

#[derive(Debug, Default)]
struct LoginFailure {
    attempts: u32,
    locked_until: Option<Timestamp>,
}

#[derive(Default)]
struct AuthState {
    password_hash: Option<String>,
    sessions: Vec<BrowserSession>,
    /// Token hashes ended in memory while the file could not be written or
    /// removed: ending them again retries the write.
    unsaved_ends: Vec<String>,
    failures: HashMap<String, LoginFailure>,
    /// Times of recent failed logins from any client, newest last.
    global_failures: Vec<Timestamp>,
    /// Every client is refused until then.
    global_locked_until: Option<Timestamp>,
}

/// Single-owner password state shared by daemon API handlers.
#[derive(Clone)]
pub struct AuthManager {
    password_file: PathBuf,
    sessions_file: PathBuf,
    machine_token: String,
    session_lifetime_ms: i64,
    clock: Clock,
    state: Arc<Mutex<AuthState>>,
}

impl AuthManager {
    /// Load persistent owner authentication using a 24-hour browser-session lifetime.
    pub fn load(password_file: &Path, machine_token: String) -> Result<Self, AuthError> {
        Self::load_with_clock(
            password_file,
            machine_token,
            24 * 60 * 60 * 1_000,
            Arc::new(system_time),
        )
    }

    /// Load authentication with an injected lifetime and clock for deterministic tests.
    pub fn load_with_clock(
        password_file: &Path,
        machine_token: String,
        session_lifetime_ms: i64,
        clock: Clock,
    ) -> Result<Self, AuthError> {
        let password_hash = load_password_hash(password_file)?;
        let sessions_file = sessions_path(password_file);
        // Without a password no session means anything.
        let sessions = password_hash.as_deref().map_or_else(Vec::new, |hash| {
            load_sessions(&sessions_file, &token_hash(hash), clock())
        });
        Ok(Self {
            password_file: password_file.to_path_buf(),
            sessions_file,
            machine_token,
            session_lifetime_ms,
            clock,
            state: Arc::new(Mutex::new(AuthState {
                password_hash,
                sessions,
                ..AuthState::default()
            })),
        })
    }

    /// Return true until the owner password has been configured.
    pub fn setup_required(&self) -> Result<bool, AuthError> {
        Ok(self.lock()?.password_hash.is_none())
    }

    /// Configure the first owner password using the machine bootstrap token.
    pub async fn setup(&self, bootstrap: &str, password: &str) -> Result<AuthSession, AuthError> {
        if !constant_time_eq(bootstrap, &self.machine_token) {
            return Err(AuthError::InvalidBootstrap);
        }
        validate_password(password)?;
        if !self.setup_required()? {
            return Err(AuthError::AlreadyConfigured);
        }
        let hash = hash_password(password.to_string()).await?;
        let mut state = self.lock()?;
        if state.password_hash.is_some() {
            return Err(AuthError::AlreadyConfigured);
        }
        persist_password_hash(&self.password_file, &hash)?;
        state.password_hash = Some(hash);
        let session = self.issue_session(&mut state, None)?;
        self.save_signed_in(&mut state);
        Ok(session)
    }

    /// Verify the owner password and issue a browser session.
    pub async fn login(&self, client: &str, password: &str) -> Result<AuthSession, AuthError> {
        self.sign_in(client, password, None).await
    }

    /// Verify the owner password and sign in a named device, such as the
    /// iPhone app. The name is checked before the password, so a bad name
    /// spends no attempt.
    pub async fn login_device(
        &self,
        client: &str,
        password: &str,
        name: &str,
    ) -> Result<AuthSession, AuthError> {
        let name = device_name(name)?;
        self.sign_in(client, password, Some(name)).await
    }

    /// The owner's device sign-ins that have not ended, newest first.
    pub fn devices(&self) -> Result<Vec<DeviceSignIn>, AuthError> {
        let now = (self.clock)();
        let mut state = self.lock()?;
        state
            .sessions
            .retain(|session| session.expires_at.0 > now.0);
        let mut devices: Vec<DeviceSignIn> = state
            .sessions
            .iter()
            .filter_map(|session| {
                let name = session.device.clone()?;
                Some(DeviceSignIn {
                    id: session.id.clone(),
                    name,
                    created_at: session.created_at,
                    last_active_at: session.renewed_at.unwrap_or(session.created_at),
                    expires_at: session.expires_at,
                })
            })
            .collect();
        devices.sort_by_key(|device| std::cmp::Reverse(device.created_at.0));
        Ok(devices)
    }

    /// End one device sign-in by its ID. An unknown or ended ID is fine.
    pub fn revoke_device(&self, id: &str) -> Result<(), AuthError> {
        let mut state = self.lock()?;
        let (ended, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut state.sessions)
            .into_iter()
            .partition(|session| session.device.is_some() && session.id == id);
        state.sessions = kept;
        if ended.is_empty() {
            return Ok(());
        }
        self.save_ends(&mut state, ended)
    }

    async fn sign_in(
        &self,
        client: &str,
        password: &str,
        device: Option<String>,
    ) -> Result<AuthSession, AuthError> {
        let now = (self.clock)();
        let hash = self.admit_attempt(client, now)?;
        let valid = self.verify_admitted(client, now, &hash, password).await?;
        let mut state = self.lock()?;
        if state.password_hash.as_deref() != Some(hash.as_str()) {
            return Err(AuthError::InvalidCredentials {
                attempts_remaining: 0,
            });
        }
        self.settle_attempt(&mut state, client, now, valid)?;
        let session = self.issue_session(&mut state, device)?;
        self.save_signed_in(&mut state);
        Ok(session)
    }

    /// Reserve one password check for `client` before running it.
    ///
    /// The attempt is charged to the per-client and global budgets *before*
    /// Argon2 runs, so parallel requests cannot all pass the lockout check
    /// while earlier guesses are still being verified; a correct password
    /// refunds the charge in [`AuthManager::settle_attempt`]. Because every
    /// in-flight check holds a global slot, at most [`GLOBAL_MAX_FAILURES`]
    /// Argon2 verifications run at once.
    fn admit_attempt(&self, client: &str, now: Timestamp) -> Result<String, AuthError> {
        let mut state = self.lock()?;
        let hash = state
            .password_hash
            .clone()
            .ok_or(AuthError::SetupRequired)?;
        if let Some(locked_until) = state.global_locked_until {
            if locked_until.0 > now.0 {
                return Err(AuthError::Locked {
                    retry_at: locked_until,
                });
            }
            state.global_locked_until = None;
            state.global_failures.clear();
        }
        if let Some(failure) = state.failures.get(client) {
            if let Some(locked_until) = failure.locked_until {
                if locked_until.0 > now.0 {
                    return Err(AuthError::Locked {
                        retry_at: locked_until,
                    });
                }
                state.failures.remove(client);
            }
        }
        state
            .global_failures
            .retain(|at| now.0.saturating_sub(at.0) < GLOBAL_WINDOW_MS);
        if state.global_failures.len() >= GLOBAL_MAX_FAILURES {
            // Budget held by checks still in flight: refuse without locking,
            // the failures themselves set the lock when they settle.
            return Err(AuthError::Locked {
                retry_at: Timestamp(now.0.saturating_add(LOCKOUT_MS)),
            });
        }
        let failure = state.failures.entry(client.to_string()).or_default();
        if failure.attempts >= MAX_LOGIN_ATTEMPTS {
            return Err(AuthError::Locked {
                retry_at: Timestamp(now.0.saturating_add(LOCKOUT_MS)),
            });
        }
        failure.attempts += 1;
        state.global_failures.push(now);
        Ok(hash)
    }

    /// Run Argon2 for an admitted attempt, refunding it if the check errors.
    async fn verify_admitted(
        &self,
        client: &str,
        now: Timestamp,
        hash: &str,
        password: &str,
    ) -> Result<bool, AuthError> {
        match verify_password(hash.to_string(), password.to_string()).await {
            Ok(valid) => Ok(valid),
            Err(error) => {
                if let Ok(mut state) = self.lock() {
                    refund_attempt(&mut state, client, now);
                }
                Err(error)
            }
        }
    }

    /// Settle an admitted attempt: refund it on success, else enforce the lockouts.
    fn settle_attempt(
        &self,
        state: &mut AuthState,
        client: &str,
        now: Timestamp,
        valid: bool,
    ) -> Result<(), AuthError> {
        if valid {
            refund_attempt(state, client, now);
            state.failures.remove(client);
            return Ok(());
        }
        if state.global_failures.len() >= GLOBAL_MAX_FAILURES {
            let retry_at = Timestamp(now.0.saturating_add(LOCKOUT_MS));
            state.global_locked_until = Some(retry_at);
            // Rotated keys must not accumulate either.
            state.failures.clear();
            return Err(AuthError::Locked { retry_at });
        }
        let failure = state.failures.entry(client.to_string()).or_default();
        if failure.attempts >= MAX_LOGIN_ATTEMPTS {
            let retry_at = Timestamp(now.0.saturating_add(LOCKOUT_MS));
            failure.locked_until = Some(retry_at);
            Err(AuthError::Locked { retry_at })
        } else {
            Err(AuthError::InvalidCredentials {
                attempts_remaining: MAX_LOGIN_ATTEMPTS - failure.attempts,
            })
        }
    }

    /// Classify a valid machine or browser bearer token.
    pub fn authorize(&self, token: &str) -> Result<Option<CredentialKind>, AuthError> {
        if constant_time_eq(token, &self.machine_token) {
            return Ok(Some(CredentialKind::MachineToken));
        }
        Ok(self
            .use_session(token)?
            .map(|_| CredentialKind::BrowserSession))
    }

    /// Find the live session for `token`, renewing it if it is a device's.
    fn use_session(&self, token: &str) -> Result<Option<BrowserSession>, AuthError> {
        let hashed = token_hash(token);
        let now = (self.clock)();
        let mut state = self.lock()?;
        state
            .sessions
            .retain(|session| session.expires_at.0 > now.0);
        let Some(session) = state
            .sessions
            .iter_mut()
            .find(|session| constant_time_eq(&hashed, &session.token_sha256))
        else {
            return Ok(None);
        };
        let renew = session.device.is_some()
            && now
                .0
                .saturating_sub(session.renewed_at.unwrap_or(session.created_at).0)
                >= DEVICE_RENEW_AFTER_MS;
        if renew {
            session.renewed_at = Some(now);
            session.expires_at = Timestamp(now.0.saturating_add(DEVICE_LIFETIME_MS));
        }
        let found = session.clone();
        if renew {
            self.save_signed_in(&mut state);
        }
        Ok(Some(found))
    }

    /// The device sign-in `token` belongs to, as `(id, name)`; none for a
    /// browser, the machine token or an unknown token.
    pub fn device_of(&self, token: &str) -> Result<Option<(String, String)>, AuthError> {
        if constant_time_eq(token, &self.machine_token) {
            return Ok(None);
        }
        Ok(self
            .use_session(token)?
            .and_then(|session| Some((session.id, session.device?))))
    }

    /// Return expiry metadata for a valid browser session.
    pub fn session_info(&self, token: &str) -> Result<AuthSessionInfo, AuthError> {
        self.use_session(token)?
            .map(|session| AuthSessionInfo {
                expires_at: session.expires_at,
            })
            .ok_or(AuthError::InvalidSession)
    }

    /// Revoke one browser session.
    ///
    /// It ends at once. Succeeds only when a restart cannot bring it back;
    /// after a failure, the same call tries again.
    pub fn logout(&self, token: &str) -> Result<(), AuthError> {
        self.end_sessions(token, false)
    }

    /// Revoke every browser and `sentinal login` session ("Sign out
    /// everywhere"). `token` must be a valid session, or one whose end could
    /// not be saved.
    pub fn logout_all(&self, token: &str) -> Result<(), AuthError> {
        self.end_sessions(token, true)
    }

    fn end_sessions(&self, token: &str, everyone: bool) -> Result<(), AuthError> {
        let hashed = token_hash(token);
        let now = (self.clock)();
        let mut state = self.lock()?;
        state
            .sessions
            .retain(|session| session.expires_at.0 > now.0);
        let is_caller = |session: &BrowserSession| constant_time_eq(&hashed, &session.token_sha256);
        let retrying = state
            .unsaved_ends
            .iter()
            .any(|ended| constant_time_eq(&hashed, ended));
        if !retrying && !state.sessions.iter().any(is_caller) {
            return Err(AuthError::InvalidSession);
        }
        let (ended, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut state.sessions)
            .into_iter()
            .partition(|session| everyone || is_caller(session));
        state.sessions = kept;
        self.save_ends(&mut state, ended)
    }

    /// Persist sessions just ended in memory; see [`AuthManager::logout`].
    fn save_ends(
        &self,
        state: &mut AuthState,
        ended: Vec<BrowserSession>,
    ) -> Result<(), AuthError> {
        state
            .unsaved_ends
            .extend(ended.into_iter().map(|session| session.token_sha256));
        self.save(state).or_else(|error| {
            // Unwritable (a full disk, say) but removable: with no file, a
            // restart signs everyone out instead of bringing anyone back.
            self.remove_sessions_file().map_err(|_| error)?;
            state.unsaved_ends.clear();
            tracing::warn!(
                "could not write browser sessions; removed them, so a restart signs everyone out"
            );
            Ok(())
        })
    }

    /// Replace the owner password, revoke all sessions, and issue one replacement.
    pub async fn change_password(
        &self,
        session_token: &str,
        current_password: &str,
        new_password: &str,
    ) -> Result<AuthSession, AuthError> {
        self.session_info(session_token)?;
        validate_password(new_password)?;
        // The current-password check is a password oracle for anyone holding
        // a browser Session, so it spends the same budgets as login.
        let now = (self.clock)();
        let old_hash = self.admit_attempt(PASSWORD_CHANGE_CLIENT, now)?;
        let valid = self
            .verify_admitted(PASSWORD_CHANGE_CLIENT, now, &old_hash, current_password)
            .await?;
        {
            let mut state = self.lock()?;
            self.settle_attempt(&mut state, PASSWORD_CHANGE_CLIENT, now, valid)?;
        }
        let new_hash = hash_password(new_password.to_string()).await?;
        let mut state = self.lock()?;
        let hashed = token_hash(session_token);
        if state.password_hash.as_deref() != Some(old_hash.as_str())
            || !state
                .sessions
                .iter()
                .any(|session| constant_time_eq(&hashed, &session.token_sha256))
        {
            return Err(AuthError::InvalidSession);
        }
        persist_password_hash(&self.password_file, &new_hash)?;
        state.password_hash = Some(new_hash);
        state.sessions.clear();
        state.failures.clear();
        let session = self.issue_session(&mut state, None)?;
        // The old sessions cannot return even if this write fails: the file
        // on disk belongs to the old password.
        self.save_signed_in(&mut state);
        Ok(session)
    }

    fn issue_session(
        &self,
        state: &mut AuthState,
        device: Option<String>,
    ) -> Result<AuthSession, AuthError> {
        let now = (self.clock)();
        let lifetime = if device.is_some() {
            DEVICE_LIFETIME_MS
        } else {
            self.session_lifetime_ms
        };
        let expires_at = Timestamp(now.0.saturating_add(lifetime));
        let renewed_at = device.is_some().then_some(now);
        let token = random_hex_token()?;
        let id = random_hex_token()?[..16].to_string();
        state
            .sessions
            .retain(|session| session.expires_at.0 > now.0);
        state.sessions.push(BrowserSession {
            id,
            token_sha256: token_hash(&token),
            created_at: now,
            expires_at,
            device,
            renewed_at,
        });
        keep_newest(&mut state.sessions);
        Ok(AuthSession { token, expires_at })
    }

    /// Write the sessions file durably.
    fn save(&self, state: &mut AuthState) -> Result<(), AuthError> {
        let password = state
            .password_hash
            .as_deref()
            .map(token_hash)
            .ok_or(AuthError::SetupRequired)?;
        let bytes = serde_json::to_vec(&SessionsFile {
            version: SESSIONS_VERSION,
            password,
            sessions: state.sessions.clone(),
        })
        .map_err(|error| AuthError::SessionData {
            path: self.sessions_file.clone(),
            message: error.to_string(),
        })?;
        write_private_atomically(&self.sessions_file, &bytes)
            .and_then(|()| sync_directory(&self.sessions_file).map_err(|source| ("sync", source)))
            .map_err(|(operation, source)| AuthError::SessionFile {
                operation,
                path: self.sessions_file.clone(),
                source,
            })?;
        state.unsaved_ends.clear();
        Ok(())
    }

    fn remove_sessions_file(&self) -> std::io::Result<()> {
        match fs::remove_file(&self.sessions_file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => sync_directory(&self.sessions_file),
        }
    }

    /// After a sign-in: the session works either way; if it is not on disk
    /// it only ends at the next restart, as before X22.
    fn save_signed_in(&self, state: &mut AuthState) {
        if let Err(error) = self.save(state) {
            tracing::warn!(%error, "could not keep the new sign-in across restarts");
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, AuthState>, AuthError> {
        self.state.lock().map_err(|_| AuthError::StatePoisoned)
    }
}

/// Return an admitted attempt's charge to the per-client and global budgets.
fn refund_attempt(state: &mut AuthState, client: &str, now: Timestamp) {
    if let Some(index) = state.global_failures.iter().rposition(|at| at.0 == now.0) {
        state.global_failures.remove(index);
    }
    if let Some(failure) = state.failures.get_mut(client) {
        failure.attempts = failure.attempts.saturating_sub(1);
    }
}

/// A device name, trimmed: 1–64 characters, none of them control characters.
fn device_name(name: &str) -> Result<String, AuthError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AuthError::InvalidDeviceName {
            reason: "it is empty",
        });
    }
    if name.chars().count() > MAX_DEVICE_NAME_CHARS {
        return Err(AuthError::InvalidDeviceName {
            reason: "it is longer than 64 characters",
        });
    }
    if name.chars().any(char::is_control) {
        return Err(AuthError::InvalidDeviceName {
            reason: "it contains a control character",
        });
    }
    Ok(name.to_string())
}

fn validate_password(password: &str) -> Result<(), AuthError> {
    let length = password.len();
    if !(MIN_PASSWORD_BYTES..=MAX_PASSWORD_BYTES).contains(&length) {
        return Err(AuthError::InvalidPassword {
            reason: format!(
                "password must be between {MIN_PASSWORD_BYTES} and {MAX_PASSWORD_BYTES} bytes"
            ),
        });
    }
    Ok(())
}

async fn hash_password(password: String) -> Result<String, AuthError> {
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::encode_b64(&secure_random::<16>()?)
            .map_err(|error| AuthError::PasswordHash(error.to_string()))?;
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
            .map_err(|error| AuthError::PasswordHash(error.to_string()))
    })
    .await
    .map_err(|error| AuthError::HashTask(error.to_string()))?
}

async fn verify_password(hash: String, password: String) -> Result<bool, AuthError> {
    tokio::task::spawn_blocking(move || {
        let parsed =
            PasswordHash::new(&hash).map_err(|error| AuthError::PasswordHash(error.to_string()))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    })
    .await
    .map_err(|error| AuthError::HashTask(error.to_string()))?
}

fn load_password_hash(path: &Path) -> Result<Option<String>, AuthError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(AuthError::PasswordFile {
                operation: "read",
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let stored: PasswordFile =
        serde_json::from_str(&text).map_err(|error| AuthError::PasswordData {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
    PasswordHash::new(&stored.password_hash).map_err(|error| AuthError::PasswordData {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    Ok(Some(stored.password_hash))
}

fn persist_password_hash(path: &Path, password_hash: &str) -> Result<(), AuthError> {
    let bytes = serde_json::to_vec(&PasswordFile {
        password_hash: password_hash.to_string(),
    })
    .map_err(|error| AuthError::PasswordData {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    write_private_atomically(path, &bytes)
        .map_err(|(operation, source)| password_file_error(operation, path, source))
}

/// Write `bytes` to `path` as mode 0600: a temporary file, fsync, rename.
fn write_private_atomically(
    path: &Path,
    bytes: &[u8],
) -> Result<(), (&'static str, std::io::Error)> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| ("create parent", source))?;
    }
    let suffix = random_hex_token().map_err(|error| {
        (
            "name a temporary file for",
            std::io::Error::other(error.to_string()),
        )
    })?;
    let temp = path.with_extension(format!("tmp-{suffix}"));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let write_result = options
        .open(&temp)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()));
    if let Err(source) = write_result {
        let _ = fs::remove_file(&temp);
        return Err(("write", source));
    }
    if let Err(source) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(("replace", source));
    }
    Ok(())
}

/// Make a rename or removal of `path` last through a power loss.
fn sync_directory(path: &Path) -> std::io::Result<()> {
    match path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        Some(parent) => fs::File::open(parent)?.sync_all(),
        None => fs::File::open(".")?.sync_all(),
    }
}

/// `browser-sessions.json` beside the password file.
fn sessions_path(password_file: &Path) -> PathBuf {
    password_file.with_file_name(SESSIONS_FILE)
}

/// Hex SHA-256 of a bearer token.
fn token_hash(token: &str) -> String {
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Keep [`MAX_SESSIONS`]: the oldest browsers go first, so signing in many
/// browsers never signs a device out.
fn keep_newest(sessions: &mut Vec<BrowserSession>) {
    if sessions.len() > MAX_SESSIONS {
        sessions.sort_by_key(|session| (session.device.is_some(), session.created_at.0));
        let excess = sessions.len() - MAX_SESSIONS;
        sessions.drain(..excess);
    }
}

/// Sessions kept from before a restart. Anything unreadable means nobody
/// stays signed in; it never stops the daemon from starting.
fn load_sessions(path: &Path, password: &str, now: Timestamp) -> Vec<BrowserSession> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "could not read browser sessions; everyone signs in again");
            return Vec::new();
        }
    };
    let file: SessionsFile = match serde_json::from_str(&text) {
        Ok(file) => file,
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "browser sessions file is not valid; everyone signs in again");
            return Vec::new();
        }
    };
    if file.version != SESSIONS_VERSION {
        tracing::warn!(
            version = file.version,
            "unknown browser sessions format; everyone signs in again"
        );
        return Vec::new();
    }
    if !constant_time_eq(&file.password, password) {
        tracing::warn!("browser sessions belong to an earlier password; everyone signs in again");
        return Vec::new();
    }
    let mut sessions: Vec<BrowserSession> = file
        .sessions
        .into_iter()
        .filter(|session| {
            session.expires_at.0 > now.0
                && session.token_sha256.len() == 64
                && session
                    .token_sha256
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit())
        })
        .collect();
    keep_newest(&mut sessions);
    sessions
}

fn password_file_error(operation: &'static str, path: &Path, source: std::io::Error) -> AuthError {
    AuthError::PasswordFile {
        operation,
        path: path.to_path_buf(),
        source,
    }
}

fn system_time() -> Timestamp {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    Timestamp(i64::try_from(millis).unwrap_or(i64::MAX))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn removing_the_sessions_file_is_final_and_a_missing_one_is_fine() {
        let dir = std::env::temp_dir().join(format!("auth-remove-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let auth = AuthManager::load(&dir.join("auth.json"), "t".into()).unwrap();
        fs::write(&auth.sessions_file, "{}").unwrap();
        auth.remove_sessions_file().unwrap();
        assert!(!auth.sessions_file.exists());
        auth.remove_sessions_file().unwrap();
        fs::create_dir(&auth.sessions_file).unwrap();
        assert!(auth.remove_sessions_file().is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
