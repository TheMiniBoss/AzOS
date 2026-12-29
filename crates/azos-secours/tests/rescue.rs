//! The rescue program with a stand-in for AzOS that quits, crashes, freezes or never shows.
#![cfg(windows)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use azos_core::rescue::{End, Limits, Next};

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
    let limits = Limits {
        ready: Duration::from_secs(4),
        beat: Duration::from_millis(700),
        ..Limits::default()
    };
    let mut ends = Vec::new();
    let started = Instant::now();
    let last = azos_secours::keep_running(&patient(), &[how.into()], limits, |end, next| {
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
    assert_eq!(ends("quitte"), [(End::Quit, Next::Restore)]);
}

#[test]
fn a_crash_is_started_again_then_given_up() {
    assert_eq!(ends("plante"), three_times(End::Crashed(3)));
}

#[test]
fn a_frozen_program_is_stopped() {
    assert_eq!(ends("bloque"), three_times(End::Frozen));
}

#[test]
fn a_program_that_never_shows_is_stopped() {
    assert_eq!(ends("muet"), three_times(End::NeverReady));
}

#[test]
fn a_missing_program_gives_the_desktop_back_at_once() {
    let mut ends = Vec::new();
    let missing = PathBuf::from(r"C:\AzOS\missing.exe");
    azos_secours::keep_running(&missing, &[], Limits::default(), |end, next| {
        ends.push((end, next))
    });
    assert_eq!(ends, [(End::NotStarted, Next::Restore)]);
}
