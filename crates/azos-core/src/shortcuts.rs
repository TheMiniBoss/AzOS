//! Keyboard shortcuts, as text: `Ctrl+Alt+Space`.

use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// The virtual key code of Windows.
    pub key: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BadShortcut {
    UnknownKey(String),
    /// Not exactly one key besides Ctrl, Alt, Shift and Win.
    NotOneKey,
    /// It would take a key away from typing in every app.
    NeedsModifier,
}

const NAMES: [(&str, u16); 14] = [
    ("Space", 0x20),
    ("Tab", 0x09),
    ("Enter", 0x0D),
    ("Esc", 0x1B),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("End", 0x23),
    ("Home", 0x24),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("Delete", 0x2E),
    ("PrintScreen", PRINT),
];
const PRINT: u16 = 0x2C;
const F1: u16 = 0x70;
const F24: u16 = 0x87;

fn key(name: &str) -> Option<u16> {
    let upper = name.to_uppercase();
    if let [c @ (b'A'..=b'Z' | b'0'..=b'9')] = upper.as_bytes() {
        return Some(u16::from(*c));
    }
    if let Some(n) = upper.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
        return (1..=24).contains(&n).then(|| F1 + n - 1);
    }
    NAMES
        .iter()
        .find(|(known, _)| known.to_uppercase() == upper)
        .map(|&(_, code)| code)
}

impl FromStr for Shortcut {
    type Err = BadShortcut;

    fn from_str(text: &str) -> Result<Self, BadShortcut> {
        let mut shortcut = Shortcut {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            key: 0,
        };
        for part in text.split('+').map(str::trim) {
            match part.to_lowercase().as_str() {
                "ctrl" => shortcut.ctrl = true,
                "alt" => shortcut.alt = true,
                "shift" => shortcut.shift = true,
                "win" => shortcut.win = true,
                _ if shortcut.key != 0 => return Err(BadShortcut::NotOneKey),
                _ => shortcut.key = key(part).ok_or_else(|| BadShortcut::UnknownKey(part.into()))?,
            }
        }
        if shortcut.key == 0 {
            return Err(BadShortcut::NotOneKey);
        }
        let types_nothing = (F1..=F24).contains(&shortcut.key) || shortcut.key == PRINT;
        if !(shortcut.ctrl || shortcut.alt || shortcut.win || types_nothing) {
            return Err(BadShortcut::NeedsModifier);
        }
        Ok(shortcut)
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name) in [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.win, "Win"),
        ] {
            if held {
                write!(f, "{name}+")?;
            }
        }
        if let Some((name, _)) = NAMES.iter().find(|(_, code)| *code == self.key) {
            f.write_str(name)
        } else if (F1..=F24).contains(&self.key) {
            write!(f, "F{}", self.key - F1 + 1)
        } else {
            write!(f, "{}", char::from(self.key as u8))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<String, BadShortcut> {
        text.parse::<Shortcut>().map(|s| s.to_string())
    }

    #[test]
    fn reads_and_writes_shortcuts() {
        assert_eq!(read("ctrl + alt + space").unwrap(), "Ctrl+Alt+Space");
        assert_eq!(read("Shift+Win+s").unwrap(), "Shift+Win+S");
        assert_eq!(read("Alt+esc").unwrap(), "Alt+Esc");
        assert_eq!(read("F12").unwrap(), "F12");
        assert_eq!(read("Ctrl+F").unwrap(), "Ctrl+F");
        assert_eq!(read("printscreen").unwrap(), "PrintScreen");
    }

    #[test]
    fn refuses_what_cannot_be_a_shortcut() {
        assert_eq!(read("Ctrl+Thing"), Err(BadShortcut::UnknownKey("Thing".into())));
        assert_eq!(read("Ctrl+F25"), Err(BadShortcut::UnknownKey("F25".into())));
        assert_eq!(read("Ctrl+Alt"), Err(BadShortcut::NotOneKey));
        assert_eq!(read("Ctrl+A+B"), Err(BadShortcut::NotOneKey));
        assert_eq!(read("A"), Err(BadShortcut::NeedsModifier));
        assert_eq!(read("Shift+A"), Err(BadShortcut::NeedsModifier));
    }
}
