//! Line answers to `[y/N]` questions and the HTTP question read (4.N).

#![allow(clippy::unwrap_used)]

use protocol::{
    ClientRequest, EventId, PromptKind, PromptOption, SessionId, SessionPrompt,
    MAX_SESSION_PROMPT_BYTES,
};
use serde_json::Value;

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/session_prompts.json")).unwrap()
}

#[test]
fn session_prompts_round_trip() {
    for name in ["line", "menu"] {
        let value = fixture()[name].clone();
        let prompt: SessionPrompt = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(prompt).unwrap(), value, "{name}");
    }
}

#[test]
fn a_prompt_is_capped_and_has_no_control_characters() {
    let line = SessionPrompt::new(EventId(1), Some("\x1b[31mok?\x07 [y/N]\r\n"), Vec::new());
    assert_eq!(line.kind, PromptKind::Line);
    assert_eq!(line.prompt.as_deref(), Some("[31mok? [y/N]"));

    let long = "é".repeat(MAX_SESSION_PROMPT_BYTES);
    let capped = SessionPrompt::new(EventId(2), Some(&long), Vec::new());
    let text = capped.prompt.unwrap();
    assert!(text.len() <= MAX_SESSION_PROMPT_BYTES);
    assert_eq!(
        text.len(),
        MAX_SESSION_PROMPT_BYTES,
        "cut on a character boundary"
    );

    let menu = SessionPrompt::new(
        EventId(3),
        Some("\n"),
        vec![PromptOption::new("Yes", "1").unwrap()],
    );
    assert_eq!(menu.kind, PromptKind::Menu);
    assert_eq!(menu.prompt, None, "only control characters is no text");
}

fn answer(option: Option<u8>, text: Option<&str>) -> ClientRequest {
    ClientRequest::AnswerPrompt {
        session_id: SessionId(1),
        event_id: EventId(2),
        option,
        text: text.map(str::to_string),
        submit: true,
    }
}

#[test]
fn an_answer_is_one_option_or_one_short_line() {
    assert!(answer(Some(0), None).validate().is_ok());
    assert!(answer(None, Some("y")).validate().is_ok());
    assert!(answer(None, None).validate().is_err());
    assert!(answer(Some(0), Some("y")).validate().is_err());
    assert!(
        answer(None, Some("y\n")).validate().is_err(),
        "Enter is `submit`"
    );
    assert!(answer(None, Some("\x03")).validate().is_err());
    assert!(answer(None, Some(&"y".repeat(257))).validate().is_err());
}

#[test]
fn a_menu_answer_from_an_older_client_still_reads() {
    let request: ClientRequest = serde_json::from_value(serde_json::json!({
        "type": "ANSWER_PROMPT", "session_id": 1, "event_id": 2, "option": 1
    }))
    .unwrap();
    assert_eq!(request, answer(Some(1), None).with_submit(false));
}

trait WithSubmit {
    fn with_submit(self, submit: bool) -> Self;
}

impl WithSubmit for ClientRequest {
    fn with_submit(self, value: bool) -> Self {
        match self {
            ClientRequest::AnswerPrompt {
                session_id,
                event_id,
                option,
                text,
                ..
            } => ClientRequest::AnswerPrompt {
                session_id,
                event_id,
                option,
                text,
                submit: value,
            },
            other => other,
        }
    }
}
