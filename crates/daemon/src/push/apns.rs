//! Apple Push Notification service for the Sentinal iPhone app
//! (`docs/NATIVE_APP_DESIGN.md` §3).
//!
//! APNs is one more fan-out target behind the same intents, queue and
//! journal as Web Push. The control alone holds the `.p8` auth key; it signs a
//! short-lived provider token in memory and never logs it. A push carries the
//! same bounded title and body as a Web Push one, plus where to open: never
//! terminal output, prompt text, Commands, paths or credentials.

use super::{
    delivery::PushSendResult,
    provider::{BuiltPushRequest, PushPriority, SafePushPayload},
};
use protocol::{MachineId, NotificationCategory, PushProvider, SessionId, Timestamp};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use web_push_native::jwt_simple::prelude::{Claims, Duration, ECDSAP256KeyPairLike, ES256KeyPair};

/// Apple's production APNs host (App Store and TestFlight builds).
pub const PRODUCTION_HOST: &str = "api.push.apple.com";
/// Apple's development APNs host (builds run from Xcode).
pub const SANDBOX_HOST: &str = "api.sandbox.push.apple.com";
/// The key file's name in the control's owner-only config directory.
pub const KEY_FILE: &str = "push-apns.p8";
/// The notification category whose actions answer a waiting question.
pub const WAITING_CATEGORY: &str = "SENTINAL_WAITING";

const MAX_KEY_FILE_BYTES: u64 = 4 * 1024;
const MAX_PAYLOAD_BYTES: usize = 4 * 1024;
/// Apple accepts one provider token for up to an hour and refuses a new one
/// more often than every 20 minutes; 50 minutes sits between.
const TOKEN_LIFETIME_MS: i64 = 50 * 60 * 1_000;
/// A push Apple could not deliver within an hour is stale: drop it.
const EXPIRY_SECONDS: i64 = 60 * 60;

/// Which APNs host the app's build registers with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApnsEnvironment {
    /// Development builds installed from Xcode.
    Sandbox,
    /// TestFlight and App Store builds.
    Production,
}

impl ApnsEnvironment {
    /// The fixed APNs host for this environment.
    pub fn host(self) -> &'static str {
        match self {
            Self::Sandbox => SANDBOX_HOST,
            Self::Production => PRODUCTION_HOST,
        }
    }
}

/// The control's APNs settings: `[control.apns]` plus the key file beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApnsSettings {
    /// Owner-only `push-apns.p8` in the config directory.
    pub key_file: PathBuf,
    /// The key's 10-character ID from the Apple Developer account.
    pub key_id: String,
    /// The 10-character Apple Developer Team ID.
    pub team_id: String,
    /// The app's bundle ID, sent as `apns-topic`.
    pub bundle_id: String,
    /// Sandbox or production APNs.
    pub environment: ApnsEnvironment,
    /// Daemon owner UID; the key file must belong to it.
    pub owner_uid: u32,
}

/// Secret-free failure loading the key or signing a provider token.
#[derive(Debug, thiserror::Error)]
pub enum ApnsKeyError {
    /// The key file is missing, unsafe, or unreadable.
    #[error("APNs key '{}' {reason}", path.display())]
    File {
        /// Key file path.
        path: PathBuf,
        /// Secret-free reason.
        reason: String,
    },
    /// The provider token could not be signed.
    #[error("APNs provider token could not be signed")]
    Signing,
}

/// The `.p8` auth key, loaded only on the control.
pub struct ApnsKey {
    pair: ES256KeyPair,
}

impl std::fmt::Debug for ApnsKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ApnsKey([redacted])")
    }
}

impl ApnsKey {
    /// Load a regular, non-symlinked, owner-only `0600` PKCS#8 PEM key.
    pub fn load(path: &Path, owner_uid: u32) -> Result<Self, ApnsKeyError> {
        let fail = |reason: &str| ApnsKeyError::File {
            path: path.to_path_buf(),
            reason: reason.to_string(),
        };
        let metadata = fs::symlink_metadata(path).map_err(|_| fail("could not be read"))?;
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(fail("must be a regular file, not a link"));
        }
        if metadata.uid() != owner_uid {
            return Err(fail("is owned by another user"));
        }
        if metadata.permissions().mode() & 0o777 != 0o600 {
            return Err(fail("must have mode 0600"));
        }
        if metadata.len() > MAX_KEY_FILE_BYTES {
            return Err(fail("is larger than 4096 bytes"));
        }
        let text = fs::read_to_string(path).map_err(|_| fail("could not be read"))?;
        let pair = ES256KeyPair::from_pem(text.trim())
            .map_err(|_| fail("is not an ES256 (.p8) private key"))?;
        Ok(Self { pair })
    }
}

/// Signs provider tokens and reuses each one for 50 minutes.
#[derive(Clone)]
pub struct ApnsSigner {
    pair: Arc<ES256KeyPair>,
    key_id: String,
    team_id: String,
    cached: Arc<Mutex<Option<(Timestamp, String)>>>,
}

impl std::fmt::Debug for ApnsSigner {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ApnsSigner")
            .field("key_id", &self.key_id)
            .field("team_id", &self.team_id)
            .finish_non_exhaustive()
    }
}

impl ApnsSigner {
    /// A signer for one key, Key ID and Team ID.
    pub fn new(key: ApnsKey, key_id: &str, team_id: &str) -> Self {
        Self {
            pair: Arc::new(key.pair.with_key_id(key_id)),
            key_id: key_id.to_string(),
            team_id: team_id.to_string(),
            cached: Arc::new(Mutex::new(None)),
        }
    }

    /// The provider token for `now`: the cached one while it is under 50
    /// minutes old, otherwise a freshly signed one.
    pub fn bearer(&self, now: Timestamp) -> Result<String, ApnsKeyError> {
        let mut cached = self.cached.lock().map_err(|_| ApnsKeyError::Signing)?;
        if let Some((issued, token)) = cached.as_ref() {
            let age = now.0.saturating_sub(issued.0);
            if (0..TOKEN_LIFETIME_MS).contains(&age) {
                return Ok(token.clone());
            }
        }
        let mut claims = Claims::create(Duration::from_secs(0));
        claims.issued_at = Some(Duration::from_secs(
            u64::try_from(now.0.max(0) / 1_000).unwrap_or(0),
        ));
        claims.expires_at = None;
        claims.invalid_before = None;
        claims.issuer = Some(self.team_id.clone());
        let token = self.pair.sign(claims).map_err(|_| ApnsKeyError::Signing)?;
        *cached = Some((now, token.clone()));
        Ok(token)
    }
}

/// Where a push opens: the Session that asked, never anything it printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApnsRoute {
    /// Worker Machine.
    pub machine_id: MachineId,
    /// Session on that Machine.
    pub session_id: SessionId,
    /// The Event that caused the push.
    pub event_id: protocol::EventId,
}

/// Build one APNs alert request for one device token.
pub fn build_request(
    settings: &ApnsSettings,
    bearer: &str,
    device_token: &str,
    payload: &SafePushPayload,
    machine_id: &MachineId,
    route: Option<&ApnsRoute>,
    now: Timestamp,
) -> Result<BuiltPushRequest, &'static str> {
    if device_token.is_empty() || !device_token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("device token is not hex");
    }
    let mut aps = serde_json::json!({
        "alert": { "title": payload.title, "body": payload.body },
        "thread-id": machine_id.0,
        "interruption-level": match payload.priority {
            PushPriority::High => "time-sensitive",
            PushPriority::Default => "active",
            PushPriority::Low => "passive",
        },
    });
    if payload.priority == PushPriority::High {
        aps["sound"] = "default".into();
    }
    if payload.category == NotificationCategory::Waiting {
        aps["category"] = WAITING_CATEGORY.into();
        // Lets the phone fetch the question itself over Tailscale.
        aps["mutable-content"] = 1.into();
    }
    let mut content = serde_json::json!({ "aps": aps });
    if let Some(route) = route {
        content["route"] = serde_json::json!({
            "machine_id": route.machine_id.0,
            "session_id": route.session_id.0,
            "event_id": route.event_id.0,
        });
    }
    let body = serde_json::to_vec(&content).map_err(|_| "payload could not be encoded")?;
    if body.len() > MAX_PAYLOAD_BYTES {
        return Err("payload exceeds 4096 bytes");
    }
    let host = settings.environment.host();
    let expiration = now.0 / 1_000 + EXPIRY_SECONDS;
    let priority = if payload.priority == PushPriority::Low {
        "5"
    } else {
        "10"
    };
    Ok(BuiltPushRequest::new(
        PushProvider::Apns,
        format!(
            "https://{host}/3/device/{}",
            device_token.to_ascii_lowercase()
        ),
        host.to_string(),
        vec![
            ("authorization".into(), format!("bearer {bearer}")),
            ("apns-topic".into(), settings.bundle_id.clone()),
            ("apns-push-type".into(), "alert".into()),
            ("apns-priority".into(), priority.into()),
            ("apns-expiration".into(), expiration.to_string()),
            ("content-type".into(), "application/json".into()),
        ],
        body,
    ))
}

/// Map Apple's answer to the shared retry classes. `410 Unregistered`, and
/// `400` with `BadDeviceToken` or `DeviceTokenNotForTopic`, mean the token is
/// gone: the device stops getting pushes, as an expired browser does.
pub fn classify_response(status: u16, body: &str, retry_after: Option<u64>) -> PushSendResult {
    let reason = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| value["reason"].as_str().map(str::to_string))
        .unwrap_or_default();
    match status {
        200..=299 => PushSendResult::Accepted,
        410 => PushSendResult::Expired,
        400 if matches!(reason.as_str(), "BadDeviceToken" | "DeviceTokenNotForTopic") => {
            PushSendResult::Expired
        }
        413 => PushSendResult::PayloadTooLarge,
        429 => PushSendResult::RateLimited(retry_after),
        500..=599 => PushSendResult::ServerError,
        _ => PushSendResult::ClientError,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use web_push_native::jwt_simple::prelude::{ECDSAP256PublicKeyLike, NoCustomClaims};

    #[test]
    fn apples_answers_map_to_the_shared_retry_classes() {
        assert_eq!(classify_response(200, "", None), PushSendResult::Accepted);
        assert_eq!(
            classify_response(410, r#"{"reason":"Unregistered"}"#, None),
            PushSendResult::Expired
        );
        assert_eq!(
            classify_response(400, r#"{"reason":"BadDeviceToken"}"#, None),
            PushSendResult::Expired
        );
        assert_eq!(
            classify_response(400, r#"{"reason":"DeviceTokenNotForTopic"}"#, None),
            PushSendResult::Expired
        );
        assert_eq!(
            classify_response(400, r#"{"reason":"BadTopic"}"#, None),
            PushSendResult::ClientError
        );
        // On APNs a 404 is a wrong path, not a gone device.
        assert_eq!(
            classify_response(404, "", None),
            PushSendResult::ClientError
        );
        assert_eq!(
            classify_response(403, r#"{"reason":"ExpiredProviderToken"}"#, None),
            PushSendResult::ClientError
        );
        assert_eq!(
            classify_response(413, "", None),
            PushSendResult::PayloadTooLarge
        );
        assert_eq!(
            classify_response(429, "", Some(7)),
            PushSendResult::RateLimited(Some(7))
        );
        assert_eq!(
            classify_response(503, "", None),
            PushSendResult::ServerError
        );
    }

    #[test]
    fn a_provider_token_is_reused_for_50_minutes_then_signed_again() {
        let pair = ES256KeyPair::generate();
        let public = pair.public_key();
        let signer = ApnsSigner::new(ApnsKey { pair }, "ABC123DEFG", "TEAM123456");
        let first = signer.bearer(Timestamp(1_000_000)).unwrap();
        assert_eq!(
            signer.bearer(Timestamp(1_000_000 + 49 * 60_000)).unwrap(),
            first
        );
        let renewed = signer.bearer(Timestamp(1_000_000 + 50 * 60_000)).unwrap();
        assert_ne!(renewed, first);
        let metadata =
            web_push_native::jwt_simple::token::Token::decode_metadata(&renewed).unwrap();
        assert_eq!(metadata.algorithm(), "ES256");
        assert_eq!(metadata.key_id(), Some("ABC123DEFG"));
        let claims = public
            .verify_token::<NoCustomClaims>(&renewed, None)
            .unwrap();
        assert_eq!(claims.issuer.as_deref(), Some("TEAM123456"));
        assert_eq!(
            claims.issued_at.map(|at| at.as_secs()),
            Some((1_000_000 + 50 * 60_000) / 1_000)
        );
        assert!(claims.expires_at.is_none());
    }
}
