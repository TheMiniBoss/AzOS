//! A picture of the screen: which part of it, and its name. In pixels, from the corner of the screen.

use crate::apps::Icon;
use crate::clock::Clock;
use crate::edge::Area;

/// Less than this is the hand that moves during a click.
const CLICK: i32 = 4;

/// What is drawn from one point to another, on a screen of this size. `None` for a click.
pub fn between(from: (i32, i32), to: (i32, i32), screen: (i32, i32)) -> Option<Area> {
    let far = (to.0 - from.0).abs().max((to.1 - from.1).abs());
    let area = Area {
        left: from.0.min(to.0),
        top: from.1.min(to.1),
        right: from.0.max(to.0),
        bottom: from.1.max(to.1),
    };
    (far >= CLICK).then_some(area).and_then(|a| visible(a, screen))
}

/// What a screen of this size shows of an area.
pub fn visible(area: Area, screen: (i32, i32)) -> Option<Area> {
    let seen = Area {
        left: area.left.max(0),
        top: area.top.max(0),
        right: area.right.min(screen.0),
        bottom: area.bottom.min(screen.1),
    };
    (seen.left < seen.right && seen.top < seen.bottom).then_some(seen)
}

/// The window at this point, the front one first, or the whole screen.
pub fn under(windows: &[Area], at: (i32, i32), screen: (i32, i32)) -> Area {
    let whole = Area {
        left: 0,
        top: 0,
        right: screen.0,
        bottom: screen.1,
    };
    let holds = |w: &&Area| (w.left..w.right).contains(&at.0) && (w.top..w.bottom).contains(&at.1);
    let found = windows.iter().find(holds);
    found.and_then(|w| visible(*w, screen)).unwrap_or(whole)
}

/// This part of a picture, as far as it goes.
pub fn part(picture: &Icon, area: Area) -> Icon {
    let size = (picture.width as i32, picture.height as i32);
    let Some(area) = visible(area, size) else {
        return Icon {
            width: 0,
            height: 0,
            rgba: Vec::new(),
        };
    };
    let (left, right) = (area.left as usize * 4, area.right as usize * 4);
    let lines = picture.rgba.chunks_exact(picture.width as usize * 4);
    let taken = lines
        .skip(area.top as usize)
        .take((area.bottom - area.top) as usize);
    Icon {
        width: (area.right - area.left) as u32,
        height: (area.bottom - area.top) as u32,
        rgba: taken.flat_map(|line| &line[left..right]).copied().collect(),
    }
}

/// `Screenshot 2027-01-02 09.05`: by name is also by date.
pub fn name(now: &Clock) -> String {
    format!(
        "Screenshot {}-{:02}-{:02} {:02}.{:02}",
        now.year, now.month, now.day, now.hour, now.minute
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (i32, i32) = (100, 50);

    fn area(left: i32, top: i32, right: i32, bottom: i32) -> Area {
        Area {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn draws_an_area_from_any_corner() {
        let drawn = Some(area(10, 20, 40, 30));
        assert_eq!(between((10, 20), (40, 30), SCREEN), drawn);
        assert_eq!(between((40, 20), (10, 30), SCREEN), drawn);
        assert_eq!(between((90, 40), (200, 90), SCREEN), Some(area(90, 40, 100, 50)));
        assert_eq!(between((10, 20), (12, 21), SCREEN), None, "a click");
        assert_eq!(between((10, 20), (40, 20), SCREEN), None, "a line");
    }

    #[test]
    fn finds_the_front_window_as_far_as_it_shows() {
        let windows = [area(-10, 10, 30, 40), area(20, 0, 60, 50)];
        assert_eq!(under(&windows, (25, 20), SCREEN), area(0, 10, 30, 40));
        assert_eq!(under(&windows, (30, 20), SCREEN), windows[1]);
        assert_eq!(under(&windows, (80, 20), SCREEN), area(0, 0, 100, 50));
    }

    #[test]
    fn cuts_a_part() {
        let picture = Icon {
            width: 3,
            height: 2,
            rgba: (0..6).flat_map(|i| [i; 4]).collect(),
        };
        let cut = part(&picture, area(1, 0, 9, 9));
        assert_eq!((cut.width, cut.height), (2, 2));
        let seen: Vec<_> = cut.rgba.chunks_exact(4).map(|p| p[0]).collect();
        assert_eq!(seen, [1, 2, 4, 5]);
        assert!(part(&picture, area(5, 5, 9, 9)).rgba.is_empty());
    }

    #[test]
    fn names_by_date() {
        let now = Clock {
            year: 2027,
            month: 1,
            day: 2,
            hour: 9,
            minute: 5,
            ..Default::default()
        };
        assert_eq!(name(&now), "Screenshot 2027-01-02 09.05");
    }
}
