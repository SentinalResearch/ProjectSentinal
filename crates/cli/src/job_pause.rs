//! `sentinal job pause`, `resume`, `answer`, `take` and `give-back` (J4).

use crate::{
    client::DaemonClient,
    job_args::{Answer, Asked},
    job_command::{ask, ask_all, pick, JobCommandError},
    job_text::{gigabytes, plain, span},
};
use protocol::{
    ClientRequest, Job, JobAnswer, JobId, JobQuestion, JobQueue, JobState, MachineUseState,
    PauseHow, Timestamp,
};
use std::{fmt::Write as _, io::Write};

/// Send the owner's answer to the question that is open now.
pub(crate) async fn answer(
    client: &mut DaemonClient,
    asked: Asked,
    answer: Answer,
) -> Result<(), JobCommandError> {
    let (jobs, queue) = ask_all(client, ClientRequest::ListJobs).await?;
    let answer = answer.wire();
    let request = match asked {
        Asked::Job(id) => {
            let question_id = open(pick(jobs, id)?.question.as_ref(), answer)?;
            ClientRequest::AnswerJob {
                job_id: JobId(id),
                question_id,
                answer,
            }
        }
        Asked::Model => {
            let in_use = queue.and_then(|queue| queue.in_use);
            let question = in_use.as_ref().and_then(|in_use| in_use.question.as_ref());
            ClientRequest::AnswerMachineUse {
                question_id: open(question, answer)?,
                answer,
            }
        }
    };
    ask(client, request).await?;
    Ok(())
}

fn open(question: Option<&JobQuestion>, answer: JobAnswer) -> Result<u64, JobCommandError> {
    let Some(question) = question else {
        return Err(JobCommandError::Refused("no question is open".into()));
    };
    if question.answers.contains(&answer) {
        return Ok(question.id);
    }
    Err(JobCommandError::Usage(format!(
        "the answers to that question are {}",
        words(question)
    )))
}

/// Take the Machine from its queue, or give it back.
pub(crate) async fn hand_over(
    client: &mut DaemonClient,
    take: bool,
    out: &mut dyn Write,
) -> Result<(), JobCommandError> {
    let request = if take {
        ClientRequest::TakeMachine
    } else {
        ClientRequest::GiveBackMachine
    };
    let (jobs, queue) = ask_all(client, request).await?;
    let said = queue
        .as_ref()
        .map_or(String::new(), |queue| in_use(queue, &jobs));
    let _ = if said.is_empty() {
        writeln!(out, "This Machine is the queue's.")
    } else {
        write!(out, "{said}")
    };
    Ok(())
}

/// Who has the Machine, and what it waits for; empty when the queue has it.
pub(crate) fn in_use(queue: &JobQueue, jobs: &[Job]) -> String {
    let Some(in_use) = &queue.in_use else {
        return String::new();
    };
    let mut text = String::from(match in_use.state {
        MachineUseState::Clearing => "Making room for you. The queue starts nothing.\n",
        MachineUseState::Yours => {
            "This Machine is yours. The queue starts nothing until: sentinal job give-back\n"
        }
        MachineUseState::GivingBack => "Giving this Machine back to the queue.\n",
    });
    if let Some(model) = in_use.model {
        let _ = writeln!(text, "Your model: sentinal attach {}", model.0);
    }
    for note in &in_use.notes {
        let _ = writeln!(text, "{}", plain(note));
    }
    if let Some(question) = &in_use.question {
        text += &asks(question, "model");
    }
    for job in jobs {
        if let Some(question) = &job.question {
            text += &asks(question, &job.id.to_string());
        }
    }
    text
}

fn asks(question: &JobQuestion, who: &str) -> String {
    let mut text = String::new();
    for line in &question.text {
        let _ = writeln!(text, "  {}", plain(line));
    }
    let _ = writeln!(
        text,
        "  Answer: sentinal job answer {who} {}",
        words(question)
    );
    text
}

fn words(question: &JobQuestion) -> String {
    let words: Vec<_> = question
        .answers
        .iter()
        .map(|answer| Answer::of(*answer).word())
        .collect();
    words.join(" | ")
}

/// The lines about pausing in `sentinal job status`.
pub(crate) fn details(job: &Job, now: Timestamp) -> Vec<(&'static str, String)> {
    let mut lines = Vec::new();
    if let Some(resume) = &job.spec.resume {
        lines.push(("Resumes", resume.clone()));
    }
    if let Some(folder) = &job.spec.checkpoints {
        lines.push(("Saves in", folder.clone()));
    }
    if let Some(pause) = &job.pause {
        if let Some(checkpoint) = pause
            .checkpoint
            .as_ref()
            .filter(|_| job.spec.resume.is_some())
        {
            let age = span(now.0 - checkpoint.saved_at.0);
            lines.push(("Saved", format!("{}, {age} ago", checkpoint.path)));
        }
        if let Some(bytes) = pause.holds_bytes.filter(|_| pause.how == PauseHow::Freeze) {
            lines.push(("Keeps", format!("{} of GPU memory", gigabytes(bytes))));
        }
    }
    for option in &job.pause_options {
        let lost = option
            .loses_ms
            .map_or("lost work not known".into(), |ms| match ms {
                0 => "loses nothing".into(),
                ms => format!("loses up to {}", span(ms)),
            });
        lines.push((
            "Pause",
            match option.how {
                PauseHow::AfterCheckpoint => {
                    let wait = option
                        .ready_in_ms
                        .map_or("time not known".into(), |ms| match ms {
                            0..60_000 => "in less than a minute".into(),
                            ms => format!("in about {}", span(ms)),
                        });
                    format!(
                        "sentinal job pause {} · after a checkpoint, {wait}, {lost}",
                        job.id
                    )
                }
                PauseHow::Now => format!("sentinal job pause {} --now · {lost}", job.id),
                PauseHow::Freeze => {
                    let keeps = option.keeps_bytes.map_or("its memory".into(), |bytes| {
                        format!("{} of GPU memory", gigabytes(bytes))
                    });
                    format!("sentinal job pause {} --freeze · keeps {keeps}", job.id)
                }
            },
        ));
    }
    if job.state == JobState::Paused && !job.needs_accept {
        lines.push(("Go on", format!("sentinal job resume {}", job.id)));
    }
    if let Some(question) = &job.question {
        lines.extend(question.text.iter().map(|line| ("Asks", line.clone())));
        let words = words(question);
        lines.push(("Answer", format!("sentinal job answer {} {words}", job.id)));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::{JobQuestionKind, JobSpec, MachineUse, PauseOption};

    #[test]
    fn a_question_names_the_command_that_answers_it() {
        let mut job = Job::new(JobSpec::default(), Timestamp(0));
        job.id = JobId(7);
        job.state = JobState::Running;
        job.pause_options = vec![PauseOption {
            how: PauseHow::Now,
            loses_ms: Some(25 * 60_000),
            ready_in_ms: None,
            keeps_bytes: None,
        }];
        job.question = Some(JobQuestion {
            id: 9,
            kind: JobQuestionKind::MakeRoom,
            text: vec!["You want this Machine\x1b[2J.".into()],
            answers: vec![JobAnswer::KeepRunning, JobAnswer::StopNow],
        });
        let lines = details(&job, Timestamp(0));
        assert_eq!(
            lines[0].1,
            "sentinal job pause 7 --now · loses up to 25m".to_owned()
        );
        assert_eq!(
            lines[2].1,
            "sentinal job answer 7 keep-running | stop-now".to_owned()
        );
        let queue = JobQueue {
            in_use: Some(MachineUse::new(Timestamp(0))),
            ..JobQueue::default()
        };
        let text = in_use(&queue, std::slice::from_ref(&job));
        assert!(text.contains("answer 7 keep-running | stop-now"), "{text}");
        assert!(!text.contains('\x1b'));
        assert!(open(job.question.as_ref(), JobAnswer::End).is_err());
        assert_eq!(
            open(job.question.as_ref(), JobAnswer::StopNow).ok(),
            Some(9)
        );
    }
}
