//! Reasons, near misses and the recorder of a Command's last lines (6.6).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use protocol::FailureReason::{self, *};
use watcher::failure::{explain, MAX_LINES, MAX_LINE_CHARS};
use watcher::FailureRecorder;

fn found(command: &str, exit_code: i32, output: &str) -> (FailureReason, Option<String>) {
    let lines: Vec<String> = output.lines().map(String::from).collect();
    let failure = explain(command, exit_code, &lines).expect("a failure");
    (failure.reason, failure.proof)
}

#[test]
fn every_reason_is_recognised_with_its_line() {
    let trace = "Traceback (most recent call last):\n  File \"t.py\", line 1, in <module>\n    x\n";
    for (command, exit_code, output, reason, proof) in [
        ("python t.py", 1, format!("{trace}torch.OutOfMemoryError: CUDA out of memory. Tried to allocate 2.00 GiB"), OutOfGpuMemory, "torch.OutOfMemoryError: CUDA out of memory. Tried to allocate 2.00 GiB"),
        ("bash t.sh", 1, "t.sh: line 3: 4211 Killed                  python x.py".into(), Killed, "t.sh: line 3: 4211 Killed                  python x.py"),
        ("python t.py", 1, format!("{trace}ModuleNotFoundError: No module named 'torch'"), MissingModule, "ModuleNotFoundError: No module named 'torch'"),
        ("cat a.txt", 1, "cat: a.txt: No such file or directory".into(), MissingFile, "cat: a.txt: No such file or directory"),
        ("pythn t.py", 127, "zsh: command not found: pythn".into(), CommandNotFound, "zsh: command not found: pythn"),
        ("touch /etc/a", 1, "touch: /etc/a: Permission denied".into(), PermissionDenied, "touch: /etc/a: Permission denied"),
        ("node s.js", 1, "node:net:1\n\nError: listen EADDRINUSE: address already in use :::3000\n    at Server.setup (node:net:1)\n  code: 'EADDRINUSE',".into(), PortInUse, "Error: listen EADDRINUSE: address already in use :::3000"),
        ("cp a b", 1, "cp: b: No space left on device".into(), DiskFull, "cp: b: No space left on device"),
        ("pytest", 1, "tests/test_a.py F\nE   assert 3 == 4\nFAILED tests/test_a.py::test_total - assert 3 == 4\n===== 1 failed, 2 passed in 0.10s =====".into(), TestFailed, "FAILED tests/test_a.py::test_total - assert 3 == 4"),
        ("cargo test", 101, "thread 'adds' panicked at src/lib.rs:4:9:\nassertion failed: sum\ntest result: FAILED. 0 passed; 1 failed".into(), TestFailed, "assertion failed: sum"),
        ("make", 2, "cc -c a.c\na.c:3:5: error: expected ';'\na.c:9:1: error: unknown type\nmake: *** [a.o] Error 1".into(), BuildFailed, "a.c:3:5: error: expected ';'"),
        ("git push", 128, "fatal: 'origin' does not appear to be a git repository\nfatal: Could not read from remote repository.".into(), ProgramError, "fatal: 'origin' does not appear to be a git repository"),
    ] {
        assert_eq!(found(command, exit_code, &output), (reason, Some(proof.to_string())), "{command}");
    }
}

#[test]
fn the_exit_code_alone_names_three_reasons() {
    assert_eq!(found("x", 127, ""), (CommandNotFound, None));
    assert_eq!(found("./x", 126, ""), (PermissionDenied, None));
    assert_eq!(found("./x", 137, "step 4"), (Killed, None));
    assert_eq!(found("./x", 4, ""), (Unknown, None));
}

#[test]
fn harmless_lines_are_not_a_reason() {
    for output in [
        "0 errors, 2 warnings",
        "no such luck",
        "error: timeout, retrying\nok",
        "fetch: Permission denied, skipping",
        "the word Traceback in a sentence\ndone",
        "make: *** [deploy] Error 7",
        "error handler installed\nstep 1 ok",
        "accuracy 0.91\nerror rate 0.09",
        "torch.distributed.elastic.multiprocessing.errors.ChildFailedError:",
    ] {
        assert_eq!(found("bash run.sh", 3, output), (Unknown, None), "{output}");
    }
}

#[test]
fn an_error_long_before_the_end_is_not_blamed() {
    let mut output = "ls: cache: No such file or directory\n".to_string();
    output.push_str(&"step ok\n".repeat(30));
    assert_eq!(found("bash run.sh", 1, &output), (Unknown, None));
}

#[test]
fn success_and_what_a_person_stopped_are_not_explained() {
    for exit_code in [0, 130, 131, 141, 146, 148] {
        assert!(explain("x", exit_code, &["error: no".to_string()]).is_none());
    }
    assert!(explain("grep foo a.txt", 1, &[]).is_none());
    assert!(explain("cat a | grep foo", 1, &[]).is_none());
    assert!(explain(
        "grep foo a.txt",
        2,
        &["grep: a.txt: No such file or directory".into()]
    )
    .is_some());
}

#[test]
fn a_secret_in_the_proof_is_hidden() {
    let (_, proof) = found("deploy", 1, "error: login failed for token=abc123secret");
    assert_eq!(proof.unwrap(), "error: login failed for token=[redacted]");
}

#[test]
fn the_recorder_explains_colored_output_split_anywhere() {
    let output = b"building\r\n\x1b[31mfatal: bad revision\x1b[0m\r\n";
    for split in 0..output.len() {
        let mut recorder = FailureRecorder::default();
        recorder.start();
        recorder.output(&output[..split]);
        recorder.output(&output[split..]);
        let failure = recorder.finish("git show x", 128).unwrap();
        assert_eq!(failure.proof.as_deref(), Some("fatal: bad revision"));
    }
}

#[test]
fn the_first_compiler_error_survives_a_long_build() {
    let mut recorder = FailureRecorder::default();
    recorder.start();
    recorder.output(b"a.c:3:5: error: expected ';'\nb.c:1:1: error: second\n");
    for number in 0..500 {
        recorder.output(format!("cc -c file{number}.c\n").as_bytes());
    }
    let failure = recorder.finish("make", 2).unwrap();
    assert_eq!(
        failure.proof.as_deref(),
        Some("a.c:3:5: error: expected ';'")
    );
    // The rules use the first error; the model also gets the later early ones.
    let lines = recorder.saved_lines();
    assert_eq!(lines.len(), MAX_LINES + 2);
    assert_eq!(lines[0], "a.c:3:5: error: expected ';'");
    assert_eq!(lines[1], "b.c:1:1: error: second");
}

#[test]
fn lines_are_bounded_and_a_new_command_starts_empty() {
    let mut recorder = FailureRecorder::default();
    recorder.output(b"before any command\n");
    assert!(recorder.saved_lines().is_empty());
    recorder.start();
    recorder.output("é".repeat(5_000).as_bytes());
    recorder.finish("x", 1);
    assert_eq!(recorder.saved_lines()[0].chars().count(), MAX_LINE_CHARS);
    recorder.output(b"fatal: from the prompt\n");
    recorder.start();
    let failure = recorder.finish("x", 1).unwrap();
    assert_eq!((failure.reason, failure.proof), (Unknown, None));
}

#[test]
fn a_full_screen_program_is_explained_by_its_exit_code_only() {
    let mut recorder = FailureRecorder::default();
    recorder.start();
    recorder.output(b"\x1b[?1049hfatal: drawn text\n");
    assert!(recorder.finish("vim", 1).is_none());
    recorder.start();
    recorder.output(b"\x1b[?1049h");
    assert_eq!(recorder.finish("vim", 137).unwrap().reason, Killed);
}

#[test]
fn a_kill_after_high_memory_says_how_high() {
    let mut recorder = FailureRecorder::default();
    recorder.start();
    recorder.memory_high(96.6);
    assert_eq!(
        recorder.finish("./x", 137).unwrap().memory_percent,
        Some(97)
    );
    recorder.start();
    assert_eq!(recorder.finish("./x", 137).unwrap().memory_percent, None);
}

#[test]
fn make_waiting_for_its_other_jobs_is_not_a_cause() {
    let lines = ["cc -c a.c", "make: *** Waiting for unfinished jobs...."].map(String::from);
    let failure = watcher::failure::explain("make -j8", 2, &lines).unwrap();
    assert_eq!((failure.reason, failure.proof), (Unknown, None));
}

#[test]
fn early_errors_are_kept_for_the_model_but_do_not_feed_the_rules() {
    let mut recorder = FailureRecorder::default();
    recorder.start();
    recorder.output(b"error: the disk went away\nwarning: error: harmless\n");
    for step in 0..200 {
        recorder.output(format!("step {step}\n").as_bytes());
    }
    let failure = recorder.finish("./x", 1).unwrap();
    assert_eq!((failure.reason, failure.proof), (Unknown, None));
    let lines = recorder.saved_lines();
    assert_eq!(lines.len(), 81);
    assert_eq!(lines[0], "error: the disk went away");
    assert_eq!(lines[1], "step 120");
}
