//! What the Settings app shows of Windows, and the changes it can ask for.

/// The settings as Windows has them now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub dark: bool,
    pub transparency: bool,
    /// The path of the picture.
    pub wallpaper: Option<String>,
    pub speakers: Devices,
    pub microphones: Devices,
    pub displays: Vec<Display>,
    pub pointer: Pointer,
    pub keys: Keys,
    /// `None` when the plan cannot be read.
    pub power: Option<Power>,
    pub drives: Vec<Drive>,
    pub startup: Vec<Startup>,
    pub programs: Vec<Program>,
    pub computer: Computer,
}

/// The outputs or the inputs of the sound.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Devices {
    /// The identity and the name of each.
    pub all: Vec<(String, String)>,
    pub used: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Display {
    /// What Windows calls it: `\\.\DISPLAY1`.
    pub id: String,
    pub name: String,
    pub mode: Mode,
    /// Every mode it has, the largest first.
    pub modes: Vec<Mode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    /// Pictures a second.
    pub rate: u32,
}

impl Mode {
    pub fn size(self) -> (u32, u32) {
        (self.width, self.height)
    }
}

impl Display {
    /// Without double, the largest first.
    pub fn sizes(&self) -> Vec<(u32, u32)> {
        let mut sizes: Vec<_> = self.modes.iter().map(|m| m.size()).collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        sizes.dedup();
        sizes
    }

    /// The rates at the size in use, the fastest first.
    pub fn rates(&self) -> Vec<u32> {
        let same = self.modes.iter().filter(|m| m.size() == self.mode.size());
        let mut rates: Vec<_> = same.map(|m| m.rate).collect();
        rates.sort_unstable_by(|a, b| b.cmp(a));
        rates.dedup();
        rates
    }

    /// The mode of this size with the rate in use, or else the fastest one.
    pub fn at(&self, size: (u32, u32)) -> Option<Mode> {
        let same = self.modes.iter().filter(|m| m.size() == size);
        same.max_by_key(|m| (m.rate == self.mode.rate, m.rate)).copied()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pointer {
    /// From 1 to 20.
    pub speed: u32,
    /// Faster when the mouse moves fast.
    pub precise: bool,
    pub left_handed: bool,
    /// What a notch of the wheel scrolls.
    pub lines: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Keys {
    /// Before a held key repeats: from 0, the shortest, to 3.
    pub delay: u32,
    /// From 0, the slowest, to 31.
    pub speed: u32,
}

/// In minutes, 0 for never.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Power {
    pub plugged: Idle,
    pub battery: Idle,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Idle {
    pub screen: u32,
    pub sleep: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    /// `C:`
    pub letter: String,
    pub name: String,
    pub size: u64,
    pub free: u64,
}

/// An app that opens with the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Startup {
    pub name: String,
    pub on: bool,
    pub from: From,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    /// The registry of the user.
    Registry,
    /// The Startup folder of the user.
    Folder,
    /// Every user has it: only an administrator changes it.
    Everyone,
}

/// A program with its own way to leave.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub size: Option<u64>,
    /// The command that removes it.
    pub uninstall: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Computer {
    pub name: String,
    pub processor: String,
    pub memory: u64,
    pub windows: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Dark(bool),
    Transparency(bool),
    Wallpaper(String),
    Speaker(String),
    Microphone(String),
    /// Until the session ends, or [`Change::KeepDisplay`].
    Display(String, Mode),
    KeepDisplay(String, Mode),
    Pointer(Pointer),
    Keys(Keys),
    Power(Power),
    Startup(Startup),
    Uninstall(Program),
}

impl Settings {
    /// What the change will do, to show it at once. Windows confirms after.
    pub fn expect(&mut self, change: &Change) {
        match change.clone() {
            Change::Dark(on) => self.dark = on,
            Change::Transparency(on) => self.transparency = on,
            Change::Wallpaper(path) => self.wallpaper = Some(path),
            Change::Speaker(id) => self.speakers.used = Some(id),
            Change::Microphone(id) => self.microphones.used = Some(id),
            Change::Display(id, mode) | Change::KeepDisplay(id, mode) => {
                if let Some(display) = self.displays.iter_mut().find(|d| d.id == id) {
                    display.mode = mode;
                }
            }
            Change::Pointer(pointer) => self.pointer = pointer,
            Change::Keys(keys) => self.keys = keys,
            Change::Power(power) => self.power = Some(power),
            Change::Startup(app) => {
                let same = |s: &&mut Startup| s.name == app.name && s.from == app.from;
                if let Some(known) = self.startup.iter_mut().find(same) {
                    known.on = app.on;
                }
            }
            // It may ask, or be given up.
            Change::Uninstall(_) => {}
        }
    }
}

/// What Windows keeps for an app of the startup that the user turned on or off: an even first byte when it is on.
pub fn approval(on: bool) -> [u8; 12] {
    let mut bytes = [0; 12];
    bytes[0] = if on { 2 } else { 3 };
    bytes
}

/// Without a word about it, it is on.
pub fn approved(bytes: Option<&[u8]>) -> bool {
    bytes.and_then(|b| b.first()).is_none_or(|first| first % 2 == 0)
}

/// The program and the arguments of a command, whose path may have spaces without quotes.
pub fn split(command: &str) -> Option<(String, String)> {
    let command = command.trim();
    let (program, arguments) = if let Some(rest) = command.strip_prefix('"') {
        rest.split_once('"')?
    } else {
        // ASCII only: the places stay the same.
        let end = command
            .to_ascii_lowercase()
            .match_indices(".exe")
            .map(|(at, found)| at + found.len())
            .find(|end| command[*end..].is_empty() || command[*end..].starts_with(' '));
        match end {
            Some(end) => command.split_at(end),
            None => command.split_once(' ').unwrap_or((command, "")),
        }
    };
    (!program.is_empty()).then(|| (program.into(), arguments.trim().into()))
}

/// The command that removes a program. Many give `MsiExec.exe /I{…}`, which changes it instead.
pub fn removal(command: &str) -> Option<(String, String)> {
    let (program, arguments) = split(command)?;
    let file = program.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
    if file.trim_end_matches(".exe") == "msiexec"
        && let Some(rest) = arguments.strip_prefix("/I").or(arguments.strip_prefix("/i"))
    {
        return Some((program, format!("/X{rest}")));
    }
    Some((program, arguments))
}

/// "1.4 TB", "512 GB", "80 MB": in units of 1024, as Windows counts.
pub fn bytes(count: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    let mut value = count as f64 / 1024.0;
    let mut unit = 0;
    // What rounds to 1024 goes to the next one.
    while value >= 1023.5 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if value < 9.95 && unit >= 2 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

/// "5 minutes", "1 hour", "Never".
pub fn minutes(count: u32) -> String {
    let plural = |n: u32| if n == 1 { "" } else { "s" };
    match count {
        0 => "Never".into(),
        n if n % 60 == 0 => format!("{} hour{}", n / 60, plural(n / 60)),
        n => format!("{n} minute{}", plural(n)),
    }
}

/// The durations to choose from, with the one in use.
pub fn durations(used: u32) -> Vec<u32> {
    let mut all = vec![1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 120, 180, 240, 300];
    if used != 0 && !all.contains(&used) {
        all.push(used);
        all.sort_unstable();
    }
    all.push(0);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32, rate: u32) -> Mode {
        Mode { width, height, rate }
    }

    #[test]
    fn a_display_keeps_its_rate_when_it_can() {
        let display = Display {
            id: "1".into(),
            name: "Screen".into(),
            mode: mode(1920, 1080, 60),
            modes: vec![
                mode(1280, 720, 75),
                mode(1920, 1080, 60),
                mode(2560, 1440, 144),
                mode(1920, 1080, 144),
                mode(2560, 1440, 60),
            ],
        };
        assert_eq!(display.sizes(), [(2560, 1440), (1920, 1080), (1280, 720)]);
        assert_eq!(display.rates(), [144, 60]);
        assert_eq!(display.at((2560, 1440)), Some(mode(2560, 1440, 60)));
        assert_eq!(display.at((1280, 720)), Some(mode(1280, 720, 75)));
        assert_eq!(display.at((1, 1)), None);
    }

    #[test]
    fn reads_the_startup_as_windows_does() {
        assert!(approved(None) && approved(Some(&[6, 0])));
        assert!(approved(Some(&approval(true))) && !approved(Some(&approval(false))));
    }

    #[test]
    fn splits_a_command() {
        let split = |command| split(command).unwrap();
        let of = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(split(r#""C:\A b\u.exe" /S /q"#), of(r"C:\A b\u.exe", "/S /q"));
        assert_eq!(split(r"C:\A b\Un.EXE /S"), of(r"C:\A b\Un.EXE", "/S"));
        assert_eq!(split(r"C:\é.exe.d\u.exe"), of(r"C:\é.exe.d\u.exe", ""));
        assert_eq!(split("rundll32 a,b"), of("rundll32", "a,b"));
        assert_eq!(super::split("  "), None);
    }

    #[test]
    fn msiexec_removes() {
        let arguments = |command| removal(command).unwrap().1;
        assert_eq!(arguments("MsiExec.exe /I{12-AB}"), "/X{12-AB}");
        assert_eq!(arguments(r"C:\Windows\msiexec /X{12-AB}"), "/X{12-AB}");
        assert_eq!(arguments("setup.exe /I{12-AB}"), "/I{12-AB}");
    }

    #[test]
    fn says_sizes_and_durations() {
        assert_eq!(bytes(80 << 20), "80 MB");
        assert_eq!(bytes((1 << 40) - 1), "1.0 TB");
        assert_eq!(bytes(3 << 29), "1.5 GB");
        assert_eq!(bytes(476 << 30), "476 GB");
        assert_eq!(
            [0, 1, 45, 60, 120].map(minutes),
            ["Never", "1 minute", "45 minutes", "1 hour", "2 hours"]
        );
        assert!(durations(7).contains(&7));
        assert_eq!(durations(0).iter().filter(|m| **m == 0).count(), 1);
    }

    #[test]
    fn shows_a_change_at_once() {
        let app = |from, on| Startup {
            name: "Chat".into(),
            on,
            from,
        };
        let mut settings = Settings {
            startup: vec![app(From::Everyone, true), app(From::Registry, true)],
            ..Settings::default()
        };
        settings.expect(&Change::Startup(app(From::Registry, false)));
        assert!(settings.startup[0].on && !settings.startup[1].on);
    }
}
