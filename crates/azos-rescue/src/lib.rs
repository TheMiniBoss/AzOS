//! Starts AzOS, watches it, and gives the desktop of Windows back when it fails.
#![cfg(windows)]

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use azos_core::rescue::{End, Limits, Next, Policy};
use azos_windows::rescue::{Signals, VARIABLE};

/// Keeps `program` running. Returns why it stopped for good: the caller then restores the desktop.
/// `on_end` hears about each end, before the next start.
pub fn keep_running(
    program: &Path,
    arguments: &[OsString],
    limits: Limits,
    mut on_end: impl FnMut(End, Next),
) -> End {
    let clock = Instant::now();
    let mut policy = Policy::new(limits);
    loop {
        let end = run_once(program, arguments, &limits).unwrap_or(End::NotStarted);
        let next = policy.next(end, clock.elapsed());
        on_end(end, next);
        if next == Next::Restore {
            return end;
        }
    }
}

fn run_once(program: &Path, arguments: &[OsString], limits: &Limits) -> std::io::Result<End> {
    let signals = Signals::new()?;
    let mut azos = Command::new(program)
        .args(arguments)
        .env(VARIABLE, signals.name())
        .spawn()?;
    signals.follow(&mut azos, limits)
}
