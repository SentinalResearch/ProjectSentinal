//! Single-user password authentication HTTP types.

use crate::Timestamp;
use serde::{Deserialize, Serialize};

/// Whether the daemon still needs its owner's password configured.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct AuthStatus {
    /// True until the owner bootstraps the first password.
    pub setup_required: bool,
}

/// Request to configure the single owner's first password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct AuthSetupRequest {
    /// New owner password.
    pub password: String,
}

/// Request to exchange the owner's password for a browser session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct AuthLoginRequest {
    /// Owner password.
    pub password: String,
    /// Sign in as a named device (an app on a phone or Mac) instead of a
    /// browser: the sign-in lasts 30 days from its last use and is listed
    /// under the owner's devices. 1–64 printable characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub device_name: Option<String>,
}

/// One device signed in as the owner (`AuthLoginRequest::device_name`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct DeviceSignIn {
    /// Random label naming this sign-in; never the token or its hash.
    pub id: String,
    /// The name the device gave when it signed in.
    pub name: String,
    /// When it signed in, Unix milliseconds.
    pub created_at: Timestamp,
    /// When it was last used, to the day, Unix milliseconds.
    pub last_active_at: Timestamp,
    /// When it ends unless used again, Unix milliseconds.
    pub expires_at: Timestamp,
}

/// The owner's signed-in devices, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct DeviceSignIns {
    /// Every device sign-in that has not ended.
    pub devices: Vec<DeviceSignIn>,
}

/// Request to replace the owner's password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct AuthChangePasswordRequest {
    /// Existing owner password.
    pub current_password: String,
    /// Replacement owner password.
    pub new_password: String,
}

/// Browser session issued after setup, login, or password change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct AuthSession {
    /// Random bearer token for the browser session.
    pub token: String,
    /// Absolute session expiry in Unix milliseconds.
    pub expires_at: Timestamp,
}

/// Metadata for a currently authenticated browser session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct AuthSessionInfo {
    /// Absolute session expiry in Unix milliseconds.
    pub expires_at: Timestamp,
}

/// Stable reason for an authentication request failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AuthFailureCode {
    /// The bootstrap machine token was missing or wrong.
    InvalidBootstrap,
    /// The supplied password was wrong.
    InvalidCredentials,
    /// Too many password attempts were made from one client address.
    Locked,
    /// A password must be configured before login.
    SetupRequired,
    /// A password was already configured.
    AlreadyConfigured,
    /// A new password did not meet the daemon's rules.
    InvalidPassword,
    /// The browser session token was missing, invalid, or expired.
    InvalidSession,
    /// A device name was empty, too long, or not printable.
    InvalidDeviceName,
    /// The daemon could not complete authentication safely.
    Internal,
}

/// Structured authentication error returned by the daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct AuthFailure {
    /// Machine-readable failure reason.
    pub code: AuthFailureCode,
    /// Human-readable failure detail.
    pub message: String,
    /// Password attempts left before lockout, when applicable.
    pub attempts_remaining: Option<u32>,
    /// Lockout end in Unix milliseconds, when applicable.
    pub retry_at: Option<Timestamp>,
}
