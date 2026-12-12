//! CLI parsing, detach sequence, and terminal framing tests.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use clap::Parser;
use cli::{
    args::{Cli, Command},
    detach::DetachDetector,
    frame::{decode_terminal_frame, encode_terminal_frame},
};
use protocol::SessionId;
use std::path::Path;

#[test]
fn parses_list_command() {
    let cli = Cli::try_parse_from(["ta", "ls"]).unwrap();

    assert!(matches!(cli.command, Command::List { json: false, .. }));
}

#[test]
fn detach_takes_no_id_because_it_runs_inside_the_session() {
    // T1.6 (owner, 2026-11-21): `sentinal detach` works like Ctrl+J. It runs
    // inside the Session and the daemon tells that Session's terminals to let
    // go; naming another Session (the old, hanging form) is not accepted.
    assert!(matches!(
        Cli::try_parse_from(["sentinal", "detach"]).unwrap().command,
        cli::args::Command::Detach
    ));
    assert!(Cli::try_parse_from(["sentinal", "detach", "7"]).is_err());
    use clap::CommandFactory;
    let help = Cli::command().render_long_help().to_string();
    assert!(help.contains("Ctrl+J"));
    assert!(help.contains("sentinal detach"));
}

#[test]
fn read_commands_take_json() {
    // 6.0: every read command prints the API's own shapes with --json.
    let parse = |args: &[&str]| Cli::try_parse_from(args).unwrap().command;
    assert!(matches!(
        parse(&["sentinal", "ls", "--json"]),
        Command::List { json: true, .. }
    ));
    assert!(matches!(
        parse(&["sentinal", "status", "7", "--json"]),
        Command::Status { id: 7, json: true }
    ));
    assert!(matches!(
        parse(&["sentinal", "top", "--json"]),
        Command::Top { json: true, .. }
    ));
    assert!(matches!(
        parse(&["sentinal", "complete", "--json"]),
        Command::Complete { json: true, .. }
    ));
}

#[test]
fn parses_new_working_directory() {
    let cli = Cli::try_parse_from(["ta", "new", "--cwd", "/tmp/project"]).unwrap();

    assert!(matches!(
        cli.command,
        Command::New { cwd: Some(path) } if path == Path::new("/tmp/project")
    ));
}

#[test]
fn parses_attach_and_kill_session_ids() {
    let attach = Cli::try_parse_from(["ta", "attach", "42"]).unwrap();
    let kill = Cli::try_parse_from(["ta", "kill", "99"]).unwrap();

    assert!(matches!(attach.command, Command::Attach { id: 42 }));
    assert!(matches!(kill.command, Command::Kill { id: 99 }));
}

#[test]
fn parses_doctor_with_optional_install_paths() {
    let cli = Cli::try_parse_from([
        "sentinal",
        "doctor",
        "--prefix",
        "/opt/sentinal",
        "--config-dir",
        "/private/sentinal-config",
    ])
    .unwrap();

    assert!(matches!(
        cli.command,
        Command::Doctor { prefix: Some(prefix), config_dir: Some(config_dir), pilot: false, report: false, .. }
            if prefix == Path::new("/opt/sentinal")
                && config_dir == Path::new("/private/sentinal-config")
    ));
}

#[test]
fn parses_doctor_report_options_only_with_report() {
    let cli = Cli::try_parse_from([
        "sentinal", "doctor", "--report", "--range", "7d", "--output", "r.json",
    ])
    .unwrap();
    assert!(matches!(
        cli.command,
        Command::Doctor { report: true, range: Some(range), names: None, output: Some(output), .. }
            if range == "7d" && output == Path::new("r.json")
    ));
    assert!(Cli::try_parse_from(["sentinal", "doctor", "--range", "7d"]).is_err());
}

#[test]
fn parses_update_check_and_explicit_rollback() {
    let check = Cli::try_parse_from(["sentinal", "update", "--check"]).unwrap();
    assert!(matches!(
        check.command,
        Command::Update {
            check: true,
            rollback: None,
            prefix: None,
            result_file: None,
            yes: false
        }
    ));

    let rollback = Cli::try_parse_from([
        "sentinal",
        "update",
        "--rollback",
        "0.0.1",
        "--prefix",
        "/opt/sentinal",
        "--yes",
    ])
    .unwrap();
    assert!(matches!(
        rollback.command,
        Command::Update { check: false, rollback: Some(version), prefix: Some(prefix), result_file: None, yes: true }
            if version == "0.0.1" && prefix == Path::new("/opt/sentinal")
    ));
    assert!(Cli::try_parse_from(["sentinal", "update", "--check", "--rollback", "0.0.1"]).is_err());
}

#[test]
fn rejects_attach_without_session_id() {
    assert!(Cli::try_parse_from(["ta", "attach"]).is_err());
}

#[test]
fn control_j_detaches_without_forwarding_input() {
    let mut detector = DetachDetector::new();

    let result = detector.push(b"hello\x0a");

    assert_eq!(result.bytes, b"hello");
    assert!(result.detach);
}

#[test]
fn a_line_feed_inside_input_is_forwarded_not_a_detach() {
    let mut detector = DetachDetector::new();

    let result = detector.push(b"line one\x0aline two\x0a\r");

    assert_eq!(result.bytes, b"line one\x0aline two\x0a\r");
    assert!(!result.detach);
}

#[test]
fn a_bracketed_paste_ending_in_a_line_feed_is_forwarded() {
    let mut detector = DetachDetector::new();

    let first = detector.push(b"\x1b[200~echo one\x0a");
    let second = detector.push(b"echo two\x0a");
    let third = detector.push(b"\x1b[201~");
    let after = detector.push(b"\x0a");

    assert_eq!(first.bytes, b"\x1b[200~echo one\x0a");
    assert!(!first.detach);
    assert_eq!(second.bytes, b"echo two\x0a");
    assert!(!second.detach);
    assert!(!third.detach);
    assert!(after.detach, "Ctrl+J after the paste still detaches");
}

#[test]
fn enter_is_forwarded_without_detaching() {
    let mut detector = DetachDetector::new();

    let result = detector.push(b"hello\r");

    assert_eq!(result.bytes, b"hello\r");
    assert!(!result.detach);
}

#[test]
fn backspace_and_delete_are_forwarded_without_translation() {
    let mut detector = DetachDetector::new();

    let result = detector.push(b"\x08\x7f");

    assert_eq!(result.bytes, b"\x08\x7f");
    assert!(!result.detach);
}

#[test]
fn legacy_detach_sequence_is_removed_from_terminal_input() {
    let mut detector = DetachDetector::new();

    let first = detector.push(b"hello\x1c");
    let second = detector.push(b"dignored");

    assert_eq!(first.bytes, b"hello");
    assert!(!first.detach);
    assert!(second.bytes.is_empty());
    assert!(second.detach);
}

#[test]
fn control_backslash_not_followed_by_d_is_forwarded() {
    let mut detector = DetachDetector::new();

    let first = detector.push(b"\x1c");
    let second = detector.push(b"x");

    assert!(first.bytes.is_empty());
    assert_eq!(second.bytes, b"\x1cx");
    assert!(!second.detach);
}

#[test]
fn cli_terminal_frame_round_trips() {
    let encoded = encode_terminal_frame(SessionId(42), b"output");

    let (session_id, payload) = decode_terminal_frame(&encoded).unwrap();

    assert_eq!(session_id, SessionId(42));
    assert_eq!(payload, b"output");
}

#[test]
fn global_url_and_token_file_can_come_from_the_environment() {
    let parsed = Cli::try_parse_from(["sentinal", "ls"]).unwrap();
    assert_eq!(parsed.url, None);
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_sentinal"))
        .arg("ls")
        .env("SENTINAL_URL", "ws://127.0.0.1:9/api/v1/ws")
        .env("SENTINAL_TOKEN_FILE", "/nonexistent/sentinal-token")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("/nonexistent/sentinal-token"), "{stderr}");
}

#[test]
fn a_development_terminal_cannot_change_the_installed_sentinal() {
    use cli::app::refused_when_isolated as refused;
    let parse = |args: &[&str]| Cli::try_parse_from(args).unwrap().command;
    for args in [
        &["sentinal", "update"][..],
        &["sentinal", "setup"],
        &["sentinal", "release", "check"],
        &["sentinal", "auto", "status"],
        &["sentinal", "disconnect"],
        &["sentinal", "restart"],
    ] {
        assert!(refused(&parse(args)).is_some(), "{args:?}");
    }
    for args in [
        &["sentinal", "ls"][..],
        &["sentinal", "agent-guide"],
        &["sentinal", "status", "7"],
        &["sentinal", "diagnostics"],
    ] {
        assert!(refused(&parse(args)).is_none(), "{args:?}");
    }
}
