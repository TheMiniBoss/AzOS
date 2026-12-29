//! `azos-secours PROGRAM [ARGUMENTS…]`: see `docs/SOCLE.md`. It writes nothing in the settings of Windows.

use std::process::ExitCode;

#[cfg(windows)]
fn main() -> ExitCode {
    use azos_core::rescue::{End, Limits, Next};

    let mut arguments = std::env::args_os().skip(1);
    let Some(program) = arguments.next() else {
        eprintln!(
            "azos-secours PROGRAMME [ARGUMENTS…] : lance un programme et rend le bureau Windows s'il échoue"
        );
        return ExitCode::FAILURE;
    };
    let arguments: Vec<_> = arguments.collect();
    let end = azos_secours::keep_running(program.as_ref(), &arguments, Limits::default(), |end, next| {
        let what = match end {
            End::Quit => "AzOS a été quitté".into(),
            End::NotStarted => "AzOS n'a pas pu être lancé".into(),
            End::NeverReady => "AzOS ne s'est pas affiché à temps".into(),
            End::Crashed(code) => format!("AzOS a planté (code {code:#x})"),
            End::Frozen => "AzOS ne répondait plus".into(),
        };
        let then = match next {
            Next::StartAgain => "je le relance",
            Next::Restore => "je rends le bureau Windows",
        };
        eprintln!("{what} : {then}.");
    });
    if let Err(e) = azos_windows::desktop::restore() {
        eprintln!("Le bureau Windows ne s'ouvre pas : {e}. Ctrl+Maj+Échap, puis exécuter explorer.exe.");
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
    eprintln!("azos-secours ne marche que sur Windows");
    ExitCode::FAILURE
}
