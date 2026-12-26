//! `sentinal think on` without a file: asking, fetching and checking the model.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use cli::think_download::{DownloadError, PublicModel};
use std::path::{Path, PathBuf};

/// A folder with a "published" file, and the folder it goes to.
fn published(name: &str, content: &str) -> (PublicModel, PathBuf) {
    let dir = std::env::temp_dir().join(format!("model-get-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("source.gguf");
    std::fs::write(&source, content).unwrap();
    let model = PublicModel {
        name: "m.gguf".into(),
        url: format!("file://{}", source.display()),
        // "the model"
        sha256: "36cc7e3d6f6200756c81e18470827e9dac1c602fcd87761cbb0b8f015611c098".into(),
        bytes: 9,
        protocols: "=file",
    };
    (model, dir.join("models"))
}

fn get(model: &PublicModel, dir: &Path, answer: &str) -> (Result<PathBuf, DownloadError>, String) {
    let mut out = Vec::new();
    let done = model.get(dir, false, true, &mut answer.as_bytes(), &mut out);
    (done, String::from_utf8(out).unwrap())
}

#[test]
fn the_published_model_is_the_signed_one_and_a_known_one() {
    let model = PublicModel::current();
    assert_eq!(model.name, "s2-r4-Q4_0.gguf");
    assert_eq!(model.sha256.len(), 64);
    assert_eq!(
        model.url,
        "https://github.com/SentinalResearch/ProjectSentinal/releases/download/model-1/s2-r4-Q4_0.gguf"
    );
    assert_eq!(model.protocols, "=https");
    let daemon = include_str!("../../daemon/src/thinking.rs");
    assert!(daemon.contains(&model.sha256), "sentinald would refuse it");
}

#[test]
fn it_says_what_and_from_where_then_downloads_once() {
    let (model, dir) = published("once", "the model");
    let (done, said) = get(&model, &dir, "y\n");
    assert_eq!(std::fs::read_to_string(done.unwrap()).unwrap(), "the model");
    for part in ["GB", &model.url, "Apache License 2.0", "models", "[y/N]"] {
        assert!(said.contains(part), "{part}: {said}");
    }
    assert!(!dir.join("m.gguf.part").exists());
    let (again, said) = get(&model, &dir, "");
    assert!(again.is_ok() && said.is_empty(), "no second question");
}

#[test]
fn nothing_is_downloaded_without_a_yes() {
    let (model, dir) = published("no", "the model");
    for answer in ["", "\n", "n\n", "maybe\n"] {
        let (done, _) = get(&model, &dir, answer);
        assert!(matches!(done, Err(DownloadError::Declined)), "{answer:?}");
    }
    let nobody = model.get(&dir, false, false, &mut "y\n".as_bytes(), &mut Vec::new());
    assert!(matches!(nobody, Err(DownloadError::Unasked(_))));
    assert!(!dir.exists());
    let yes = model.get(&dir, true, false, &mut "".as_bytes(), &mut Vec::new());
    assert!(yes.is_ok());
}

#[test]
fn an_interrupted_download_goes_on() {
    let (model, dir) = published("on", "XXX model");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("m.gguf.part"), "the").unwrap();
    let (done, _) = get(&model, &dir, "y\n");
    assert_eq!(std::fs::read_to_string(done.unwrap()).unwrap(), "the model");
}

#[test]
fn another_file_is_deleted_and_never_used() {
    let (model, dir) = published("wrong", "th3 model");
    let (done, _) = get(&model, &dir, "y\n");
    assert!(matches!(done, Err(DownloadError::Wrong)));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
}

#[test]
fn a_leftover_that_is_too_long_starts_again() {
    let (model, dir) = published("long", "the model");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("m.gguf.part"), "far too long").unwrap();
    assert!(get(&model, &dir, "y\n").0.is_ok());
}

#[test]
fn a_disk_without_room_and_a_missing_file_are_said() {
    let (mut model, dir) = published("full", "the model");
    model.bytes = 1 << 60;
    let (done, _) = get(&model, &dir, "y\n");
    assert!(matches!(done, Err(DownloadError::Full { .. })), "{done:?}");
    let (mut model, dir) = published("gone", "the model");
    model.url.push_str(".gone");
    let (done, _) = get(&model, &dir, "y\n");
    let error = done.unwrap_err().to_string();
    assert!(error.contains("goes on where it stopped"), "{error}");
}

#[test]
fn only_https_is_followed() {
    let (mut model, dir) = published("https", "the model");
    model.protocols = "=https";
    assert!(matches!(
        get(&model, &dir, "y\n").0,
        Err(DownloadError::Stopped(_))
    ));
}
