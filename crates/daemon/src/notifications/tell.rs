//! Messages about a Machine's Jobs (J3.3). They name no Event and no Session,
//! so they are not in this Machine's journal; the control keeps its own.

use super::{
    delivery, presentation, NativeNotificationState, NotificationService, SendResult,
    RETRY_DELAYS_MS,
};
use protocol::{
    Event, EventId, EventKind, NotificationConfigurationState, NotificationFacts,
    NotificationIntent, SessionId, Timestamp,
};
use std::{sync::Arc, time::Duration};

/// Whether native Push can carry a message about Jobs; `None` when this Machine
/// sends no native Push at all.
pub type CanReach = Arc<dyn Fn() -> Option<bool> + Send + Sync>;

/// One thing to tell the owner about Jobs.
#[derive(Debug, Clone, PartialEq)]
pub struct JobMessage {
    /// Stands for it: the same key is delivered once.
    pub key: String,
    /// The Job or the model it is about.
    pub label: Option<String>,
    /// What there is to say.
    pub facts: NotificationFacts,
    /// Since when that is so.
    pub at: Timestamp,
}

impl NotificationService {
    /// Attach what knows whether native Push can carry a message about Jobs.
    pub fn with_reach(mut self, can_reach: CanReach) -> Self {
        self.can_reach = Some(can_reach);
        self
    }

    /// Whether a message about Jobs can leave this Machine.
    pub fn reaches(&self) -> bool {
        match self.can_reach.as_ref().and_then(|can| can()) {
            Some(native) => native,
            None => self.ntfy_configured(),
        }
    }

    pub(super) fn ntfy_configured(&self) -> bool {
        self.config
            .read()
            .is_ok_and(|value| value.state == NotificationConfigurationState::Configured)
    }

    /// Hand one message about Jobs to the way out that is set up.
    pub fn tell(&self, message: JobMessage) -> Result<(), String> {
        let identity = format!("{}:jobs:{}", self.machine_id.0, message.key);
        let intent = NotificationIntent {
            intent_id: format!("ni_{}", crate::link_crypto::sha256_hex(&identity)),
            event_id: EventId(0),
            session_id: SessionId(0),
            occurred_at: message.at,
            session_label: message.label,
            facts: message.facts,
        };
        intent.validate().map_err(|error| error.to_string())?;
        let native: Option<NativeNotificationState> = self
            .native_sink
            .as_ref()
            .map(|sink| sink(&intent, (self.clock)()))
            .transpose()?
            .flatten();
        if native.is_some() {
            return Ok(());
        }
        let Some(config) = self.config.read().ok().and_then(|read| read.config.clone()) else {
            return Ok(());
        };
        let Some(presentation) = presentation::render_jobs(
            &intent.facts,
            intent.session_label.as_deref(),
            &self.machine_name,
            (self.control_origin)().as_deref(),
        ) else {
            return Ok(());
        };
        let request = delivery::outbound(config, presentation);
        let sender = self.sender.clone();
        tokio::spawn(async move {
            for delay in RETRY_DELAYS_MS.iter().map(Some).chain([None]) {
                let result = sender(request.clone()).await;
                let again = !matches!(result, SendResult::Accepted | SendResult::ClientError);
                match delay.filter(|_| again) {
                    Some(ms) => {
                        tokio::time::sleep(Duration::from_millis(ms.unsigned_abs())).await;
                    }
                    None if result == SendResult::Accepted => return,
                    None => {
                        tracing::warn!(?result, "a message about Jobs was not delivered");
                        return;
                    }
                }
            }
        });
        Ok(())
    }

    /// How a Job of an approved list ended waits for the morning summary, or
    /// the owner would get both. A Job marked to ask first says it at once.
    pub(super) fn said_in_the_morning(&self, event: &Event) -> Result<bool, String> {
        if !matches!(
            event.kind,
            EventKind::CommandFinished { .. } | EventKind::ErrorDetected { .. }
        ) {
            return Ok(false);
        }
        let job = self
            .store
            .listed_job_of(event.session_id)
            .map_err(|error| error.to_string())?;
        if job.is_none_or(|job| job.spec.ask_first) || !self.reaches() {
            return Ok(false);
        }
        let (messages, _) = self
            .store
            .job_messages()
            .map_err(|error| error.to_string())?;
        Ok(messages.morning.is_some())
    }
}
