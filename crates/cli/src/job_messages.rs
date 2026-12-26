//! `sentinal job messages`: when a Machine writes to its owner (J3.3).

use crate::{
    client::DaemonClient,
    job_command::{ask_all, JobCommandError},
};
use protocol::{ClientRequest, JobMessages, JobQueue};
use std::io::Write;

/// The times to change; what is left out stays.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct MessageTimes {
    /// When to say that Jobs wait and no list is approved, e.g. 21:00, or off.
    #[arg(long, value_name = "TIME")]
    pub evening: Option<TimeOfDay>,
    /// When to say what an approved list did, e.g. 8:00, or off.
    #[arg(long, value_name = "TIME")]
    pub morning: Option<TimeOfDay>,
    /// After how long without GPU use to remind you that the Machine is still
    /// yours, e.g. 2h, or off.
    #[arg(long, value_name = "TIME")]
    pub remind: Option<Wait>,
}

impl MessageTimes {
    /// Whether there is anything to change.
    pub const fn any(&self) -> bool {
        self.evening.is_some() || self.morning.is_some() || self.remind.is_some()
    }
}

/// `21:00`, or `off`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeOfDay(Option<u16>);

impl std::str::FromStr for TimeOfDay {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        const WRONG: &str = "give a time like 21:00, or off";
        if text == "off" {
            return Ok(TimeOfDay(None));
        }
        let digits = |text: &str, longest| {
            let fine = (1..=longest).contains(&text.len());
            let fine = fine && text.bytes().all(|byte| byte.is_ascii_digit());
            text.parse::<u16>().ok().filter(|_| fine)
        };
        let (hours, minutes) = text.split_once(':').ok_or(WRONG)?;
        let hours = digits(hours, 2).filter(|hours| *hours < 24).ok_or(WRONG)?;
        let minutes = digits(minutes, 2)
            .filter(|value| minutes.len() == 2 && *value < 60)
            .ok_or(WRONG)?;
        Ok(TimeOfDay(Some(hours * 60 + minutes)))
    }
}

/// `2h`, or `off`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wait(Option<u32>);

impl std::str::FromStr for Wait {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text == "off" {
            return Ok(Wait(None));
        }
        let ms = crate::job_text::parse_span(text)?;
        let minutes = u32::try_from(ms / 60_000).map_err(|_| "that is too long".to_owned())?;
        Ok(Wait(Some(minutes)))
    }
}

/// Change the times that are given, and show all of them.
pub(crate) async fn run(
    client: &mut DaemonClient,
    change: &MessageTimes,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), JobCommandError> {
    let (_, queue) = ask_all(client, ClientRequest::ListJobs).await?;
    let mut queue = queue.unwrap_or_default();
    let mut messages = times(&queue)?;
    if change.any() {
        if let Some(TimeOfDay(evening)) = change.evening {
            messages.evening = evening;
        }
        if let Some(TimeOfDay(morning)) = change.morning {
            messages.morning = morning;
        }
        if let Some(Wait(minutes)) = change.remind {
            messages.remind_after = minutes;
        }
        let request = ClientRequest::SetJobMessages { messages };
        queue = ask_all(client, request).await?.1.unwrap_or_default();
        messages = times(&queue)?;
    }
    let _ = if json {
        let text = serde_json::to_string(&messages).unwrap_or_default();
        writeln!(out, "{text}")
    } else {
        write!(out, "{}", text(messages, queue.messages_reach))
    };
    Ok(())
}

fn times(queue: &JobQueue) -> Result<JobMessages, JobCommandError> {
    queue.messages.ok_or_else(|| {
        JobCommandError::Refused(
            "the Sentinal on that Machine is too old for messages; update it first".into(),
        )
    })
}

fn text(messages: JobMessages, reach: bool) -> String {
    let clock = |time: Option<u16>| {
        time.map_or("off".to_owned(), |time| {
            format!("{}:{:02}", time / 60, time % 60)
        })
    };
    let remind = messages.remind_after.map_or("off".to_owned(), |minutes| {
        match (minutes / 60, minutes % 60) {
            (0, minutes) => format!("after {minutes}m"),
            (hours, 0) => format!("after {hours}h"),
            (hours, minutes) => format!("after {hours}h {minutes}m"),
        }
    });
    let mut text = format!(
        "Evening   {}  if Jobs wait and no list is approved\n\
         Morning   {}  what an approved list did\n\
         Reminder  {remind}  if this Machine is yours and its GPU does nothing\n\
         Questions are sent within a minute. Times are on that Machine's clock.\n",
        clock(messages.evening),
        clock(messages.morning),
    );
    if !reach {
        text.push_str(
            "Nothing can be sent yet: turn on notifications in the web app (Settings, Notifications).\n",
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_a_clock_time_or_off() {
        for (typed, minutes) in [("21:00", 1_260), ("8:05", 485), ("0:00", 0)] {
            assert_eq!(typed.parse(), Ok(TimeOfDay(Some(minutes))));
        }
        assert_eq!("off".parse(), Ok(TimeOfDay(None)));
        for wrong in ["", "21", "24:00", "8:5", "8:60", "+8:00", "008:00", "9pm"] {
            assert!(wrong.parse::<TimeOfDay>().is_err(), "{wrong}");
        }
        assert_eq!("90m".parse(), Ok(Wait(Some(90))));
        assert_eq!("off".parse(), Ok(Wait(None)));
        assert!("soon".parse::<Wait>().is_err());
    }

    #[test]
    fn the_times_are_shown_with_what_is_off() {
        let messages = JobMessages {
            morning: None,
            ..JobMessages::default()
        };
        let shown = text(messages, false);
        assert!(shown.contains("Evening   21:00"), "{shown}");
        assert!(shown.contains("Morning   off"), "{shown}");
        assert!(shown.contains("Reminder  after 2h"), "{shown}");
        assert!(shown.contains("Nothing can be sent yet"), "{shown}");
        assert!(!text(messages, true).contains("Nothing can be sent"));
    }
}
