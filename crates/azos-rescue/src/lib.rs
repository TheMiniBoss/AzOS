//! Starts AzOS, watches it, and gives the desktop of Windows back when it fails.
#![cfg(windows)]

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use azos_core::rescue::{End, Limits, Next, Policy};
use azos_core::update::Folder;
use azos_windows::rescue::{Signals, VARIABLE};

/// Keeps `program` running. Returns why it stopped for good: the caller then restores the desktop.
/// `on_end` hears about each end, before the next start.
///
/// Before each start, the update that is ready in `folder` takes the place of `build`, the one that runs. If it then
/// fails for good, the programs it replaced come back.
pub fn keep_running(
    program: &Path,
    arguments: &[OsString],
    limits: Limits,
    (folder, build): (&Folder, Option<u32>),
    mut on_end: impl FnMut(End, Next),
) -> End {
    let clock = Instant::now();
    let mut policy = Policy::new(limits);
    let mut updated = None;
    loop {
        if let Some(build) = build {
            match folder.install(build) {
                Ok(None) => {}
                Ok(new) => {
                    updated = new;
                    policy = Policy::new(limits);
                }
                // The old programs are still there.
                Err(e) => eprintln!("The update could not be installed: {e}."),
            }
        }
        let end = run_once(program, arguments, &limits).unwrap_or(End::NotStarted);
        let mut next = policy.next(end, clock.elapsed());
        if next == Next::Restore
            && end != End::Quit
            && let Some(update) = updated.take()
        {
            match update.undo() {
                Ok(()) => {
                    next = Next::StartAgain;
                    policy = Policy::new(limits);
                }
                Err(e) => eprintln!("The last version could not be put back: {e}."),
            }
        }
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
