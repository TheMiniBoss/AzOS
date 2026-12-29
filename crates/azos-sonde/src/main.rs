//! `azos-sonde`: shows in a terminal what the foundation of AzOS sees. Only `volume` and `muet` change
//! something in Windows.

use std::process::ExitCode;

use azos_core::shortcuts::{BadShortcut, Shortcut};
use azos_core::status::{Network, Status};
use azos_core::windows::{Window, WindowChange, WindowList};

const HELP: &str = "\
azos-sonde : ce que le socle d'AzOS voit de Windows.

  azos-sonde systeme     la version de Windows
  azos-sonde fenetres    les fenêtres ouvertes, par application
  azos-sonde suivre      les mêmes, puis chaque changement en direct (Ctrl+C pour arrêter)
  azos-sonde applis      les applications installées et leur identité
  azos-sonde lancer ID   lance l'application qui a cette identité
  azos-sonde icone ID FICHIER.png
                         enregistre l'icône d'une application (ou d'un programme, par son chemin)
  azos-sonde etat        le son, le réseau et la batterie
  azos-sonde suivre-etat les mêmes, puis chaque changement en direct (Ctrl+C pour arrêter)
  azos-sonde volume 30   règle le volume de Windows, de 0 à 100
  azos-sonde muet oui    coupe le son de Windows (non : le remet)
  azos-sonde raccourci Ctrl+Alt+Espace
                         écoute ce raccourci depuis toutes les applications (Ctrl+C pour arrêter)
  azos-sonde aide        cette aide";

#[derive(Debug, PartialEq, Eq)]
enum Command {
    System,
    Windows,
    Watch,
    Apps,
    Launch(String),
    Icon { of: String, file: String },
    Status,
    WatchStatus,
    Volume(u8),
    Mute(bool),
    Shortcut(Shortcut),
    Help,
}

fn parse(args: &[String]) -> Result<Command, String> {
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["systeme"] => Ok(Command::System),
        ["fenetres"] => Ok(Command::Windows),
        ["suivre"] => Ok(Command::Watch),
        ["applis"] => Ok(Command::Apps),
        ["lancer", id] => Ok(Command::Launch(id.into())),
        ["icone", of, file] => Ok(Command::Icon {
            of: of.into(),
            file: file.into(),
        }),
        ["etat"] => Ok(Command::Status),
        ["suivre-etat"] => Ok(Command::WatchStatus),
        ["volume", volume] => match volume.parse() {
            Ok(volume @ 0..=100) => Ok(Command::Volume(volume)),
            _ => Err(format!("le volume va de 0 à 100, pas {volume}")),
        },
        ["muet", "oui"] => Ok(Command::Mute(true)),
        ["muet", "non"] => Ok(Command::Mute(false)),
        ["raccourci", shortcut] => shortcut.parse().map(Command::Shortcut).map_err(|e| match e {
            BadShortcut::UnknownKey(key) => format!("touche inconnue : {key}"),
            BadShortcut::NotOneKey => {
                "un raccourci a une seule touche en plus de Ctrl, Alt, Maj et Win".into()
            }
            BadShortcut::NeedsModifier => "ajoute Ctrl, Alt ou Win à ce raccourci".into(),
        }),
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

/// The windows under the name of their app; `*` marks the one in use.
#[cfg_attr(not(windows), allow(dead_code))]
fn by_app(list: &WindowList) -> String {
    let mut text = String::new();
    for (_, windows) in list.by_app() {
        text += &format!("{}\n", app_name(windows[0]));
        for window in windows {
            let mark = if list.active() == Some(window.id) {
                '*'
            } else {
                ' '
            };
            let minimized = if window.minimized { " (réduite)" } else { "" };
            text += &format!("  {mark} {}{minimized}\n", window.title);
        }
    }
    if text.is_empty() {
        text = "Aucune fenêtre ouverte.\n".into();
    }
    text
}

/// One line per change.
#[cfg_attr(not(windows), allow(dead_code))]
fn line(change: &WindowChange) -> String {
    match change {
        WindowChange::Opened(w) => format!("+ {:#x} {} : {}", w.id.0, app_name(w), w.title),
        WindowChange::Changed(w) if w.minimized => format!("~ {:#x} {} (réduite)", w.id.0, w.title),
        WindowChange::Changed(w) => format!("~ {:#x} {}", w.id.0, w.title),
        WindowChange::Closed(id) => format!("- {:#x}", id.0),
        WindowChange::Activated(Some(id)) => format!("> {:#x} active", id.0),
        WindowChange::Activated(None) => "> aucune fenêtre active".into(),
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn status_line(status: &Status) -> String {
    let sound = match status.sound {
        Some(s) if s.muted => format!("son coupé (volume {} %)", s.volume),
        Some(s) => format!("volume {} %", s.volume),
        None => "pas de sortie son".into(),
    };
    let network = match status.network {
        Network::Offline => "hors ligne",
        Network::Limited => "réseau sans Internet",
        Network::Internet => "Internet",
    };
    let battery = match status.battery {
        Some(b) => {
            let state = match b.left {
                _ if b.charging => ", en charge".into(),
                _ if b.plugged => ", sur secteur".into(),
                Some(left) => format!(", encore {} min", left.as_secs() / 60),
                None => String::new(),
            };
            format!("batterie {} %{state}", b.level)
        }
        None => "pas de batterie".into(),
    };
    format!("{sound} | {network} | {battery}")
}

/// The name of the program, without its folder; the identity of a Store app, whose program is shared.
#[cfg_attr(not(windows), allow(dead_code))]
fn app_name(window: &Window) -> String {
    let program = window
        .program
        .as_deref()
        .and_then(|p| p.rsplit(['\\', '/']).next());
    match (program, &window.app_id) {
        (Some("ApplicationFrameHost.exe") | None, Some(id)) => id.clone(),
        (Some(program), _) => program.into(),
        (None, None) => format!("processus {}", window.process),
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
        Command::Windows => {
            let mut list = WindowList::default();
            list.update(azos_windows::windows::snapshot().map_err(|e| e.message())?);
            print!("{}", by_app(&list));
        }
        Command::Watch => {
            let (send, changes) = std::sync::mpsc::channel();
            let _watcher = azos_windows::windows::Watcher::new(move |change| {
                let _ = send.send(change);
            })
            .map_err(|e| e.message())?;
            for change in changes {
                println!("{}", line(&change));
            }
        }
        Command::Apps => {
            for app in azos_windows::apps::installed().map_err(|e| e.message())? {
                println!("{}\n    {}", app.name, app.id);
            }
        }
        Command::Launch(id) => azos_windows::apps::launch(&id).map_err(|e| e.message())?,
        Command::Icon { of, file } => {
            use azos_windows::apps::{app_icon, program_icon};
            let icon = app_icon(&of, 256)
                .or_else(|_| program_icon(&of, 256))
                .map_err(|e| e.message())?;
            save(&icon, &file).map_err(|e| format!("{file} : {e}"))?;
            println!("{file} : {} × {}", icon.width, icon.height);
        }
        Command::Status => println!("{}", status_line(&azos_windows::status::read())),
        Command::WatchStatus => {
            let (send, states) = std::sync::mpsc::channel();
            let _watcher = azos_windows::status::Watcher::new(move |status| {
                let _ = send.send(status);
            })
            .map_err(|e| e.message())?;
            for status in states {
                println!("{}", status_line(&status));
            }
        }
        Command::Volume(volume) => azos_windows::status::set_volume(volume).map_err(|e| e.message())?,
        Command::Mute(muted) => azos_windows::status::set_muted(muted).map_err(|e| e.message())?,
        Command::Shortcut(shortcut) => {
            let (send, presses) = std::sync::mpsc::channel();
            let (_held, given) = azos_windows::shortcuts::Shortcuts::new(vec![shortcut], move |_| {
                let _ = send.send(());
            })
            .map_err(|e| e.message())?;
            for result in given {
                result.map_err(|e| format!("Windows refuse {shortcut} : {}", e.message()))?;
            }
            println!("J'écoute {shortcut}.");
            for () in presses {
                println!("{shortcut}");
            }
        }
        Command::Help => {}
    }
    Ok(())
}

#[cfg(windows)]
fn save(icon: &azos_core::apps::Icon, file: &str) -> Result<(), Box<dyn std::error::Error>> {
    // An existing file is kept.
    let file = std::fs::File::create_new(file)?;
    let mut encoder = png::Encoder::new(file, icon.width, icon.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&icon.rgba)?;
    Ok(())
}

#[cfg(not(windows))]
fn run(_: Command) -> Result<(), String> {
    Err("azos-sonde ne marche que sur Windows".into())
}

#[cfg(test)]
mod tests {
    use azos_core::windows::{Snapshot, WindowId};

    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn reads_the_commands() {
        assert_eq!(parse(&words("systeme")), Ok(Command::System));
        assert_eq!(
            parse(&words("lancer Chrome")),
            Ok(Command::Launch("Chrome".into()))
        );
        assert_eq!(
            parse(&words("icone Chrome c.png")),
            Ok(Command::Icon {
                of: "Chrome".into(),
                file: "c.png".into()
            })
        );
        assert_eq!(parse(&words("volume 30")), Ok(Command::Volume(30)));
        assert!(parse(&words("volume 130")).is_err());
        assert!(parse(&words("raccourci Ctrl+Alt+Espace")).is_ok());
        assert!(parse(&words("raccourci A")).is_err());
        assert!(parse(&words("lancer")).is_err());
        assert_eq!(parse(&words("")), Ok(Command::Help));
        assert!(parse(&words("systeme encore")).is_err());
    }

    fn window(id: isize, program: &str, title: &str) -> Window {
        Window {
            id: WindowId(id),
            title: title.into(),
            process: 1,
            program: Some(program.into()),
            app_id: None,
            minimized: false,
        }
    }

    #[test]
    fn lists_the_windows_by_app() {
        let mut list = WindowList::default();
        let small = Window {
            minimized: true,
            ..window(3, r"C:\Windows\notepad.exe", "Courses")
        };
        list.update(Snapshot {
            windows: vec![
                window(1, r"C:\Windows\notepad.exe", "Notes"),
                window(2, r"C:\chrome.exe", "Veka"),
                small,
            ],
            active: Some(WindowId(2)),
        });
        assert_eq!(
            by_app(&list),
            "notepad.exe\n    Notes\n    Courses (réduite)\nchrome.exe\n  * Veka\n"
        );
    }

    #[test]
    fn names_a_store_app_by_its_identity() {
        let mut calculator = window(1, r"C:\Windows\System32\ApplicationFrameHost.exe", "Calculatrice");
        calculator.app_id = Some("Microsoft.WindowsCalculator!App".into());
        assert_eq!(app_name(&calculator), "Microsoft.WindowsCalculator!App");
    }
}
