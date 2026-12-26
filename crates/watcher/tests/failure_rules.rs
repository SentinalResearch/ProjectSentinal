//! The rules against failures that really happened (6.6). `seen.json` was used
//! to write the rules; `unseen.json` only to measure them. Do not tune on it.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use protocol::FailureReason;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    name: String,
    command: String,
    exit_code: i32,
    lines: Vec<String>,
    /// 1-based lines that prove the cause; none when the output does not say.
    proof: Vec<usize>,
}

struct Score {
    named: usize,
    right: usize,
    with_cause: usize,
    wrong: Vec<String>,
    silent: Vec<String>,
}

fn score(file: &str) -> Score {
    let path = format!(
        "{}/tests/fixtures/failures/{file}",
        env!("CARGO_MANIFEST_DIR")
    );
    let cases: Vec<Case> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut score = Score {
        named: 0,
        right: 0,
        with_cause: 0,
        wrong: Vec::new(),
        silent: Vec::new(),
    };
    for case in cases {
        score.with_cause += usize::from(!case.proof.is_empty());
        let label = format!("{} `{}`", case.name, case.command);
        let failure = watcher::failure::explain(&case.command, case.exit_code, &case.lines);
        let Some(proof) = failure.as_ref().and_then(|found| found.proof.clone()) else {
            if !case.proof.is_empty() {
                score.silent.push(label);
            }
            continue;
        };
        score.named += 1;
        let right = case
            .proof
            .iter()
            .any(|line| watcher::redact::redact_secrets(case.lines[line - 1].trim()) == proof);
        if right {
            score.right += 1;
        } else {
            score.wrong.push(format!("{label} -> {proof}"));
        }
        assert_ne!(failure.unwrap().reason, FailureReason::Unknown);
    }
    score
}

fn report(file: &str, score: &Score, show: bool) {
    println!(
        "{file}: {} of {} named lines right; {} of the {} failures with a cause named",
        score.right,
        score.named,
        score.with_cause - score.silent.len(),
        score.with_cause
    );
    if show {
        println!("wrong: {:#?}\nsilent: {:#?}", score.wrong, score.silent);
    }
}

#[test]
fn seen_failures_name_the_right_line() {
    let score = score("seen.json");
    report("seen", &score, true);
    assert!(score.wrong.is_empty(), "{:#?}", score.wrong);
}

#[test]
fn at_least_95_percent_of_named_lines_are_right_on_unseen_failures() {
    let score = score("unseen.json");
    report("unseen", &score, false);
    assert!(score.right * 100 >= score.named * 95);
}
