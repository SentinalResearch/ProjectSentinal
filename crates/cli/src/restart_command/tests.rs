use super::*;

/// A Machine whose daemon answers after `answers_after` polls and listens
/// after `listens_after` more.
struct Fake {
    restart: Result<(), String>,
    restarted: bool,
    answers_after: u32,
    listens_after: u32,
    polls: u32,
}

impl Fake {
    fn new(answers_after: u32, listens_after: u32) -> Self {
        Fake {
            restart: Ok(()),
            restarted: false,
            answers_after,
            listens_after,
            polls: 0,
        }
    }
}

impl Service for Fake {
    fn restart(&mut self) -> Result<(), String> {
        self.restarted = true;
        self.restart.clone()
    }
    fn answers(&mut self) -> bool {
        self.restarted && self.polls >= self.answers_after
    }
    fn listening(&mut self, _: SocketAddr) -> bool {
        self.polls >= self.answers_after + self.listens_after
    }
    fn sleep(&mut self, _: Duration) {
        self.polls += 1;
    }
}

fn restart(fake: &mut Fake, session: Option<&str>) -> (i32, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let bind = Some("100.66.29.67:7420".parse().unwrap());
    let code = run(fake, bind, session, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn restarts_and_waits_until_it_answers_and_listens() {
    let (code, out, err) = restart(&mut Fake::new(5, 2), None);
    assert_eq!(code, exit::OK, "{err}");
    assert_eq!(out, "Restarting sentinald…\nsentinald is running again.\n");
}

#[test]
fn up_without_its_address_says_tailscale() {
    let (code, out, _) = restart(&mut Fake::new(1, u32::MAX / 2), None);
    assert_eq!(code, exit::OK);
    assert!(
        out.contains("not listening on 100.66.29.67:7420 yet: is Tailscale connected?"),
        "{out}"
    );
}

#[test]
fn a_daemon_that_never_answers_fails() {
    let (code, _, err) = restart(&mut Fake::new(u32::MAX, 0), None);
    assert_eq!(code, exit::LOCAL_DAEMON);
    assert!(err.contains("did not answer within 30 s"), "{err}");
    assert!(err.contains("sentinal doctor"), "{err}");
}

#[test]
fn a_failed_restart_says_why() {
    let mut fake = Fake::new(0, 0);
    fake.restart = Err("sentinald is not installed as a service here; run `sentinal setup`".into());
    let (code, _, err) = restart(&mut fake, None);
    assert_eq!(code, exit::LOCAL_DAEMON);
    assert!(err.contains("run `sentinal setup`"), "{err}");
}

#[test]
fn inside_a_session_it_says_the_window_will_disconnect() {
    let (_, out, _) = restart(&mut Fake::new(0, 0), Some("42"));
    assert!(
        out.starts_with("This terminal is Sentinal Session 42"),
        "{out}"
    );
    assert!(out.contains("sentinal attach 42"), "{out}");
}
