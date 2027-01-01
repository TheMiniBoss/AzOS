//! `azos-rescue PROGRAM [ARGUMENTS…]`: see `docs/FOUNDATION.md`. It writes nothing in the settings of Windows.

use std::process::ExitCode;

#[cfg(windows)]
fn main() -> ExitCode {
    use std::path::Path;

    use azos_core::rescue::{End, Limits, Next};
    use azos_core::update::{self, Folder};

    let mut arguments = std::env::args_os().skip(1);
    let Some(program) = arguments.next() else {
        azos_windows::taskbar::show(true);
        eprintln!(
            "azos-rescue PROGRAM [ARGUMENTS…]: starts a program, gives the Windows desktop back if it fails.\n\
             Alone, it only shows the taskbar again."
        );
        return ExitCode::FAILURE;
    };
    let arguments: Vec<_> = arguments.collect();
    let program = Path::new(&program);
    // A name alone is a program next to this one.
    let folder = match program.parent() {
        Some(folder) if folder != Path::new("") => Folder::new(folder),
        _ => azos_windows::update::folder().unwrap_or_else(|_| Folder::new("")),
    };
    let update = (&folder, update::build());
    let end = azos_rescue::keep_running(program, &arguments, Limits::default(), update, |end, next| {
        let what = match end {
            End::Quit => "AzOS was quit".into(),
            End::Update => "AzOS has an update".into(),
            End::NotStarted => "AzOS could not start".into(),
            End::NeverReady => "AzOS did not show in time".into(),
            End::Crashed(code) => format!("AzOS crashed (code {code:#x})"),
            End::Frozen => "AzOS stopped answering".into(),
        };
        let then = match next {
            Next::StartAgain => "starting it again",
            Next::Restore => "giving the Windows desktop back",
        };
        eprintln!("{what}: {then}.");
    });
    azos_windows::taskbar::show(true);
    if let Err(e) = azos_windows::desktop::restore() {
        eprintln!("The Windows desktop does not open: {e}. Press Ctrl+Shift+Esc, then run explorer.exe.");
        return ExitCode::FAILURE;
    }
    if end == End::Quit {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("azos-rescue only works on Windows");
    ExitCode::FAILURE
}
