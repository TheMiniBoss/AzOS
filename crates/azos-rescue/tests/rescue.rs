//! The rescue program with a stand-in for AzOS that quits, crashes, freezes or never shows.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use azos_core::rescue::{End, Limits, Next};
use azos_core::update::{Folder, PROGRAMS};

/// `examples/patient.rs`, which `cargo test` builds next to this test.
fn patient() -> PathBuf {
    let test = std::env::current_exe().unwrap();
    let path = test
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples")
        .join("patient.exe");
    assert!(
        path.exists(),
        "{path:?} is missing: run the tests of the whole package"
    );
    path
}

/// Every end of the stand-in, with what was decided.
fn ends(how: &str) -> Vec<(End, Next)> {
    ends_of(&patient(), how, &Folder::new(""), None)
}

fn ends_of(program: &Path, how: &str, folder: &Folder, build: Option<u32>) -> Vec<(End, Next)> {
    let limits = Limits {
        ready: Duration::from_secs(4),
        beat: Duration::from_millis(700),
        ..Limits::default()
    };
    let mut ends = Vec::new();
    let started = Instant::now();
    let last = azos_rescue::keep_running(program, &[how.into()], limits, (folder, build), |end, next| {
        ends.push((end, next))
    });
    assert_eq!(ends.last().map(|e| e.0), Some(last));
    assert!(
        started.elapsed() < Duration::from_secs(40),
        "a frozen program was left running"
    );
    ends
}

fn three_times(end: End) -> Vec<(End, Next)> {
    vec![
        (end, Next::StartAgain),
        (end, Next::StartAgain),
        (end, Next::Restore),
    ]
}

#[test]
fn a_normal_exit_is_not_started_again() {
    assert_eq!(ends("quit"), [(End::Quit, Next::Restore)]);
}

#[test]
fn a_crash_is_started_again_then_given_up() {
    assert_eq!(ends("crash"), three_times(End::Crashed(3)));
}

#[test]
fn a_frozen_program_is_stopped() {
    assert_eq!(ends("freeze"), three_times(End::Frozen));
}

#[test]
fn a_program_that_never_shows_is_stopped() {
    assert_eq!(ends("silent"), three_times(End::NeverReady));
}

#[test]
fn a_missing_program_gives_the_desktop_back_at_once() {
    let mut ends = Vec::new();
    let missing = PathBuf::from(r"C:\AzOS\missing.exe");
    azos_rescue::keep_running(
        &missing,
        &[],
        Limits::default(),
        (&Folder::new(""), None),
        |end, next| ends.push((end, next)),
    );
    assert_eq!(ends, [(End::NotStarted, Next::Restore)]);
}

/// Build 1 of AzOS, with `new` as the next one, which it will ask for. Gives every end, and the program left in place.
fn update(name: &str, new: &[u8]) -> (Vec<(End, Next)>, Vec<u8>) {
    let path = std::env::temp_dir().join(format!("azos-rescue-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    let folder = Folder::new(&path);
    let ready = folder.clear().unwrap();
    for program in PROGRAMS {
        std::fs::copy(patient(), path.join(program)).unwrap();
        std::fs::write(ready.join(program), new).unwrap();
    }
    folder.finish(2).unwrap();
    std::fs::rename(&ready, ready.with_file_name("later")).unwrap();
    let program = path.join("azos.exe");
    let ends = ends_of(&program, "update", &folder, Some(1));
    let left = std::fs::read(&program).unwrap();
    let _ = std::fs::remove_dir_all(&path);
    (ends, left)
}

#[test]
fn an_update_takes_the_place_of_azos() {
    // The same program with a few bytes more, which Windows does not read.
    let mut new = std::fs::read(patient()).unwrap();
    new.extend(b"new");
    let (ends, left) = update("good", &new);
    assert_eq!(
        ends,
        [(End::Update, Next::StartAgain), (End::Quit, Next::Restore)]
    );
    assert!(left == new, "the new program is not in place");
}

#[test]
fn an_update_that_does_not_start_is_undone() {
    let (ends, left) = update("bad", b"not a program");
    assert_eq!(
        ends,
        [
            (End::Update, Next::StartAgain),
            (End::NotStarted, Next::StartAgain),
            (End::Quit, Next::Restore),
        ]
    );
    assert!(
        left == std::fs::read(patient()).unwrap(),
        "the old program is not back"
    );
}
