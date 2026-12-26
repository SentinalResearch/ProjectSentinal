//! The full test of the local model: what it counts, and what it leaves behind.

#![allow(clippy::unwrap_used)]

use daemon::{
    audit::InputSource,
    thinking::{Answer, Places, Thinking},
};
use protocol::{ClientRequest, LocalModel, ModelChoice, ModelEngine, UnexplainedFailure};
use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

/// SHA-256 of "model".
const HASH: &str = "9372c470eeadd5ecd9c3c74c2b3cb633f8e2f2fad799250a0f70d652b6b825e4";

struct Machine(PathBuf);

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn program(path: &Path, script: &str) {
    std::fs::write(path, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

impl Machine {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("smodel-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("m.gguf"), "model").unwrap();
        program(&dir.join("sentinal-engine"), "");
        Machine(dir)
    }

    fn thinking(&self) -> Thinking {
        Thinking::load(&self.0)
            .with_known_models(vec![HASH.into()])
            .with_places(Places {
                models: Some(self.0.clone()),
                own_programs: Some(self.0.clone()),
                programs: Vec::new(),
            })
    }

    fn saved(&self) -> String {
        std::fs::read_to_string(self.0.join("model-tests.json")).unwrap_or_default()
    }
}

fn ask(thinking: &Thinking, request: ClientRequest) -> Result<LocalModel, String> {
    let by = InputSource {
        client_addr: "100.64.0.7".into(),
        device: None,
    };
    thinking
        .answer(request, &by)
        .map_err(|error| error.to_string())
}

fn test(run: bool) -> ClientRequest {
    ClientRequest::TestLocalModel { run }
}

fn turn_on(thinking: &Thinking) {
    let choice = Some(ModelChoice {
        model: HASH.into(),
        engine: ModelEngine::Sentinal,
    });
    ask(thinking, ClientRequest::SetLocalModel { choice }).unwrap();
}

fn line(line: Option<u32>, took_ms: u64) -> Answer {
    Answer {
        line,
        took_ms: Some(took_ms),
        load_ms: Some(640),
        ..Answer::default()
    }
}

fn answer(thinking: &Thinking, asked: &UnexplainedFailure, answer: Answer) {
    assert!(thinking.answered_try(asked.command_id, answer));
}

#[test]
fn it_counts_every_kind_of_answer_and_saves_only_numbers() {
    let machine = Machine::new("counts");
    let thinking = machine.thinking();
    let off = ask(&thinking, test(true)).unwrap_err();
    assert!(off.contains("turn the local model on"), "{off}");
    turn_on(&thinking);
    let started = ask(&thinking, test(true)).unwrap().test.unwrap();
    assert_eq!((started.done, started.total), (0, 120));
    assert!(ask(&thinking, test(true)).is_err(), "one at a time");

    let mut asked = 0;
    while let Some(failure) = thinking.next() {
        assert_eq!(
            thinking.next().as_ref(),
            Some(&failure),
            "until it is answered"
        );
        let reply = match asked {
            // `swiftc a.swift`: lines 1 and 3 both show the cause.
            0 => line(Some(3), 100),
            1 => line(Some(99), 50),
            2 => line(None, 50),
            3 => Answer {
                failed: true,
                took_ms: Some(9_999),
                ..Answer::default()
            },
            // The last 40 give no reason.
            80 => line(Some(1), 2_000),
            81.. => line(None, 100),
            _ => line(Some(99), 100),
        };
        answer(&thinking, &failure, reply);
        // Said twice, it counts once.
        answer(&thinking, &failure, reply);
        asked += 1;
        assert!(asked <= 120);
    }
    let now = thinking.local_model().unwrap();
    assert!(now.test.is_none() && now.results.len() == 1);
    let result = &now.results[0];
    assert_eq!(
        (result.model.as_str(), result.engine),
        (HASH, ModelEngine::Sentinal)
    );
    assert_eq!(result.release, daemon::DAEMON_VERSION);
    assert_eq!((result.failed, result.total), (1, 120));
    assert!(result.right >= 40 && result.made_up >= 1 && result.missed >= 1);
    let all = result.right + result.wrong_line + result.made_up + result.missed + result.failed;
    assert_eq!(all, 120);
    assert_eq!(
        (result.typical_ms, result.slowest_ms, result.load_ms),
        (Some(100), Some(2_000), Some(640))
    );
    assert!(result.at.0 > 1_700_000_000_000);
    let saved = machine.saved();
    assert!(saved.contains(HASH) && !saved.contains("swift"));

    // It survives a restart and another choice.
    let again = machine.thinking();
    turn_on(&again);
    assert_eq!(again.local_model().unwrap().results, now.results);
}

#[test]
fn it_waits_behind_the_owners_question_and_ends_without_a_result() {
    let machine = Machine::new("stops");
    let thinking = machine.thinking();
    turn_on(&thinking);
    ask(&thinking, test(true)).unwrap();
    let own = ClientRequest::TryLocalModel {
        id: 1,
        command: "make".into(),
        exit_code: 2,
        lines: vec!["mine".into()],
    };
    ask(&thinking, own).unwrap();
    assert_eq!(thinking.next().unwrap().lines, ["mine"]);
    let late = thinking.next().unwrap();

    assert!(ask(&thinking, test(false)).unwrap().test.is_none());
    assert!(thinking.next().is_none());
    // Its late answer does not count in the next one.
    ask(&thinking, test(true)).unwrap();
    thinking.next().unwrap();
    answer(&thinking, &late, line(None, 1));
    assert_eq!(thinking.local_model().unwrap().test.unwrap().done, 0);

    turn_on(&thinking);
    let now = thinking.local_model().unwrap();
    assert!(now.test.is_none() && now.results.is_empty());
    assert_eq!(machine.saved(), "");
}

#[test]
fn only_the_newest_thirty_results_are_kept() {
    let machine = Machine::new("many");
    let thinking = machine.thinking();
    turn_on(&thinking);
    for run in 1..=31 {
        ask(&thinking, test(true)).unwrap();
        while let Some(failure) = thinking.next() {
            answer(&thinking, &failure, line(None, run));
        }
    }
    let results = thinking.local_model().unwrap().results;
    assert_eq!(results.len(), 30);
    assert_eq!(results[0].slowest_ms, Some(2));
}

#[tokio::test]
async fn it_measures_memory_and_ends_with_the_program() {
    let machine = Machine::new("program");
    let thinking = Arc::new(machine.thinking());
    turn_on(&thinking);
    ask(&thinking, test(true)).unwrap();
    // Stands in for `sentinal think run` with a model loaded.
    let runner = machine.0.join("sentinal");
    program(
        &runner,
        "cd \"$(dirname \"$0\")\"\nsleep 60 &\ntouch loaded\nwhile [ ! -e break ]; do sleep 0.02; done; kill $!; echo 'no room' >&2; exit 3",
    );
    let (_stop, shutdown) = tokio::sync::watch::channel(false);
    tokio::spawn(
        thinking
            .clone()
            .supervise(runner, machine.0.join("socket"), shutdown),
    );
    let loaded = machine.0.join("loaded");
    until(|| loaded.exists() && thinking.status().unwrap().running).await;
    while let Some(failure) = thinking.next() {
        answer(&thinking, &failure, line(None, 1));
    }
    let memory = thinking.local_model().unwrap().results[0].memory_bytes;
    assert!(memory.is_some_and(|bytes| bytes > 0), "{memory:?}");

    ask(&thinking, test(true)).unwrap();
    thinking.next().unwrap();
    std::fs::write(machine.0.join("break"), "").unwrap();
    until(|| thinking.status().unwrap().problem.is_some()).await;
    let now = thinking.local_model().unwrap();
    assert_eq!(now.problem.as_deref(), Some("no room"));
    assert!(now.test.is_none() && now.results.len() == 1);
}

async fn until(done: impl Fn() -> bool) {
    for _ in 0..1_000 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("it did not happen");
}
