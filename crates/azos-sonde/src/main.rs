//! `azos-sonde`: shows in a terminal what the foundation of AzOS sees. It changes nothing in Windows.

use std::process::ExitCode;

const HELP: &str = "\
azos-sonde : ce que le socle d'AzOS voit de Windows. Ne modifie rien.

  azos-sonde systeme     la version de Windows
  azos-sonde aide        cette aide";

#[derive(Debug, PartialEq, Eq)]
enum Command {
    System,
    Help,
}

fn parse(args: &[String]) -> Result<Command, String> {
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["systeme"] => Ok(Command::System),
        [] | ["aide" | "--help" | "-h"] => Ok(Command::Help),
        _ => Err(format!("commande inconnue : {}", args.join(" "))),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = parse(&args).and_then(|command| match command {
        Command::Help => {
            println!("{HELP}");
            Ok(())
        }
        command => run(command),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}\n\n{HELP}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn run(command: Command) -> Result<(), String> {
    match command {
        Command::System => {
            let version = azos_windows::system::version().map_err(|e| e.message())?;
            println!("{version}");
            if !version.is_supported() {
                println!("AzOS demande Windows 11.");
            }
        }
        Command::Help => {}
    }
    Ok(())
}

#[cfg(not(windows))]
fn run(_: Command) -> Result<(), String> {
    Err("azos-sonde ne marche que sur Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn reads_the_commands() {
        assert_eq!(parse(&words("systeme")), Ok(Command::System));
        assert_eq!(parse(&words("")), Ok(Command::Help));
        assert!(parse(&words("systeme encore")).is_err());
    }
}
