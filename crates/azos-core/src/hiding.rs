//! When a Dock that hides comes back: the pointer stays at the edge of its screen.

use std::time::Duration;

use crate::edge::Area;

/// How long the pointer stays at the edge before the Dock comes: less, and it comes on the way to somewhere else.
const BEFORE: Duration = Duration::from_millis(100);
/// How long it stays away before the Dock leaves.
const AFTER: Duration = Duration::from_millis(450);

/// The place that a Dock takes when it is there, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Band {
    pub place: Area,
    /// The height, from its foot, that calls it.
    pub calls: i32,
}

/// The Dock that the pointer has called, by the rank of its screen.
#[derive(Debug, Default)]
pub struct Hiding {
    near: Option<usize>,
    /// What the pointer asks for instead, and since when.
    asked: Option<(Option<usize>, Duration)>,
}

impl Hiding {
    /// The pointer is at `at`. Gives the Dock to show, when it is another one. `now` only goes forward.
    pub fn point(
        &mut self,
        at: (i32, i32),
        pressed: bool,
        bands: &[Band],
        now: Duration,
    ) -> Option<Option<usize>> {
        let inside = |b: &Band, top: i32| {
            (b.place.left..b.place.right).contains(&at.0) && (top..b.place.bottom).contains(&at.1)
        };
        let stays = self
            .near
            .filter(|near| bands.get(*near).is_some_and(|b| inside(b, b.place.top)));
        // Not while something is dragged: a window or a file goes down there too.
        let called = || bands.iter().position(|b| inside(b, b.place.bottom - b.calls));
        let wanted = stays.or_else(|| called().filter(|_| !pressed));
        if wanted == self.near {
            self.asked = None;
            return None;
        }
        let since = match self.asked {
            Some((asked, since)) if asked == wanted => since,
            _ => now,
        };
        self.asked = Some((wanted, since));
        if now - since < if wanted.is_some() { BEFORE } else { AFTER } {
            return None;
        }
        (self.near, self.asked) = (wanted, None);
        Some(wanted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = Area {
        left: 0,
        top: 0,
        right: 1000,
        bottom: 800,
    };

    fn bands() -> [Band; 2] {
        let band = |left| Band {
            place: Area {
                left,
                top: 712,
                right: left + 1000,
                ..SCREEN
            },
            calls: 1,
        };
        [band(0), band(1000)]
    }

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn comes_at_the_edge_and_leaves_after_the_pointer() {
        let mut hiding = Hiding::default();
        let mut point = |at, time| hiding.point(at, false, &bands(), ms(time));
        assert_eq!(point((500, 750), 0), None, "over its place, it does not come");
        assert_eq!(point((500, 750), 500), None);
        assert_eq!(point((500, 799), 550), None);
        assert_eq!(point((500, 799), 650), Some(Some(0)));
        assert_eq!(point((300, 720), 2000), None, "it stays under the pointer");
        assert_eq!(point((300, 600), 2050), None);
        assert_eq!(point((300, 720), 2300), None, "the pointer comes back in time");
        assert_eq!(point((300, 600), 2400), None);
        assert_eq!(point((300, 600), 2850), Some(None));
        assert_eq!(point((1500, 799), 3000), None);
        assert_eq!(
            point((1500, 799), 3100),
            Some(Some(1)),
            "the one of the other screen"
        );
    }

    #[test]
    fn does_not_come_on_the_way_or_during_a_drag() {
        let mut hiding = Hiding::default();
        assert_eq!(hiding.point((500, 799), false, &bands(), ms(0)), None);
        assert_eq!(hiding.point((500, 700), false, &bands(), ms(90)), None);
        assert_eq!(hiding.point((500, 799), false, &bands(), ms(180)), None);
        for time in 0..20 {
            assert_eq!(
                hiding.point((500, 799), true, &bands(), ms(200 + 50 * time)),
                None
            );
        }
    }
}
