//! Q12: a running Command names an untitled Session.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use protocol::{
    command_label, CommandId, MachineId, ProjectedSession, Session, SessionId, SessionState,
    Timestamp,
};

#[test]
fn a_command_label_is_the_program_and_its_plain_words() {
    let cases = [
        ("python3 serve.py", Some("python3 serve.py")),
        (
            "  /usr/bin/python3   ./tools/serve.py --port 8765",
            Some("python3 serve.py"),
        ),
        ("npm run dev", Some("npm run dev")),
        ("cargo build --release", Some("cargo build")),
        ("python3 -m http.server", Some("python3")),
        ("./agent-demo-job.sh", Some("agent-demo-job.sh")),
        ("git commit -m 'secret words'", Some("git commit")),
        ("curl https://example.com/?key=abc", Some("curl")),
        ("TOKEN=abc ./run.sh", None),
        ("make a b c d e", Some("make a b")),
        ("", None),
        ("   ", None),
        ("$(whoami)", None),
        ("ls | grep x", Some("ls")),
    ];
    for (text, expected) in cases {
        assert_eq!(command_label(text).as_deref(), expected, "{text:?}");
    }
}

#[test]
fn a_label_is_short() {
    let long = format!("{} {}", "p".repeat(40), "q".repeat(40));
    let label = command_label(&long).unwrap();
    assert_eq!(label, "p".repeat(32));
}

fn running_session() -> Session {
    let mut session = Session::new(
        SessionId(4),
        MachineId("m".into()),
        "/bin/zsh",
        "/home/me/project",
        Timestamp(1),
    );
    session
        .transition(SessionState::Idle, Timestamp(2))
        .unwrap();
    session
        .transition(SessionState::Running, Timestamp(3))
        .unwrap();
    session.current_command = Some(CommandId(9));
    session.current_command_label = Some("python3 serve.py".into());
    session
}

#[test]
fn the_label_ends_with_the_command() {
    let mut session = running_session();
    session
        .transition(SessionState::Idle, Timestamp(4))
        .unwrap();
    assert_eq!(session.current_command_label, None);
}

#[test]
fn the_control_gets_only_a_label_that_passes_the_rules() {
    let session = running_session();
    let projected = ProjectedSession::from_session(&session);
    assert_eq!(
        projected.current_command_label.as_deref(),
        Some("python3 serve.py")
    );

    let mut unsafe_label = running_session();
    unsafe_label.current_command_label = Some("cat /etc/secret path".into());
    assert_eq!(
        ProjectedSession::from_session(&unsafe_label).current_command_label,
        None
    );
}

#[test]
fn older_rows_without_a_label_still_read() {
    let session = running_session();
    let mut json = serde_json::to_value(&session).unwrap();
    json.as_object_mut()
        .unwrap()
        .remove("current_command_label");
    let read: Session = serde_json::from_value(json).unwrap();
    assert_eq!(read.current_command_label, None);
}
