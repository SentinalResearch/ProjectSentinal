//! `sentinal why` (Milestone 6.6): what it accepts and prints.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use clap::Parser;
use cli::{
    args::{Cli, Command as CliCommand},
    why_text::why,
};
use protocol::Command;
use serde_json::{json, Value};

fn command(id: u64, exit_code: Option<i32>, failure: Value) -> Command {
    let mut value = json!({
        "id": id, "session_id": 7, "machine_id": "m", "text": "python train.py --batch-size 64",
        "cwd": "/work", "started_at": 0, "finished_at": exit_code.map(|_| 252_000),
        "exit_code": exit_code, "class": null
    });
    if !failure.is_null() {
        value["failure"] = failure;
    }
    serde_json::from_value(value).unwrap()
}

#[test]
fn the_session_is_optional() {
    for (words, expected) in [
        (vec!["sentinal", "why"], None),
        (vec!["sentinal", "why", "7"], Some(7)),
    ] {
        match Cli::try_parse_from(words).unwrap().command {
            CliCommand::Why { id } => assert_eq!(id, expected),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn the_newest_failure_is_explained() {
    let failure = json!({
        "reason": "OUT_OF_GPU_MEMORY", "source": "RULE", "proof": "CUDA out of\u{1b}[31m memory",
        "changed": [
            {"option": "--batch-size", "now": "64", "before": "32"},
            {"option": "--compile", "now": "", "before": null},
            {"option": "--seed", "now": null, "before": "1"}
        ]
    });
    let commands = [
        command(4, None, Value::Null),
        command(3, Some(130), Value::Null),
        // `grep` that found nothing.
        command(8, Some(1), Value::Null),
        command(2, Some(1), failure),
        command(1, Some(2), Value::Null),
    ];
    assert_eq!(
        why(&commands),
        "✗ python train.py --batch-size 64\n  Exit 1 after 4m · Session 7\n  Out of GPU memory\n  │ CUDA out of [31m memory\n  Changed since it last worked: --batch-size 64 (was 32), --compile (new), --seed (removed)\n"
    );
}

#[test]
fn it_says_so_when_there_is_no_reason_or_no_failure() {
    let unknown = json!({"reason": "UNKNOWN", "source": "RULE"});
    assert!(why(&[command(1, Some(4), unknown)]).contains("The output does not say why."));
    assert!(why(&[command(1, Some(4), Value::Null)]).contains("No reason was saved"));
    assert!(why(&[command(1, Some(0), Value::Null)]).contains("No failed Command"));
    let guess = json!({"reason": "UNKNOWN", "source": "MODEL", "proof": "quota reached"});
    let text = why(&[command(1, Some(4), guess)]);
    assert!(text.contains("Sentinal thinks this line shows why:\n  │ quota reached"));
    let killed = json!({"reason": "KILLED", "source": "RULE", "memory_percent": 97});
    assert!(why(&[command(1, Some(137), killed)]).contains("Killed; memory was at 97 %"));
}
