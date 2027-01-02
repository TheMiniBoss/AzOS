//! `azos-probe`: shows in a terminal what the foundation of AzOS sees. Only `volume` and `mute` change
//! something in Windows.

use std::process::ExitCode;

use azos_core::shortcuts::{BadShortcut, Shortcut};
use azos_core::status::{Network, Status};
use azos_core::windows::{Window, WindowChange, WindowList};

const HELP: &str = "\
azos-probe: what the foundation of AzOS sees of Windows.

  azos-probe system        the version of Windows
  azos-probe windows       the open windows, by app
  azos-probe watch         the same, then each change live (Ctrl+C to stop)
  azos-probe buttons       the buttons of the open windows, where AzOS can put its own
  azos-probe apps          the installed apps and their identity
  azos-probe launch ID     starts the app with this identity
  azos-probe icon ID FILE.png
                           saves the icon of an app (or of a program, by its path)
  azos-probe status        sound, network and battery
  azos-probe watch-status  the same, then each change live (Ctrl+C to stop)
  azos-probe media         what an app plays
  azos-probe notes         what the apps told
  azos-probe volume 30     sets the volume of Windows, from 0 to 100
  azos-probe mute on       mutes Windows (off: unmutes it)
  azos-probe shortcut Ctrl+Alt+Space
                           listens to this shortcut from every app (Ctrl+C to stop)
  azos-probe help          this help";

#[derive(Debug, PartialEq, Eq)]
enum Command {
    System,
    Windows,
    Watch,
    Buttons,
    Apps,
    Launch(String),
    Icon { of: String, file: String },
    Status,
    WatchStatus,
    Media,
    Notes,
    Volume(u8),
    Mute(bool),
    Shortcut(Shortcut),
    Help,
}

fn parse(args: &[String]) -> Result<Command, String> {
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["system"] => Ok(Command::System),
        ["windows"] => Ok(Command::Windows),
        ["watch"] => Ok(Command::Watch),
        ["buttons"] => Ok(Command::Buttons),
        ["apps"] => Ok(Command::Apps),
        ["launch", id] => Ok(Command::Launch(id.into())),
        ["icon", of, file] => Ok(Command::Icon {
            of: of.into(),
            file: file.into(),
        }),
        ["status"] => Ok(Command::Status),
        ["media"] => Ok(Command::Media),
        ["notes"] => Ok(Command::Notes),
        ["watch-status"] => Ok(Command::WatchStatus),
        ["volume", volume] => match volume.parse() {
            Ok(volume @ 0..=100) => Ok(Command::Volume(volume)),
            _ => Err(format!("the volume goes from 0 to 100, not {volume}")),
        },
        ["mute", "on"] => Ok(Command::Mute(true)),
        ["mute", "off"] => Ok(Command::Mute(false)),
        ["shortcut", shortcut] => shortcut.parse().map(Command::Shortcut).map_err(|e| match e {
            BadShortcut::UnknownKey(key) => format!("unknown key: {key}"),
            BadShortcut::NotOneKey => {
                "a shortcut has exactly one key besides Ctrl, Alt, Shift and Win".into()
            }
            BadShortcut::NeedsModifier => "add Ctrl, Alt or Win to this shortcut".into(),
        }),
        [] | ["help" | "--help" | "-h"] => Ok(Command::Help),
        _ => Err(format!("unknown command: {}", args.join(" "))),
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
            let minimized = if window.minimized { " (minimized)" } else { "" };
            text += &format!("  {mark} {}{minimized}\n", window.title);
        }
    }
    if text.is_empty() {
        text = "No open window.\n".into();
    }
    text
}

/// One line per change.
#[cfg_attr(not(windows), allow(dead_code))]
fn line(change: &WindowChange) -> String {
    match change {
        WindowChange::Opened(w) => format!("+ {:#x} {}: {}", w.id.0, app_name(w), w.title),
        WindowChange::Changed(w) if w.minimized => format!("~ {:#x} {} (minimized)", w.id.0, w.title),
        WindowChange::Changed(w) => format!("~ {:#x} {}", w.id.0, w.title),
        WindowChange::Closed(id) => format!("- {:#x}", id.0),
        WindowChange::Activated(Some(id)) => format!("> {:#x} active", id.0),
        WindowChange::Activated(None) => "> no active window".into(),
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn status_line(status: &Status) -> String {
    let sound = match status.sound {
        Some(s) if s.muted => format!("muted (volume {}%)", s.volume),
        Some(s) => format!("volume {}%", s.volume),
        None => "no sound output".into(),
    };
    let network = match status.network {
        Network::Offline => "offline",
        Network::Limited => "network without Internet",
        Network::Internet => "Internet",
    };
    let battery = match status.battery {
        Some(b) => {
            let state = match b.left {
                _ if b.charging => ", charging".into(),
                _ if b.plugged => ", plugged in".into(),
                Some(left) => format!(", {} min left", left.as_secs() / 60),
                None => String::new(),
            };
            format!("battery {}%{state}", b.level)
        }
        None => "no battery".into(),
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
        (None, None) => format!("process {}", window.process),
    }
}

#[cfg(windows)]
fn run(command: Command) -> Result<(), String> {
    match command {
        Command::System => {
            let version = azos_windows::system::version().map_err(|e| e.message())?;
            println!("{version}");
            if !version.is_supported() {
                println!("AzOS needs Windows 11.");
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
        Command::Buttons => {
            use azos_windows::buttons;
            buttons::use_pixels();
            let windows = azos_windows::windows::snapshot()
                .map_err(|e| e.message())?
                .windows;
            for window in windows.iter().filter(|w| !w.minimized) {
                println!("{}: {}", app_name(window), window.title);
                match buttons::read(window.id) {
                    Some((found, color)) => {
                        println!("    {:?} at {:?} on {color:?}", found.parts, found.area)
                    }
                    None => println!("    not told"),
                }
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
            save(&icon, &file).map_err(|e| format!("{file}: {e}"))?;
            println!("{file}: {} × {}", icon.width, icon.height);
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
        Command::Media => match azos_windows::media::read().map_err(|e| e.message())? {
            Some(media) => println!("{media:?}"),
            None => println!("Nothing plays."),
        },
        Command::Notes => match azos_windows::notifications::read().map_err(|e| e.message())? {
            Some(notes) => notes.iter().for_each(|note| println!("{note:?}")),
            None => println!("Windows does not let AzOS read the notifications."),
        },
        Command::Volume(volume) => azos_windows::status::set_volume(volume).map_err(|e| e.message())?,
        Command::Mute(muted) => azos_windows::status::set_muted(muted).map_err(|e| e.message())?,
        Command::Shortcut(shortcut) => {
            let (send, presses) = std::sync::mpsc::channel();
            let (_held, given) = azos_windows::shortcuts::Shortcuts::new(vec![shortcut], move |_| {
                let _ = send.send(());
            })
            .map_err(|e| e.message())?;
            for result in given {
                result.map_err(|e| format!("Windows refuses {shortcut}: {}", e.message()))?;
            }
            println!("Listening to {shortcut}.");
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
    Err("azos-probe only works on Windows".into())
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
        assert_eq!(parse(&words("system")), Ok(Command::System));
        assert_eq!(
            parse(&words("launch Chrome")),
            Ok(Command::Launch("Chrome".into()))
        );
        assert_eq!(
            parse(&words("icon Chrome c.png")),
            Ok(Command::Icon {
                of: "Chrome".into(),
                file: "c.png".into()
            })
        );
        assert_eq!(parse(&words("volume 30")), Ok(Command::Volume(30)));
        assert!(parse(&words("volume 130")).is_err());
        assert!(parse(&words("shortcut Ctrl+Alt+Space")).is_ok());
        assert!(parse(&words("shortcut A")).is_err());
        assert!(parse(&words("launch")).is_err());
        assert_eq!(parse(&words("")), Ok(Command::Help));
        assert!(parse(&words("system again")).is_err());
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
            ..window(3, r"C:\Windows\notepad.exe", "Groceries")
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
            "notepad.exe\n    Notes\n    Groceries (minimized)\nchrome.exe\n  * Veka\n"
        );
    }

    #[test]
    fn names_a_store_app_by_its_identity() {
        let mut calculator = window(1, r"C:\Windows\System32\ApplicationFrameHost.exe", "Calculator");
        calculator.app_id = Some("Microsoft.WindowsCalculator!App".into());
        assert_eq!(app_name(&calculator), "Microsoft.WindowsCalculator!App");
    }
}
