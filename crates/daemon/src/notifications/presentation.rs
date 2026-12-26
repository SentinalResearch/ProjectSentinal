//! Privacy-safe ntfy presentation derived only from structured Events.

use protocol::{
    EventKind, JobQuestionKind, MachineId, NotificationCategory, NotificationFacts, Resource,
    SessionId,
};

const MAX_LABEL_CHARS: usize = 48;
const MAX_TITLE_BYTES: usize = 100;
const MAX_BODY_BYTES: usize = 240;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Presentation {
    pub(super) category: NotificationCategory,
    pub(super) title: String,
    pub(super) body: String,
    pub(super) tag: &'static str,
    pub(super) priority: &'static str,
    pub(super) click: Option<String>,
}

pub(super) fn category(kind: &EventKind) -> Option<NotificationCategory> {
    match kind {
        EventKind::CommandFinished { exit_code: 0, .. } => Some(NotificationCategory::Completed),
        EventKind::CommandFinished { .. } => Some(NotificationCategory::Failed),
        EventKind::ErrorDetected { .. } => Some(NotificationCategory::Error),
        EventKind::WaitingForInput { .. } => Some(NotificationCategory::Waiting),
        EventKind::PossiblyStalled { .. } => Some(NotificationCategory::Stalled),
        EventKind::ResourceHigh { .. } => Some(NotificationCategory::ResourceHigh),
        EventKind::CheckpointCreated { .. } => Some(NotificationCategory::Checkpoint),
        EventKind::ProgressUpdated { .. } => Some(NotificationCategory::Progress),
        // 6.1: an AI coding agent finished a turn of work, under the
        // "finished" rule. A turn without tool calls was a chat reply.
        EventKind::AgentTurnFinished { tool_uses: 0 } => None,
        EventKind::AgentTurnFinished { .. } => Some(NotificationCategory::Completed),
        _ => None,
    }
}

pub(super) fn render(
    kind: &EventKind,
    machine: &str,
    session_title: Option<&str>,
    machine_id: &MachineId,
    session_id: SessionId,
    control_origin: Option<&str>,
) -> Option<Presentation> {
    let category = category(kind)?;
    let machine = safe_label(machine, "Machine");
    let fallback = format!("Session {}", session_id.0);
    let session = safe_label(session_title.unwrap_or(&fallback), &fallback);
    let (detail, tag, priority) = details(kind, category);
    let title = truncate_utf8(&format!("Sentinal · {machine}"), MAX_TITLE_BYTES);
    let body = truncate_utf8(&format!("{session} — {detail}"), MAX_BODY_BYTES);
    let click = control_origin.map(|origin| {
        let composite = format!("{}:{}", machine_id.0, session_id.0);
        format!(
            "{}/app/sessions/{}",
            origin.trim_end_matches('/'),
            percent_encode_component(&composite)
        )
    });
    Some(Presentation {
        category,
        title,
        body,
        tag,
        priority,
        click,
    })
}

pub(super) fn details(
    kind: &EventKind,
    category: NotificationCategory,
) -> (String, &'static str, &'static str) {
    match (category, kind) {
        (NotificationCategory::Completed, EventKind::AgentTurnFinished { tool_uses }) => {
            (agent_finished(*tool_uses), "robot_face", "default")
        }
        (NotificationCategory::Completed, EventKind::CommandFinished { exit_code, .. }) => (
            format!("completed (exit {exit_code})"),
            "white_check_mark",
            "default",
        ),
        (
            NotificationCategory::Failed,
            EventKind::CommandFinished {
                exit_code, reason, ..
            },
        ) => (protocol::failed_text(*exit_code, *reason), "x", "high"),
        (NotificationCategory::Error, _) => ("error detected".into(), "rotating_light", "high"),
        (NotificationCategory::Waiting, _) => {
            ("waiting for input".into(), "hourglass_flowing_sand", "high")
        }
        (NotificationCategory::Stalled, EventKind::PossiblyStalled { silent_for_ms }) => (
            format!("possibly stalled ({} min)", silent_for_ms.0 / 60_000),
            "warning",
            "default",
        ),
        (NotificationCategory::ResourceHigh, EventKind::ResourceHigh { resource, percent }) => (
            format!("{} usage high ({percent:.0}%)", resource_name(*resource)),
            "fire",
            "high",
        ),
        (NotificationCategory::Checkpoint, _) => {
            ("checkpoint created".into(), "floppy_disk", "low")
        }
        (
            NotificationCategory::Progress,
            EventKind::ProgressUpdated {
                current,
                total,
                unit,
            },
        ) => {
            let unit = safe_label(unit, "step");
            let value =
                total.map_or_else(|| current.to_string(), |total| format!("{current}/{total}"));
            (format!("{unit} {value}"), "chart_with_upwards_trend", "low")
        }
        _ => ("needs attention".into(), "warning", "default"),
    }
}

/// A message about Jobs as ntfy shows it. A tap opens the Jobs page.
pub(super) fn render_jobs(
    facts: &NotificationFacts,
    label: Option<&str>,
    machine: &str,
    control_origin: Option<&str>,
) -> Option<Presentation> {
    let asks = matches!(facts, NotificationFacts::JobAsks { .. });
    Some(Presentation {
        category: NotificationCategory::Jobs,
        title: truncate_utf8(
            &format!("Sentinal · {}", safe_label(machine, "Machine")),
            MAX_TITLE_BYTES,
        ),
        body: jobs_text(facts, label)?,
        tag: if asks { "question" } else { "clipboard" },
        priority: if asks { "high" } else { "default" },
        click: control_origin.map(|origin| {
            format!(
                "{}{}",
                origin.trim_end_matches('/'),
                crate::push::provider::JOBS_ROUTE
            )
        }),
    })
}

/// What a message about Jobs says, shared with native Push: counts and names,
/// never a command or a path. `None` for facts about a Session.
pub(crate) fn jobs_text(facts: &NotificationFacts, label: Option<&str>) -> Option<String> {
    let jobs = |count: u32| match count {
        1 => "1 job".to_string(),
        count => format!("{count} jobs"),
    };
    let text = match facts {
        NotificationFacts::JobsWaiting { ready, attention } => {
            let needs = match attention {
                0 => None,
                1 => Some("1 needs attention".to_string()),
                count => Some(format!("{count} need attention")),
            };
            match (ready, needs) {
                (0, needs) => format!("{}.", needs.unwrap_or_else(|| "No job is ready".into())),
                (ready, None) => {
                    format!("{} ready. Nothing starts until you say so.", jobs(*ready))
                }
                (ready, Some(needs)) => format!(
                    "{} ready, {needs}. Nothing starts until you say so.",
                    jobs(*ready)
                ),
            }
        }
        NotificationFacts::JobsReport {
            done,
            failed,
            running,
            unfinished,
            waiting,
            more_waiting,
        } => {
            let counts: Vec<String> = [
                (done, "done"),
                (failed, "failed"),
                (running, "still running"),
                (unfinished, "not finished"),
            ]
            .into_iter()
            .filter(|(count, _)| **count > 0)
            .map(|(count, word)| format!("{count} {word}"))
            .collect();
            let mut text = if counts.is_empty() {
                String::new()
            } else {
                format!("{}.", counts.join(", "))
            };
            if !waiting.is_empty() {
                let names: Vec<_> = waiting.iter().map(|name| safe_label(name, "Job")).collect();
                let more = match more_waiting {
                    0 => String::new(),
                    more => format!(" and {more} more"),
                };
                text = format!("{text} Waiting for you: {}{more}.", names.join(", "));
            }
            text.trim_start().to_string()
        }
        NotificationFacts::JobAsks { question } => format!(
            "{} — {}",
            safe_label(label.unwrap_or("A job"), "A job"),
            match question {
                JobQuestionKind::CheckpointUnknown => "is it safe to stop it now?",
                JobQuestionKind::DoesNotStop => "it was told to stop and still runs",
                JobQuestionKind::MakeRoom => "stop it, so that you can use this Machine?",
                JobQuestionKind::TimeLimit => "it reached its time limit. Stop it?",
            }
        ),
        NotificationFacts::MachineStillTaken { minutes } => format!(
            "Yours, and unused for {}. The queue waits until you press I'm done.",
            match (minutes / 60, minutes % 60) {
                (0, minutes) => format!("{minutes} min"),
                (hours, 0) => format!("{hours} h"),
                (hours, minutes) => format!("{hours} h {minutes} min"),
            }
        ),
        _ => return None,
    };
    Some(truncate_utf8(&text, MAX_BODY_BYTES))
}

/// "agent finished (4 tool calls)", shared with native Push.
pub(crate) fn agent_finished(tool_uses: u32) -> String {
    match tool_uses {
        1 => "agent finished (1 tool call)".into(),
        count => format!("agent finished ({count} tool calls)"),
    }
}

fn resource_name(resource: Resource) -> &'static str {
    match resource {
        Resource::Cpu => "CPU",
        Resource::Ram => "RAM",
        Resource::Gpu => "GPU",
        Resource::Vram => "VRAM",
        Resource::Disk => "disk",
    }
}

fn safe_label(value: &str, fallback: &str) -> String {
    let mut output = String::new();
    let mut pending_space = false;
    for character in value.trim().chars() {
        if character.is_control()
            || ('\u{202a}'..='\u{202e}').contains(&character)
            || ('\u{2066}'..='\u{2069}').contains(&character)
        {
            continue;
        }
        if character.is_whitespace() {
            pending_space = !output.is_empty();
            continue;
        }
        if pending_space && output.chars().count() < MAX_LABEL_CHARS {
            output.push(' ');
        }
        pending_space = false;
        if output.chars().count() >= MAX_LABEL_CHARS {
            break;
        }
        output.push(character);
    }
    if output.is_empty() {
        fallback.to_string()
    } else {
        output
    }
}

fn truncate_utf8(value: &str, maximum: usize) -> String {
    if value.len() <= maximum {
        return value.to_string();
    }
    let mut end = maximum;
    while !value.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    value[..end].trim_end().to_string()
}

fn percent_encode_component(value: &str) -> String {
    let mut output = String::new();
    for byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            output.push(*byte as char);
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    output
}
