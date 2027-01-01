//! When the Windows key was pressed alone, and not with another key as in Win+E.

/// The left and the right one.
pub const WIN: [u16; 2] = [0x5B, 0x5C];

/// A key that is held repeats its press within this time, in milliseconds. Windows waits one second at most.
const REPEAT: u32 = 1500;

#[derive(Debug, Default)]
pub struct WinKey {
    /// The time of its last press, while it is held.
    held: Option<u32>,
    alone: bool,
}

impl WinKey {
    /// Takes each key of the keyboard as it goes down or up, with the time in milliseconds. True when the Windows key
    /// goes up without any other key since it went down.
    pub fn key(&mut self, key: u16, down: bool, time: u32) -> bool {
        match (WIN.contains(&key), down) {
            (true, true) => {
                // After Win+L, nobody sees it go up: a press long after the last one is a new one.
                let repeats = self.held.is_some_and(|last| time.wrapping_sub(last) < REPEAT);
                self.alone |= !repeats;
                self.held = Some(time);
                false
            }
            (true, false) => self.held.take().is_some() && std::mem::take(&mut self.alone),
            (false, true) => {
                self.alone = false;
                false
            }
            (false, false) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const E: u16 = 0x45;

    /// How many times it was pressed alone.
    fn alone(keys: &[(u16, bool, u32)]) -> usize {
        let mut win = WinKey::default();
        keys.iter().filter(|k| win.key(k.0, k.1, k.2)).count()
    }

    #[test]
    fn only_alone() {
        assert_eq!(alone(&[(WIN[0], true, 0), (WIN[0], false, 90)]), 1);
        assert_eq!(alone(&[(WIN[1], true, 0), (WIN[1], false, 90)]), 1);
        let with_e = [
            (WIN[0], true, 0),
            (E, true, 50),
            (E, false, 90),
            (WIN[0], false, 120),
        ];
        assert_eq!(alone(&with_e), 0);
        // Held, it repeats; the other key still counts.
        let held = [
            (WIN[0], true, 0),
            (E, true, 400),
            (WIN[0], true, 500),
            (WIN[0], false, 900),
        ];
        assert_eq!(alone(&held), 0);
        // Another key that only goes up was pressed before.
        assert_eq!(alone(&[(WIN[0], true, 0), (E, false, 9), (WIN[0], false, 90)]), 1);
    }

    #[test]
    fn works_again_after_the_lock_screen() {
        let keys = [
            (WIN[0], true, 0),
            (0x4C, true, 50),
            (WIN[0], true, 60_000),
            (WIN[0], false, 60_090),
        ];
        assert_eq!(alone(&keys), 1);
    }
}
