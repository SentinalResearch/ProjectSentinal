use super::*;
use protocol::MachineId;

const BIND: &str = "100.66.29.67:7420";
const BIND_ERROR: &str = "Bind { address: 100.66.29.67:7420, source: Os { code: 49, kind: AddrNotAvailable, message: \"Can't assign requested address\" } }";

fn healthy() -> Probe {
    Probe {
        bind: Some(BIND.parse().unwrap()),
        answers: Ok(()),
        listening: true,
        tailscale: Some("100.66.29.67".parse().unwrap()),
        link: Some(link(LocalLinkState::Active)),
        worker: true,
        last_exit: None,
    }
}

fn link(state: LocalLinkState) -> ConnectionReport {
    ConnectionReport {
        state,
        machine_id: MachineId("m".into()),
        control_url: Some("https://control.example.ts.net".into()),
        control_machine_id: None,
        display_name: None,
        link_id: None,
        paired_at: None,
        last_heartbeat_at: None,
        message: Some("timed out".into()),
    }
}

fn line(probe: &Probe, name: &str) -> Option<Result<String, String>> {
    describe(probe)
        .into_iter()
        .find(|(check, _)| *check == name)
        .map(|(_, result)| result)
}

#[test]
fn a_healthy_worker_is_all_ok() {
    let lines = describe(&healthy());
    assert!(lines.iter().all(|(_, result)| result.is_ok()), "{lines:?}");
    assert_eq!(line(&healthy(), "Exits"), None, "nothing to say");
}

/// The owner's worker: Tailscale not up, sentinald exiting into a loop.
#[test]
fn a_restart_loop_is_reported_with_its_cause() {
    let probe = Probe {
        answers: Err("early eof".into()),
        listening: false,
        tailscale: None,
        link: None,
        last_exit: Some((BIND_ERROR.into(), 80, Duration::from_secs(20))),
        ..healthy()
    };
    let daemon = line(&probe, "Daemon").unwrap().unwrap_err();
    assert!(daemon.contains("sentinal restart"), "{daemon}");
    let listening = line(&probe, "Listening").unwrap().unwrap_err();
    assert!(
        listening.contains("Tailscale is not connected"),
        "{listening}"
    );
    let exits = line(&probe, "Exits").unwrap().unwrap_err();
    assert!(exits.contains("80 times in a row"), "{exits}");
    assert!(exits.contains("Can't assign requested address"), "{exits}");
    assert_eq!(
        line(&probe, "Link"),
        None,
        "no answer, no link to ask about"
    );
}

#[test]
fn an_old_loop_is_said_but_not_a_failure() {
    let probe = Probe {
        last_exit: Some((BIND_ERROR.into(), 3, Duration::from_secs(7200))),
        ..healthy()
    };
    let exits = line(&probe, "Exits").unwrap().unwrap();
    assert!(
        exits.starts_with("none now; earlier 3 times in a row, last 2 h ago"),
        "{exits}"
    );
}

#[test]
fn a_changed_tailscale_address_says_to_run_setup() {
    let probe = Probe {
        listening: false,
        tailscale: Some("100.70.1.2".parse().unwrap()),
        ..healthy()
    };
    let listening = line(&probe, "Listening").unwrap().unwrap_err();
    assert!(
        listening.contains("Tailscale now has 100.70.1.2"),
        "{listening}"
    );
    assert!(listening.contains("sentinal setup"), "{listening}");
}

#[test]
fn an_unreachable_control_fails_the_link() {
    let probe = Probe {
        link: Some(link(LocalLinkState::ControlUnreachable)),
        ..healthy()
    };
    let link = line(&probe, "Link").unwrap().unwrap_err();
    assert_eq!(
        link,
        "cannot reach https://control.example.ts.net: timed out"
    );
    let control = Probe {
        worker: false,
        link: None,
        ..healthy()
    };
    assert_eq!(line(&control, "Link"), None, "the control has no link");
}

#[test]
fn the_newest_error_and_its_repeats_come_from_the_log() {
    let log = format!("Error: Old(1)\nError: {BIND_ERROR}\nError: {BIND_ERROR}\n");
    assert_eq!(newest_error(&log), Some((BIND_ERROR.to_string(), 2)));
    assert_eq!(newest_error("2026 INFO listening\n"), None);
}
