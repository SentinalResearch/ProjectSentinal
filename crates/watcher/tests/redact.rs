#![allow(clippy::unwrap_used)]
//! Milestone 5.S output search: secret-shaped values are hidden in results.

use watcher::redact::{command_line_shown, redact_secrets, MAX_COMMAND_SHOWN_CHARS};

#[test]
fn secret_shaped_values_are_replaced() {
    // Fake token-shaped values, assembled so no literal looks like a real key.
    let github = format!("token gh{}_{}", "p", "aBcDeFgHiJkLmNoPqRsTuVwXyZ0123456789");
    let tailscale = format!("tailscale up --auth-key {}-auth-k123-ABCDEF", "tskey");
    let cases = [
        (
            "export OPENAI_API_KEY=sk-proj-abc123def456ghi789",
            "export OPENAI_API_KEY=[redacted]",
        ),
        ("password: hunter2", "password: [redacted]"),
        ("DB_PASSWORD=\"Pa55 word\"", "DB_PASSWORD=[redacted]"),
        (
            "curl -H 'Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.e30.abc' x",
            "curl -H 'Authorization: Bearer [redacted]' x",
        ),
        (
            "git remote add origin https://oauth2:glpat-xyz@gitlab.com/t/r.git",
            "git remote add origin https://[redacted]@gitlab.com/t/r.git",
        ),
        (github.as_str(), "token [redacted]"),
        (
            "AWS key AKIAIOSFODNN7EXAMPLE in use",
            "AWS key [redacted] in use",
        ),
        (tailscale.as_str(), "tailscale up --auth-key [redacted]"),
        ("-----BEGIN OPENSSH PRIVATE KEY-----", "[redacted]"),
        ("slack xoxb-123-456-abcdef", "slack [redacted]"),
    ];
    for (line, expected) in cases {
        assert_eq!(redact_secrets(line), expected, "{line}");
    }
}

#[test]
fn ordinary_output_is_untouched() {
    for line in [
        "step 120/500 loss=0.81 lr=3e-4 | Saved checkpoint to runs/ckpt-120.pt",
        "RuntimeError: CUDA out of memory. Tried to allocate 2.00 GiB",
        "test result: ok. 12 passed; 0 failed",
        "commit 3f9c1a2b4d5e6f708192a3b4c5d6e7f8091a2b3c",
        "keyboard interrupt received",
    ] {
        assert_eq!(redact_secrets(line), line);
    }
}

fn shown(words: &[&str]) -> Option<String> {
    command_line_shown(
        &words
            .iter()
            .map(|word| (*word).to_string())
            .collect::<Vec<_>>(),
    )
}

#[test]
fn a_command_line_is_shown_without_its_secrets() {
    let cases: [(&[&str], &str); 6] = [
        (
            &["/usr/bin/python3", "train.py", "--config", "moe.yaml"],
            "python3 train.py --config moe.yaml",
        ),
        (
            &[
                "python",
                "train.py",
                "--wandb-api-key",
                "abc123",
                "--lr",
                "3e-4",
            ],
            "python train.py --wandb-api-key [redacted] --lr 3e-4",
        ),
        (&["serve", "--token=abc123"], "serve --token=[redacted]"),
        (
            &["serve", "--max-tokens", "512", "--tokenizer", "qwen"],
            "serve --max-tokens 512 --tokenizer qwen",
        ),
        // A flag without a value does not hide the option after it.
        (
            &["serve", "--use-token", "--port", "80"],
            "serve --use-token --port 80",
        ),
        (&["sh", "-c", "a\x1b[2J\nb"], "sh -c a [2J b"),
    ];
    for (words, expected) in cases {
        assert_eq!(shown(words).as_deref(), Some(expected));
    }
}

#[test]
fn a_shown_command_line_is_bounded_and_absent_when_empty() {
    assert_eq!(shown(&[]), None);
    assert_eq!(shown(&[""]), None);
    let long = shown(&["python", &"é".repeat(500)]).unwrap();
    assert_eq!(long.chars().count(), MAX_COMMAND_SHOWN_CHARS);
    assert!(long.ends_with('…'));
}
