//! What `sentinal why` prints: the latest failed Command and its reason (6.6).

use crate::job_text::{plain, span};
use protocol::{ChangedOption, Command, CommandFailure};
use std::fmt::Write;

/// Commands looked through for a failure.
pub const LOOK_BACK: u32 = 500;

/// The newest failure in `commands`, which are newest first.
pub fn why(commands: &[Command]) -> String {
    // Exit 130 is a person's Ctrl-C, not a failure.
    let mut failures = commands.iter().filter_map(|command| {
        let exit_code = command.exit_code?;
        (exit_code != 0 && exit_code != 130).then_some((command, exit_code))
    });
    // `grep` that found nothing also ends with 1, but has no explanation.
    let failed = failures
        .clone()
        .find(|(command, _)| command.failure.is_some())
        .or_else(|| failures.next());
    let Some((command, exit_code)) = failed else {
        return "No failed Command in the recent history.\n".into();
    };
    let mut text = format!(
        "✗ {}\n  Exit {exit_code}{} · Session {}\n",
        plain(&command.text),
        command
            .finished_at
            .map(|at| format!(" after {}", span(at.0 - command.started_at.0)))
            .unwrap_or_default(),
        command.session_id.0
    );
    let Some(failure) = &command.failure else {
        text.push_str("  No reason was saved for this Command.\n");
        return text;
    };
    let _ = writeln!(text, "  {}", reason(failure));
    if let Some(proof) = &failure.proof {
        let _ = writeln!(text, "  │ {}", plain(proof));
    }
    if !failure.changed.is_empty() {
        let changed: Vec<String> = failure.changed.iter().map(option).collect();
        let _ = writeln!(
            text,
            "  Changed since it last worked: {}",
            plain(&changed.join(", "))
        );
    }
    text
}

fn reason(failure: &CommandFailure) -> String {
    let Some(phrase) = failure.reason.phrase() else {
        if failure.source == protocol::FailureSource::Model && failure.proof.is_some() {
            return "No known reason. Sentinal thinks this line shows why:".into();
        }
        return "The output does not say why.".into();
    };
    let mut letters = phrase.chars();
    let mut text: String = letters
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .chain(letters)
        .collect();
    if let Some(percent) = failure.memory_percent {
        let _ = write!(text, "; memory was at {percent} %");
    }
    text
}

/// `--batch-size 64 (was 32)`, `--compile (new)`, `--locked (removed)`.
fn option(changed: &ChangedOption) -> String {
    let name = &changed.option;
    let value = |value: &str| match value {
        "" => "without a value".to_string(),
        value => value.to_string(),
    };
    match (&changed.now, &changed.before) {
        (Some(now), Some(before)) => format!("{name} {} (was {})", value(now), value(before)),
        (Some(now), None) => format!("{name} {now}").trim_end().to_string() + " (new)",
        (None, _) => format!("{name} (removed)"),
    }
}
