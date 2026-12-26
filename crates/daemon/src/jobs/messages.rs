//! What this Machine writes to the owner about its Jobs (J3.3): a word in the
//! evening, a summary in the morning, open questions, and one reminder.

use super::{JobError, Jobs};
use crate::{audit::InputSource, notifications::JobMessage};
use jiff::{civil::Time, tz::TimeZone, ToSpan};
use protocol::{
    notification::MAX_NAMED_JOBS, Job, JobList, JobMessages, JobQuestion, JobState, MachineUse,
    NotificationFacts, Timestamp,
};

const DAY_MS: i64 = 24 * 60 * 60_000;
/// A word in the evening that is later than this helps nobody.
const EVENING_MS: i64 = 30 * 60_000;
/// The Machine may have slept at the hour of the summary.
const MORNING_MS: i64 = 4 * 60 * 60_000;
/// An approved list ends within this time.
const LONGEST_MS: i64 = 7 * DAY_MS;
/// An owner who sits in front of the page answers sooner than this.
const UNSEEN_MS: i64 = 30_000;
const MAX_NAME_CHARS: usize = 48;

impl Jobs {
    /// Choose when to write to the owner.
    pub(super) async fn set_messages(
        &self,
        messages: JobMessages,
        by: &InputSource,
    ) -> Result<(), JobError> {
        let _one = self.changing.lock().await;
        self.store.set_job_messages(&messages)?;
        self.record_list("MESSAGE_TIMES", None, Some(by));
        Ok(())
    }

    /// Say what is due now, each thing once.
    pub(super) fn say_what_is_due(&self) -> Result<(), JobError> {
        let (settings, before) = self.store.job_messages()?;
        let mut said = before.clone();
        let now = (self.host.clock)();
        let last = |time: Option<u16>| time.and_then(|time| (self.host.last_local)(now, time));
        let evening = last(settings.evening).filter(|at| said.evening != Some(*at));
        let morning = last(settings.morning).filter(|at| said.morning != Some(*at));
        if let Some(at) = evening {
            said.evening = Some(at);
            let facts = (now.0 - at.0 < EVENING_MS && self.open_list()?.is_none())
                .then(|| self.list().map(|jobs| waiting(&jobs)))
                .transpose()?
                .flatten();
            if let Some(facts) = facts {
                self.tell(format!("evening:{}", at.0), None, facts, now);
            }
        }
        if let Some(at) = morning {
            // A summary that was off, or late by days, does not go back for ever.
            let usual = Timestamp(at.0 - DAY_MS);
            let since = said.reported_to.filter(|_| said.morning.is_some());
            let since = since.unwrap_or(usual).max(Timestamp(at.0 - LONGEST_MS));
            if now.0 - at.0 < MORNING_MS {
                let list = self.store.last_job_list()?;
                if let Some(facts) = report(&self.list()?, list.as_ref(), since) {
                    self.tell(format!("morning:{}", at.0), None, facts, now);
                }
                said.reported_to = Some(now);
            }
            said.morning = Some(at);
        } else if settings.morning.is_none() {
            (said.morning, said.reported_to) = (None, None);
        }
        let open = self.open_questions()?;
        said.asked.retain(|asked| {
            open.iter()
                .any(|(job, _, question)| (*job, question.id) == *asked)
        });
        for (job, label, question) in open {
            let asked_at = i64::try_from(question.id).unwrap_or(now.0);
            if said.asked.contains(&(job, question.id)) || now.0 - asked_at < UNSEEN_MS {
                continue;
            }
            said.asked.push((job, question.id));
            let facts = NotificationFacts::JobAsks {
                question: question.kind,
            };
            self.tell(
                format!("asks:{job}:{}", question.id),
                Some(label),
                facts,
                now,
            );
        }
        if said != before {
            self.store.set_jobs_said(&said)?;
        }
        Ok(())
    }

    /// Every open question, with its Job (0 for the owner's model) and a name.
    fn open_questions(&self) -> Result<Vec<(u64, String, JobQuestion)>, JobError> {
        let mut open = Vec::new();
        if let Some(question) = self.store.machine_use()?.1.and_then(|used| used.question) {
            open.push((0, "Your model".to_owned(), question));
        }
        if self.store.has_active_job()? {
            for job in self.store.jobs()? {
                if let Some(question) = &job.question {
                    open.push((job.id.0, name(&job), question.clone()));
                }
            }
        }
        Ok(open)
    }

    /// The owner may have forgotten to press "I'm done".
    pub(super) fn remind(&self, in_use: &mut MachineUse, minutes: u32, gpu_known: bool) {
        let time = super::runs::span(i64::from(minutes) * 60_000);
        in_use.notes.push(if gpu_known {
            format!("The GPU has done nothing for {time}, and the queue still waits for you.")
        } else {
            format!("This Machine has been yours for {time}, and the queue still waits.")
        });
        self.record_list("REMINDED", None, None);
        let now = (self.host.clock)();
        self.tell(
            format!("still:{}", in_use.since.0),
            None,
            NotificationFacts::MachineStillTaken { minutes },
            now,
        );
    }

    fn tell(&self, key: String, label: Option<String>, facts: NotificationFacts, at: Timestamp) {
        let message = JobMessage {
            key,
            label,
            facts,
            at,
        };
        // The queue goes on without it: the Jobs page shows the same.
        if let Err(error) = (self.host.tell_owner)(message) {
            tracing::warn!(%error, "a message about Jobs could not be sent");
        }
    }
}

/// The evening's word, or nothing when no Job waits.
fn waiting(jobs: &[Job]) -> Option<NotificationFacts> {
    let ready = count(jobs, |job| job.state == JobState::Queued);
    let attention = count(jobs, |job| job.state == JobState::Blocked);
    (ready + attention > 0).then_some(NotificationFacts::JobsWaiting { ready, attention })
}

/// The morning's summary, or nothing when no list ran since the last one.
fn report(jobs: &[Job], list: Option<&JobList>, since: Timestamp) -> Option<NotificationFacts> {
    let ended = |job: &Job, state| {
        job.state == state && job.list_id.is_some() && job.ended_at > Some(since)
    };
    let done = count(jobs, |job| ended(job, JobState::Done));
    let failed = count(jobs, |job| ended(job, JobState::Failed));
    let recent = list.filter(|list| {
        let ended = list.ended.map(|end| end.at);
        ended.is_none_or(|ended| ended > since)
    });
    let listed: Vec<&Job> = jobs
        .iter()
        .filter(|job| recent.is_some_and(|list| list.jobs.iter().any(|one| one.job_id == job.id)))
        .filter(|job| !job.state.is_finished())
        .collect();
    let (asks, others): (Vec<&Job>, Vec<&Job>) = listed.into_iter().partition(|job| {
        job.question.is_some() || job.needs_accept || job.state == JobState::Blocked
    });
    let running = others
        .iter()
        .filter(|job| job.state.is_active() && job.state != JobState::Paused)
        .count();
    if done + failed == 0 && asks.is_empty() && others.is_empty() {
        return None;
    }
    let few = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
    Some(NotificationFacts::JobsReport {
        done,
        failed,
        running: few(running),
        unfinished: few(others.len() - running),
        waiting: asks
            .iter()
            .take(MAX_NAMED_JOBS)
            .map(|job| name(job))
            .collect(),
        more_waiting: few(asks.len().saturating_sub(MAX_NAMED_JOBS)),
    })
}

fn count(jobs: &[Job], is: impl Fn(&Job) -> bool) -> u32 {
    u32::try_from(jobs.iter().filter(|job| is(job)).count()).unwrap_or(u32::MAX)
}

/// A Job's name if the owner chose it. One that was made from the command, or
/// looks like a path, must not leave the Machine.
fn name(job: &Job) -> String {
    let clean: String = job
        .spec
        .name
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    let clean = clean.trim();
    let made = clean.trim_end_matches('…');
    let from_command = made.contains(char::is_whitespace) && job.spec.command.starts_with(made);
    if clean.is_empty() || clean.contains(['/', '\\']) || from_command {
        return format!("Job {}", job.id);
    }
    let short: String = clean.chars().take(MAX_NAME_CHARS).collect();
    short.trim_end().to_owned()
}

/// When this Machine's clock last showed `minutes` after midnight.
pub(super) fn last_local(now: Timestamp, minutes: u16) -> Option<Timestamp> {
    last_in(&TimeZone::system(), now, minutes)
}

fn last_in(zone: &TimeZone, now: Timestamp, minutes: u16) -> Option<Timestamp> {
    let moment = jiff::Timestamp::from_millisecond(now.0).ok()?;
    let time = Time::new(
        i8::try_from(minutes / 60).ok()?,
        i8::try_from(minutes % 60).ok()?,
        0,
        0,
    )
    .ok()?;
    let today = moment.to_zoned_datetime(zone.clone()).date();
    [today, today.checked_sub(1.day()).ok()?]
        .into_iter()
        // A time the clock skips in spring counts as the one an hour later.
        .filter_map(|date| date.to_datetime(time).to_zoned_datetime(zone.clone()).ok())
        .map(|at| at.timestamp())
        .find(|at| *at <= moment)
        .map(|at| Timestamp(at.as_millisecond()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::plan::tests::job;

    fn at(text: &str) -> Timestamp {
        Timestamp(text.parse::<jiff::Timestamp>().unwrap().as_millisecond())
    }

    #[test]
    fn nine_in_the_evening_stays_nine_when_the_clocks_change() {
        let zone = TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
        for (now, minutes, last) in [
            ("2026-07-01T19:00:00Z", 21 * 60, "2026-07-01T19:00:00Z"),
            ("2026-07-01T18:59:59Z", 21 * 60, "2026-06-30T19:00:00Z"),
            ("2026-12-01T20:00:00Z", 21 * 60, "2026-12-01T20:00:00Z"),
            // The night the clocks go back: 21:00 was still summer time.
            ("2026-10-25T07:00:00Z", 21 * 60, "2026-10-24T19:00:00Z"),
            ("2026-10-25T07:00:00Z", 8 * 60, "2026-10-25T07:00:00Z"),
            // 2:30 does not exist on this night.
            ("2026-03-29T12:00:00Z", 2 * 60 + 30, "2026-03-29T01:30:00Z"),
        ] {
            assert_eq!(last_in(&zone, at(now), minutes), Some(at(last)), "{now}");
        }
        assert_eq!(last_in(&zone, at("2026-07-01T19:00:00Z"), 1_440), None);
    }

    #[test]
    fn a_name_made_from_the_command_stays_on_the_machine() {
        let mut one = job(7, JobState::Queued);
        for (said, command, sent) in [
            ("train-qwen", "python train.py", "train-qwen"),
            (
                "python train.py --tok…",
                "python train.py --token x",
                "Job 7",
            ),
            ("python train.py", "python train.py", "Job 7"),
            ("~/work/secret", "make", "Job 7"),
            ("a\u{202e}b\n", "make", "ab"),
            ("\u{202e}", "make", "Job 7"),
        ] {
            one.spec.name = said.into();
            one.spec.command = command.into();
            assert_eq!(name(&one), sent);
        }
        one.spec.name = "ä".repeat(80);
        assert_eq!(name(&one).chars().count(), 48);
    }
}
