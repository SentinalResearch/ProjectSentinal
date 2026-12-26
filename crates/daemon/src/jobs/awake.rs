//! Keep the Machine from falling asleep by itself while there is work (J3).
//! The owner can still put it to sleep: only idle sleep is held off.

use std::{
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
};

const ASLEEP: &str = "This Machine may fall asleep before the work is done.";

/// Holds off idle sleep until it is dropped.
pub trait StayAwake: Send {
    /// Whether it still does.
    fn holds(&mut self) -> bool;
}

/// Starts to hold off idle sleep; `None` when this Machine has no way to.
pub type KeepAwake = Arc<dyn Fn() -> Option<Box<dyn StayAwake>> + Send + Sync>;

/// What is done about sleep now.
#[derive(Default)]
enum Sleep {
    #[default]
    Allowed,
    HeldOff(Box<dyn StayAwake>),
    /// The system said no. Not tried again until there is new work.
    Refused,
}

/// Whether this Machine is being kept awake, cheap to clone.
#[derive(Clone, Default)]
pub(super) struct Awake(Arc<Mutex<Sleep>>);

impl Awake {
    /// Hold off idle sleep while `busy`.
    pub(super) fn keep(&self, busy: bool, start: &KeepAwake) {
        let Ok(mut sleep) = self.0.lock() else { return };
        if !busy {
            *sleep = Sleep::Allowed;
            return;
        }
        if matches!(*sleep, Sleep::Allowed) {
            *sleep = start().map_or(Sleep::Refused, Sleep::HeldOff);
        }
        // A refusal shows only when the tool has ended again.
        if let Sleep::HeldOff(held) = &mut *sleep {
            if !held.holds() {
                *sleep = Sleep::Refused;
            }
        }
    }

    /// What the owner should know, if anything.
    pub(super) fn note(&self) -> Option<String> {
        let sleep = self.0.lock().ok()?;
        matches!(*sleep, Sleep::Refused).then(|| ASLEEP.to_string())
    }
}

/// The system's own tool, running `cat` on a pipe this daemon holds: when the
/// daemon stops, however it stops, `cat` ends and with it the tool.
struct Tool(Child);

/// `caffeinate` on a Mac, `systemd-inhibit` on Linux.
pub(super) fn system() -> Option<Box<dyn StayAwake>> {
    let mut command = if cfg!(target_os = "macos") {
        let mut command = Command::new("/usr/bin/caffeinate");
        command.args(["-i", "/bin/cat"]);
        command
    } else {
        let mut command = Command::new("systemd-inhibit");
        // `sleep` itself is refused to a service, and would also stop the owner.
        command.args(["--what=idle", "--mode=block", "--who=Sentinal"]);
        command.args(["--why=A Job is running or waiting for its turn", "cat"]);
        command
    };
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
        .map(|child| Box::new(Tool(child)) as Box<dyn StayAwake>)
}

impl StayAwake for Tool {
    fn holds(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }
}

impl Drop for Tool {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct Fake(Arc<AtomicBool>);
    impl StayAwake for Fake {
        fn holds(&mut self) -> bool {
            self.0.load(Ordering::SeqCst)
        }
    }

    #[test]
    fn it_starts_once_and_says_so_when_the_system_refuses() {
        let (allowed, starts) = (
            Arc::new(AtomicBool::new(true)),
            Arc::new(AtomicUsize::new(0)),
        );
        let (fake, count) = (allowed.clone(), starts.clone());
        let start: KeepAwake = Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
            Some(Box::new(Fake(fake.clone())))
        });
        let awake = Awake::default();
        for _ in 0..3 {
            awake.keep(true, &start);
        }
        assert_eq!((starts.load(Ordering::SeqCst), awake.note()), (1, None));
        allowed.store(false, Ordering::SeqCst);
        for _ in 0..3 {
            awake.keep(true, &start);
        }
        assert_eq!(
            starts.load(Ordering::SeqCst),
            1,
            "a refusal is not repeated"
        );
        assert!(awake.note().unwrap().contains("fall asleep"));
        awake.keep(false, &start);
        assert_eq!(awake.note(), None);
        awake.keep(true, &start);
        assert_eq!(starts.load(Ordering::SeqCst), 2, "new work asks again");
    }

    #[test]
    fn a_machine_without_the_tool_says_so() {
        let awake = Awake::default();
        awake.keep(true, &(Arc::new(|| None) as KeepAwake));
        assert!(awake.note().is_some());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_macs_own_tool_holds_until_it_is_dropped() {
        let mut held = system().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(held.holds());
        drop(held);
    }
}
