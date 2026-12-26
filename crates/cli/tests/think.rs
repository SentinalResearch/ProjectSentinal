//! `sentinal think`: the question, what is taken from a reply, and the server.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use axum::{http::HeaderMap, routing::post, Json, Router};
use cli::{
    think_command::{answer_failures, status_text},
    think_model::{line_in, question, Model, ModelError, Server},
};
use protocol::{
    CommandId, Envelope, LocalRequest, LocalResponse, ThinkSettings, ThinkStatus,
    UnexplainedFailure,
};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn failure(lines: &[&str]) -> UnexplainedFailure {
    UnexplainedFailure {
        command_id: CommandId(7),
        command: "./sync.sh".into(),
        exit_code: 4,
        lines: lines.iter().map(ToString::to_string).collect(),
    }
}

#[test]
fn the_question_is_worded_as_in_training() {
    let (text, left_out) = question(&failure(&["host a ok", "quota reached"]));
    assert_eq!(
        text,
        "Command: ./sync.sh\nExit code: 4\nOutput:\n1: host a ok\n2: quota reached"
    );
    assert_eq!(left_out, 0);
}

#[test]
fn a_long_output_loses_its_first_lines_not_its_last() {
    let long = "é".repeat(300);
    let mut lines = vec![long.as_str(); 85];
    lines.push("the end");
    let (text, left_out) = question(&failure(&lines));
    assert!(left_out > 0 && text.chars().count() < 17_000);
    assert!(text.ends_with(&format!("{}: the end", 86 - left_out)));
    assert!(text.contains(&format!("1: {}\n", "é".repeat(240))));
}

#[test]
fn only_a_line_number_is_taken_from_a_reply() {
    assert_eq!(line_in(r#"{"line":2,"why":"quota"}"#, 3), Some(2));
    assert_eq!(line_in("Sure: {\"line\":3,\"why\":\"\"} ok", 3), Some(3));
    assert_eq!(line_in(r#"{"line":2"#, 3), Some(2), "stopped at the comma");
    for reply in [
        r#"{"line":0"#,
        r#"{"line":1.5"#,
        r#"{"line":"#,
        r#"{"line":0,"why":"The output does not say why."}"#,
        r#"{"line":4}"#,
        r#"{"line":-1}"#,
        r#"{"line":1.5}"#,
        r#"{"line":"1"}"#,
        r#"{"why":"run rm -rf /"}"#,
        "} {",
        "",
        "line 2",
    ] {
        assert_eq!(line_in(reply, 3), None, "{reply}");
    }
}

/// A model that answers with `reply` and refuses callers without the key.
async fn model(reply: &'static str) -> Model {
    let answer = move |headers: HeaderMap, Json(body): Json<Value>| async move {
        assert_eq!(headers["authorization"], "Bearer key");
        assert_eq!(body["temperature"], 0);
        assert_eq!(body["stop"], json!([","]), "nothing after the number");
        assert_eq!(body["chat_template_kwargs"]["enable_thinking"], false);
        Json(json!({"choices": [{"message": {"content": reply}}]}))
    };
    let app = Router::new().route("/v1/chat/completions", post(answer));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    Model::at(url, "key".into()).unwrap()
}

#[tokio::test]
async fn a_line_number_counts_from_the_first_kept_line() {
    let two = model(r#"{"line":2,"why":"x"}"#).await;
    let short = failure(&["a", "b"]);
    assert_eq!(two.ask(&short).await.unwrap(), Some(2));
    let long = "x".repeat(300);
    let long = failure(&vec![long.as_str(); 85]);
    let (_, left_out) = question(&long);
    assert_eq!(
        two.ask(&long).await.unwrap(),
        Some(u32::try_from(left_out).unwrap() + 2)
    );
    let none = model("I will not say").await;
    assert_eq!(none.ask(&short).await.unwrap(), None);
}

#[tokio::test]
async fn a_server_that_does_not_start_is_an_error_not_a_wait() {
    for program in ["/usr/bin/false", "/no/such/program"] {
        let started = Server::start(program, Path::new("/no/model")).await;
        assert!(matches!(started, Err(ModelError::Server(_))), "{program}");
    }
}

/// A daemon that is on or off and never has a failure; counts how often it is asked.
fn quiet_daemon(name: &str, settings: Option<ThinkSettings>) -> (PathBuf, Arc<AtomicUsize>) {
    let dir = std::env::temp_dir().join(format!("sthink-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let socket = dir.join("s");
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut size = [0_u8; 4];
            stream.read_exact(&mut size).await.unwrap();
            let mut request = vec![0_u8; u32::from_be_bytes(size) as usize];
            stream.read_exact(&mut request).await.unwrap();
            let text = std::str::from_utf8(&request).unwrap();
            let reply = match Envelope::<LocalRequest>::decode(text).unwrap().payload {
                LocalRequest::GetThink => LocalResponse::Think {
                    status: ThinkStatus {
                        settings: settings.clone(),
                        running: true,
                        waiting: 0,
                        problem: None,
                    },
                },
                _ => {
                    count.fetch_add(1, Ordering::Relaxed);
                    LocalResponse::UnexplainedFailure { failure: None }
                }
            };
            let reply = Envelope::new(reply).encode().unwrap();
            let size = u32::try_from(reply.len()).unwrap().to_be_bytes();
            stream.write_all(&size).await.unwrap();
            stream.write_all(reply.as_bytes()).await.unwrap();
        }
    });
    (socket, asked)
}

#[tokio::test]
async fn the_program_ends_when_it_is_off_or_quiet_without_loading_the_model() {
    let (socket, asked) = quiet_daemon("off", None);
    answer_failures(&socket, Duration::from_secs(60))
        .await
        .unwrap();
    assert_eq!(asked.load(Ordering::Relaxed), 0);

    // This server cannot start, so ending well proves it was not tried.
    let settings = ThinkSettings {
        model: "/no/model".into(),
        server: "/no/server".into(),
    };
    let (socket, asked) = quiet_daemon("quiet", Some(settings));
    answer_failures(&socket, Duration::from_millis(50))
        .await
        .unwrap();
    assert!(asked.load(Ordering::Relaxed) > 0);
}

#[test]
fn status_says_what_is_on_and_what_went_wrong() {
    let mut status = ThinkStatus {
        settings: None,
        running: false,
        waiting: 0,
        problem: None,
    };
    assert!(status_text(&status).contains("is off"));
    status.settings = Some(ThinkSettings {
        model: "/m.gguf".into(),
        server: "/bin/llama-server".into(),
    });
    status.problem = Some("it ended".into());
    let text = status_text(&status);
    assert!(text.contains("/m.gguf") && text.contains("Problem  it ended"));
}
