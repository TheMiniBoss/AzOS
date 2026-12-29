//! What the bar shows of the computer: sound, network, battery.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    /// `None`: no speaker nor headphones.
    pub sound: Option<Sound>,
    pub network: Network,
    /// `None`: a computer without a battery.
    pub battery: Option<Battery>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sound {
    /// From 0 to 100, as Windows shows it.
    pub volume: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Network {
    Offline,
    /// Connected, but not to the whole Internet: a local network, or a Wi-Fi that asks to sign in.
    Limited,
    Internet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// From 0 to 100.
    pub level: u8,
    pub plugged: bool,
    /// A full battery is plugged without charging.
    pub charging: bool,
    /// The time left on battery, when Windows knows it.
    pub left: Option<Duration>,
}

impl Battery {
    /// From the fields of `SYSTEM_POWER_STATUS`.
    pub fn from_raw(ac_line: u8, flags: u8, level: u8, seconds: u32) -> Option<Battery> {
        const CHARGING: u8 = 8;
        const NONE: u8 = 128;
        // An unknown state (flags and level at 255) is no battery either.
        if flags & NONE != 0 || level > 100 {
            return None;
        }
        let plugged = ac_line == 1;
        Some(Battery {
            level,
            plugged,
            charging: flags & CHARGING != 0,
            left: (!plugged && seconds != u32::MAX).then(|| Duration::from_secs(seconds.into())),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_battery() {
        assert_eq!(
            Battery::from_raw(0, 0, 63, 5400),
            Some(Battery {
                level: 63,
                plugged: false,
                charging: false,
                left: Some(Duration::from_secs(5400)),
            })
        );
        let charging = Battery::from_raw(1, 8, 40, u32::MAX).unwrap();
        assert!(charging.plugged && charging.charging && charging.left.is_none());
        assert!(!Battery::from_raw(1, 1, 100, u32::MAX).unwrap().charging);
    }

    #[test]
    fn a_desktop_computer_has_none() {
        assert_eq!(Battery::from_raw(1, 128, 255, u32::MAX), None);
        assert_eq!(Battery::from_raw(255, 255, 255, u32::MAX), None);
    }
}
