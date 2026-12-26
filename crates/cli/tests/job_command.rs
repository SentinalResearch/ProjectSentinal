//! `sentinal job` (Milestone 4.J): what it accepts, sends and prints, against
//! a stand-in that is both this Machine's daemon and the control.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use axum::{
    extract::{
        ws::{Message, WebSocketUpgrade},
        Path,
    },
    routing::{any, get},
    Json, Router,
};
use clap::Parser;
use cli::{
    args::{Cli, Command},
    job_args::{JobAction, JobArgs},
    job_command::{self, Place},
    job_list, job_text,
};
use protocol::{
    ClientRequest, DaemonMessage, Envelope, Job, JobId, JobList, JobListEnd, JobListEndReason,
    JobQueue, JobSpec, JobState, ListedJob, SessionId, Timestamp,
};
use serde_json::json;
use std::{
    process::ExitCode,
    sync::{Arc, Mutex},
};

const NOW: Timestamp = Timestamp(10_000_000);

fn parse(words: &[&str]) -> Result<JobArgs, clap::Error> {
    let words = ["sentinal", "job"].iter().chain(words);
    match Cli::try_parse_from(words)?.command {
        Command::Job(args) => Ok(args),
        other => panic!("{other:?}"),
    }
}

fn spec_of(words: &[&str], here: Option<&str>) -> Result<JobSpec, String> {
    match parse(words).unwrap().action {
        Some(JobAction::Add(new)) => job_text::spec(*new, here),
        other => panic!("{other:?}"),
    }
}

fn job(id: u64, name: &str, state: JobState) -> Job {
    Job {
        id: JobId(id),
        spec: JobSpec {
            name: name.into(),
            cwd: "/work".into(),
            command: "make".into(),
            ..JobSpec::default()
        },
        state,
        ..Job::new(JobSpec::default(), Timestamp(1))
    }
}

#[test]
fn a_bare_job_lists_and_a_move_needs_a_place() {
    assert!(parse(&[]).unwrap().action.is_none());
    assert!(parse(&["ls", "--json", "--machine", "pc"]).unwrap().json);
    assert!(parse(&["add", "-n", "x"]).is_err(), "a command is required");
    assert!(parse(&["move", "3"]).is_err());
    assert!(parse(&["move", "3", "--before", "2", "--last"]).is_err());
    assert!(parse(&["move", "3", "--last"]).is_ok());
}

#[test]
fn words_stay_words_and_one_argument_is_a_shell_line() {
    let spec = spec_of(
        &["add", "--", "python", "t.py", "--note", "a b; rm x"],
        Some("/work"),
    )
    .unwrap();
    assert_eq!(spec.command, "python t.py --note 'a b; rm x'");
    assert_eq!(spec.name, spec.command);
    let spec = spec_of(&["add", "--", "python t.py | tee log"], Some("/work")).unwrap();
    assert_eq!(spec.command, "python t.py | tee log");
}

#[test]
fn every_option_reaches_the_job() {
    let spec = spec_of(
        &[
            "add",
            "-n",
            "train",
            "--cwd",
            "runs",
            "--gpu",
            "1.5",
            "--needs",
            "a",
            "--needs",
            "b",
            "--after",
            "2",
            "--proof",
            "out.pt",
            "--retries",
            "2",
            "--time-limit",
            "12h",
            "--resume",
            "make resume",
            "--checkpoints",
            "out",
            "--stop-with-term",
            "--",
            "make",
        ],
        Some("/work"),
    )
    .unwrap();
    assert_eq!(
        spec,
        JobSpec {
            name: "train".into(),
            cwd: "/work/runs".into(),
            command: "make".into(),
            inputs: vec!["a".into(), "b".into()],
            after: vec![JobId(2)],
            gpu_memory_bytes: Some(1_610_612_736),
            proof: Some("out.pt".into()),
            retries: Some(2),
            ask_first: false,
            time_limit_ms: Some(12 * 3_600_000),
            resume: Some("make resume".into()),
            checkpoints: Some("out".into()),
            stop_with_term: true,
        }
    );
}

#[test]
fn a_folder_here_is_never_guessed_for_another_machine() {
    let refused = |words: &[&str]| spec_of(words, None).unwrap_err();
    assert!(refused(&["add", "--", "make"]).contains("--cwd"));
    assert!(refused(&["add", "--cwd", "runs", "--", "make"]).contains("full path"));
    let spec = spec_of(&["add", "--cwd", "~/work", "--", "make"], None).unwrap();
    assert_eq!(spec.cwd, "~/work");
}

#[test]
fn a_wrong_gpu_size_or_a_second_line_is_refused() {
    for gpu in ["0", "NaN", "inf", "1e9"] {
        assert!(
            spec_of(&["add", "--gpu", gpu, "--", "make"], Some("/w")).is_err(),
            "{gpu}"
        );
    }
    assert!(spec_of(&["add", "--", "make\nrm x"], Some("/w")).is_err());
}

#[test]
fn a_time_limit_needs_a_unit_and_retries_have_an_end() {
    for (text, minutes) in [("1m", 1), ("90m", 90), ("12h", 720), ("30d", 43_200)] {
        let parsed = spec_of(&["add", "--time-limit", text, "--", "make"], Some("/w")).unwrap();
        assert_eq!(parsed.time_limit_ms, Some(minutes * 60_000));
    }
    for wrong in [
        "12",
        "0m",
        "31d",
        "-1h",
        "1.5h",
        "h",
        "",
        "12é",
        "9999999999h",
    ] {
        let limit = format!("--time-limit={wrong}");
        assert!(parse(&["add", &limit, "--", "make"]).is_err(), "{wrong}");
    }
    for wrong in ["0", "6"] {
        assert!(parse(&["add", "--retries", wrong, "--", "make"]).is_err());
    }
}

#[test]
fn a_job_that_ran_more_than_once_shows_each_run() {
    let mut twice = job(1, "train", JobState::Done);
    let run = |session, exit_code, reason: Option<&str>| protocol::JobRun {
        session_id: Some(protocol::SessionId(session)),
        started_at: Timestamp(0),
        ended_at: Timestamp(3_600_000),
        exit_code: Some(exit_code),
        reason: reason.map(Into::into),
        paused: false,
    };
    twice.runs = vec![run(4, 3, Some("It exited with code 3."))];
    assert!(!job_text::status(&twice, None, Timestamp(0)).contains("Run 1"));
    twice.state = JobState::Running;
    assert!(job_text::status(&twice, None, Timestamp(0)).contains("Run 1"));
    twice.state = JobState::Done;
    twice.runs.push(run(5, 0, None));
    let text = job_text::status(&twice, None, Timestamp(0));
    assert!(
        text.contains("Run 1     1h 0m, Session 4: It exited with code 3."),
        "{text}"
    );
    assert!(text.contains("Run 2     1h 0m, Session 5: Done."), "{text}");
}

#[test]
fn the_list_says_what_stands_in_the_way_and_hides_old_ends() {
    let mut running = job(1, "train", JobState::Running);
    running.started_at = Some(Timestamp(NOW.0 - 120_000));
    running.usual_ms = Some(2_400_000);
    let mut blocked = job(2, "eval", JobState::Blocked);
    blocked.reasons = vec!["data\u{1b}[2J.csv is not there.".into()];
    let mut jobs = vec![running, blocked];
    for id in 3..10 {
        let mut done = job(id, "old", JobState::Done);
        done.started_at = Some(Timestamp(NOW.0 - 70_000));
        done.ended_at = Some(Timestamp(NOW.0 - 5_000));
        jobs.push(done);
    }
    let text = job_text::list(&jobs, false, NOW);
    assert!(text.contains("for 2m, usually 40m"), "{text}");
    assert!(text.contains("data [2J.csv is not there."), "{text}");
    assert!(!text.contains('\u{1b}'));
    assert!(text.contains("took 1m, 5s ago"), "{text}");
    assert!(text.contains("and 2 more finished"), "{text}");
    assert_eq!(job_text::list(&jobs, true, NOW).lines().count(), 11);
    assert!(job_text::list(&[], false, NOW).contains("sentinal job add"));
}

/// A stand-in that answers each request with the next list, and says who asked what.
struct Fake {
    url: String,
    dir: std::path::PathBuf,
    asked: Arc<Mutex<Vec<(String, ClientRequest)>>>,
}

type Answers = Arc<Mutex<Vec<Result<Vec<Job>, String>>>>;

async fn fake(name: &str, mut answers: Vec<Result<Vec<Job>, String>>) -> Fake {
    answers.reverse();
    let answers: Answers = Arc::new(Mutex::new(answers));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let serve = move |machine: String, upgrade: WebSocketUpgrade| {
        let (answers, log) = (answers.clone(), log.clone());
        async move {
            upgrade.on_upgrade(move |mut socket| async move {
                while let Some(Ok(Message::Text(text))) = socket.recv().await {
                    let request = Envelope::<ClientRequest>::decode(&text).unwrap().payload;
                    let reply = if matches!(request, ClientRequest::GetMachine) {
                        json!({"v": 1, "type": "ERROR", "message": "not needed here"}).to_string()
                    } else {
                        log.lock().unwrap().push((machine.clone(), request));
                        match answers
                            .lock()
                            .unwrap()
                            .pop()
                            .expect("an unexpected request")
                        {
                            Ok(jobs) => Envelope::new(DaemonMessage::Jobs {
                                jobs,
                                queue: Some(JobQueue::default()),
                            })
                            .encode()
                            .unwrap(),
                            Err(message) if message.is_empty() => return,
                            Err(message) => Envelope::new(DaemonMessage::Error {
                                message,
                                code: None,
                            })
                            .encode()
                            .unwrap(),
                        }
                    };
                    socket.send(Message::Text(reply.into())).await.unwrap();
                }
            })
        }
    };
    let here = serve.clone();
    let machine = |id: &str, name: &str| {
        json!({
            "machine_id": id, "display_name": name, "os": null, "daemon_version": null,
            "capabilities": [], "registry_status": "ONLINE", "freshness": "LIVE",
            "last_seen": null, "observed_at": null, "synced_at": null, "source_cursor": 0,
            "sessions": [], "events": [], "metrics": [], "omitted_sessions": 0
        })
    };
    let snapshot = json!({
        "schema_version": 1, "view_revision": 3, "generated_at": 1, "omitted_machines": 0,
        "omitted_sessions": 0, "truncated": false, "machines": [
            machine("01K2C7RQ9M3X8V6T4N2P0SDB5A", "GPU box"),
            machine("01K2C7RQ9M3X8V6T4N2P0SDB5B", "twin"),
            machine("01K2C7RQ9M3X8V6T4N2P0SDB5C", "twin"),
        ]
    });
    let app = Router::new()
        .route(
            "/ws",
            any(move |up: WebSocketUpgrade| here("here".into(), up)),
        )
        .route(
            "/api/v1/machines/{id}/ws",
            any(move |Path(id): Path<String>, up: WebSocketUpgrade| serve(id, up)),
        )
        .route(
            "/api/v1/control/snapshot",
            get(move || async move { Json(snapshot) }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let dir = std::env::temp_dir().join(format!("sentinal-job-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("token"), "local-token\n").unwrap();
    Fake {
        url: format!("127.0.0.1:{}", address.port()),
        dir,
        asked,
    }
}

impl Fake {
    fn sign_in(&self) {
        let session = json!({
            "control_url": format!("http://{}", self.url),
            "token": "owner", "expires_at": 4_102_444_800_000_i64
        });
        std::fs::write(self.dir.join("owner-session"), session.to_string()).unwrap();
    }

    /// Exit code, standard output, standard error.
    async fn run(&self, words: &[&str], terminal: bool) -> (ExitCode, String, String) {
        let urls = [format!("ws://{}/ws", self.url)];
        let place = Place {
            urls: &urls,
            token_file: &self.dir.join("token"),
            here: Some("/work".into()),
            terminal,
            now: || NOW,
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = job_command::run(parse(words).unwrap(), &place, &mut out, &mut err).await;
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (code, text(out), text(err))
    }
}

#[tokio::test]
async fn adding_names_the_new_job_and_how_to_start_it() {
    let mut old = job(3, "make", JobState::Done);
    old.ended_at = Some(Timestamp(5));
    let new = job(8, "make", JobState::Queued);
    let fake = fake("add", vec![Ok(vec![new, old])]).await;
    let (code, out, err) = fake.run(&["add", "--", "make"], true).await;
    assert_eq!(code, ExitCode::SUCCESS, "{err}");
    assert!(out.contains("Job 8 · make · Ready"), "{out}");
    assert!(out.contains("sentinal job start 8"), "{out}");
}

#[tokio::test]
async fn without_a_terminal_it_only_reads() {
    let fake = fake("reads", vec![Ok(vec![job(1, "make", JobState::Queued)])]).await;
    for words in [
        &["add", "--", "make"][..],
        &["start", "1"],
        &["accept", "1"],
        &["move", "1", "--last"],
        &["check"],
        &["cancel", "1"],
        &["rm", "1"],
        &["run", "1", "--yes"],
        &["end"],
        &["hands-off", "on"],
        &["pause", "1"],
        &["resume", "1"],
        &["answer", "1", "wait"],
        &["take"],
        &["give-back"],
    ] {
        let (code, _, err) = fake.run(words, false).await;
        assert_eq!(code, ExitCode::from(2), "{words:?}");
        assert!(err.contains("only the owner"), "{err}");
    }
    assert!(fake.asked.lock().unwrap().is_empty());
    let (code, out, _) = fake.run(&["ls", "--json"], false).await;
    assert_eq!(code, ExitCode::SUCCESS);
    let jobs: Vec<Job> = serde_json::from_str(&out).unwrap();
    assert_eq!(jobs[0].id, JobId(1));
}

#[tokio::test]
async fn another_machine_is_reached_through_the_control() {
    let mut started = job(4, "make", JobState::Starting);
    started.session_id = Some(SessionId(12));
    started.started_at = Some(NOW);
    let fake = fake("other", vec![Ok(vec![started])]).await;
    let start = ["start", "4", "--machine", "gpu BOX"];
    let (code, _, err) = fake.run(&start, true).await;
    assert_eq!(code, ExitCode::from(3));
    assert!(err.contains("sentinal login"), "{err}");
    fake.sign_in();
    let (code, out, err) = fake.run(&start, true).await;
    assert_eq!(code, ExitCode::SUCCESS, "{err}");
    assert!(out.contains("sentinal watch 'GPU box:12'"), "{out}");
    let request = ClientRequest::StartJob { job_id: JobId(4) };
    assert_eq!(
        *fake.asked.lock().unwrap(),
        [("01K2C7RQ9M3X8V6T4N2P0SDB5A".to_string(), request)]
    );
    // An unknown or shared name asks no Machine at all.
    for (name, says) in [("nope", "GPU box"), ("twin", "use the ID")] {
        let (code, _, err) = fake.run(&["ls", "--machine", name], true).await;
        assert_eq!(code, ExitCode::from(2));
        assert!(err.contains(says), "{err}");
    }
}

#[test]
fn a_pause_has_one_way_and_an_answer_is_one_of_five() {
    assert!(parse(&["pause", "3"]).is_ok());
    assert!(parse(&["pause", "3", "--now", "--freeze"]).is_err());
    assert!(parse(&["answer", "3", "stop-now"]).is_ok());
    assert!(parse(&["answer", "model", "end"]).is_ok());
    assert!(parse(&["answer", "it", "end"]).is_err());
    assert!(parse(&["answer", "3", "yes"]).is_err());
    assert!(parse(&["add", "--checkpoints", "out", "--", "make"]).is_err());
}

#[tokio::test]
async fn an_answer_names_the_question_that_is_open_now() {
    let mut asks = job(4, "train", JobState::Pausing);
    asks.question = Some(protocol::JobQuestion {
        id: 77,
        kind: protocol::JobQuestionKind::DoesNotStop,
        text: vec!["It still runs.".into()],
        answers: vec![protocol::JobAnswer::Wait, protocol::JobAnswer::End],
    });
    let answered = job(4, "train", JobState::Pausing);
    let fake = fake(
        "answer",
        vec![
            Ok(vec![asks.clone()]),
            Ok(vec![asks.clone()]),
            Ok(vec![answered.clone()]),
            Ok(vec![answered]),
        ],
    )
    .await;
    let (code, _, err) = fake.run(&["answer", "4", "freeze"], true).await;
    assert_eq!(code, ExitCode::from(2));
    assert!(err.contains("wait | end"), "{err}");
    let (code, _, err) = fake.run(&["answer", "4", "wait"], true).await;
    assert_eq!(code, ExitCode::SUCCESS, "{err}");
    let sent = ClientRequest::AnswerJob {
        job_id: JobId(4),
        question_id: 77,
        answer: protocol::JobAnswer::Wait,
    };
    assert_eq!(fake.asked.lock().unwrap()[2].1, sent);
}

#[tokio::test]
async fn a_pause_is_sent_as_it_was_asked_for() {
    let mut paused = job(4, "train", JobState::Paused);
    paused.started_at = Some(Timestamp(0));
    let mut pause = protocol::JobPause::new(protocol::PauseHow::Freeze, Timestamp(0));
    pause.paused_at = Some(Timestamp(NOW.0 - 120_000));
    paused.pause = Some(pause);
    let fake = fake("pause", vec![Ok(vec![paused])]).await;
    let (_, out, _) = fake.run(&["pause", "4", "--freeze"], true).await;
    assert!(out.contains("train · Paused · for 2m"), "{out}");
    let sent = ClientRequest::PauseJob {
        job_id: JobId(4),
        how: protocol::PauseHow::Freeze,
    };
    assert_eq!(fake.asked.lock().unwrap()[0].1, sent);
}

#[tokio::test]
async fn a_refusal_is_said_in_the_machines_words_and_an_old_one_is_named() {
    let old = "invalid message: unknown variant `LIST_JOBS`, expected one of".to_string();
    let fake = fake(
        "no",
        vec![Err("\"train\" is running already".into()), Err(old)],
    )
    .await;
    let (code, _, err) = fake.run(&["start", "2"], true).await;
    assert_eq!(code, ExitCode::FAILURE);
    assert_eq!(err, "sentinal job: \"train\" is running already\n");
    let (_, _, err) = fake.run(&["ls"], true).await;
    assert!(err.contains("too old for Jobs"), "{err}");
}

#[tokio::test]
async fn waiting_outlives_a_lost_connection_and_ends_with_the_jobs_result() {
    let mut failed = job(6, "make", JobState::Failed);
    failed.reasons = vec!["It exited with code 3.".into()];
    let answers = vec![Err(String::new()), Ok(vec![failed])];
    let fake = fake("wait", answers).await;
    let (code, out, _) = fake.run(&["wait", "6"], false).await;
    assert_eq!(code, ExitCode::FAILURE);
    assert!(out.contains("It exited with code 3."), "{out}");
    assert_eq!(fake.asked.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn waiting_ends_when_a_cut_short_start_is_held() {
    let mut held = job(6, "make", JobState::Blocked);
    held.started_at = Some(Timestamp(5));
    held.needs_accept = true;
    held.reasons = vec!["Sentinal stopped while starting this Job.".into()];
    let fake = fake("held", vec![Ok(vec![held])]).await;
    let (code, out, _) = fake.run(&["wait", "6"], false).await;
    assert_eq!(code, ExitCode::FAILURE);
    assert!(out.contains("Sentinal stopped"), "{out}");
}

#[tokio::test]
async fn running_a_list_shows_it_first_and_sends_what_was_shown() {
    let ready = |id, name| {
        let mut job = job(id, name, JobState::Queued);
        job.fingerprint = Some(format!("print-{id}"));
        job
    };
    let jobs = || {
        vec![
            ready(4, "train"),
            ready(6, "eval"),
            job(7, "stuck", JobState::Blocked),
        ]
    };
    let fake = fake("run", vec![Ok(jobs()), Ok(jobs()), Ok(jobs()), Ok(jobs())]).await;
    let (code, out, err) = fake.run(&["run"], true).await;
    assert_eq!(code, ExitCode::SUCCESS, "{err}");
    assert!(out.contains("1. train") && out.contains("2. eval"), "{out}");
    assert!(!out.contains("stuck"), "{out}");
    assert!(out.contains("Nothing was started"), "{out}");
    assert!(
        out.contains("sentinal job run 4 6 --hours 12 --yes"),
        "{out}"
    );

    let (code, _, err) = fake.run(&["run", "7", "--yes"], true).await;
    assert_eq!(code, ExitCode::FAILURE);
    assert!(err.contains("Job 7 is not ready"), "{err}");
    let approve = ["run", "6", "4", "--hours", "2", "--yes"];
    let (code, _, err) = fake.run(&approve, true).await;
    assert_eq!(code, ExitCode::SUCCESS, "{err}");
    let asked = fake.asked.lock().unwrap();
    let listed = |id| ListedJob {
        job_id: JobId(id),
        fingerprint: format!("print-{id}"),
    };
    assert_eq!(asked.len(), 4, "a refused run asks for nothing");
    assert_eq!(
        asked[3].1,
        ClientRequest::ApproveJobList {
            jobs: vec![listed(6), listed(4)],
            ends_at: Timestamp(NOW.0 + 7_200_000),
        }
    );
}

#[test]
fn the_queue_is_told_in_a_line_or_two() {
    let list = |ended| JobList {
        id: 1,
        jobs: [1, 2]
            .map(|id| ListedJob {
                job_id: JobId(id),
                fingerprint: "f".into(),
            })
            .to_vec(),
        approved_at: Timestamp(1),
        ends_at: Timestamp(NOW.0 + 3_600_000),
        ended,
    };
    let jobs = [job(1, "a", JobState::Done), job(2, "b", JobState::Queued)];
    let queue = |ended, hands_off| JobQueue {
        list: Some(list(ended)),
        hands_off,
        notes: vec!["A note.".into()],
        ..JobQueue::default()
    };
    let text = job_list::text(Some(&queue(None, true)), &jobs, NOW);
    assert!(text.contains("1 of 2 left; it ends in 1h 0m"), "{text}");
    assert!(
        text.contains("Hands off is on") && text.contains("A note."),
        "{text}"
    );
    let end = |ago| JobListEnd {
        at: Timestamp(NOW.0 - ago),
        reason: JobListEndReason::Unsure,
    };
    let text = job_list::text(Some(&queue(Some(end(5)), false)), &jobs, NOW);
    assert!(text.contains("which may be running"), "{text}");
    let text = job_list::text(Some(&queue(Some(end(90_000_000)), false)), &jobs, NOW);
    assert_eq!(text, "A note.\n", "an old end is no news");
    assert_eq!(job_list::text(None, &jobs, NOW), "");
}
