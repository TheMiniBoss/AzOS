//! The buttons of the windows of the other apps: where they are, and what AzOS draws in their place.

use crate::edge::Area;
use crate::windows::WindowId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Minimize,
    /// Maximize, or restore.
    Zoom,
    Close,
}

/// The buttons of a window, in pixels from its top right corner: `left` and `right` go below zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub area: Area,
    /// Each button, from the left, with its width.
    pub parts: Vec<(Kind, i32)>,
    /// How high the title bar is, when Windows draws it: nothing of the app is there.
    pub bar: Option<i32>,
}

/// What a window of AzOS draws over the buttons of another one.
#[derive(Debug, Clone, PartialEq)]
pub struct Buttons {
    pub window: WindowId,
    /// From the left, with their widths in points.
    pub parts: Vec<(Kind, f32)>,
    /// Of what is drawn.
    pub width: f32,
    pub height: f32,
    /// What is above them in their window, in points.
    pub above: f32,
    pub maximized: bool,
    pub active: bool,
    /// The name in the middle, when AzOS draws the whole title bar: its buttons are then on the left.
    pub title: Option<String>,
    /// What they lie on.
    pub color: [u8; 3],
}

impl Buttons {
    /// Whether what is drawn on it is white.
    pub fn is_dark(&self) -> bool {
        let [r, g, b] = self.color.map(u32::from);
        299 * r + 587 * g + 114 * b < 128_000
    }
}

/// How low the line is where the buttons are looked for, in points: under the edge that resizes, and in the shortest
/// title bars.
const LINE: f32 = 14.0;
/// As far as buttons go, in points.
const ACROSS: f32 = 260.0;
const DOWN: f32 = 72.0;
/// Narrower than any button.
const STEP: f32 = 8.0;

/// Looks for the buttons at the right of the top of a window. `hit` says which one is at a place of the screen.
pub fn find(window: Area, scale: f32, mut hit: impl FnMut(i32, i32) -> Option<Kind>) -> Option<Found> {
    let pixels = |points: f32| (points * scale).round() as i32;
    let (line, step) = (window.top + pixels(LINE), pixels(STEP).max(1));
    let end = (window.right - pixels(ACROSS)).max(window.left);

    // From the right, where each button starts and ends.
    let mut edges: Vec<(Kind, i32, i32)> = Vec::new();
    let (mut x, mut at) = (window.right - 1, hit(window.right - 1, line));
    let mut start = x + 1;
    while x > end {
        let next = (x - step).max(end);
        let kind = hit(next, line);
        if kind != at {
            let edge = boundary(next, x, |x| hit(x, line) == at);
            edges.extend(at.map(|kind| (kind, edge, start)));
            (at, start) = (kind, edge);
        }
        // Nothing for a while after the buttons: no need to go on.
        if at.is_none() && !edges.is_empty() && start - next > 3 * step {
            break;
        }
        x = next;
    }
    edges.reverse();

    let side_by_side = edges.windows(2).all(|two| two[1].1 - two[0].2 <= step);
    let twice = |kind| edges.iter().filter(|e| e.0 == kind).count() > 1;
    let wide = edges.iter().all(|(_, left, right)| right - left >= 2 * step);
    let (_, left, right) = *edges.iter().find(|e| e.0 == Kind::Close)?;
    if !side_by_side || !wide || [Kind::Minimize, Kind::Zoom, Kind::Close].into_iter().any(twice) {
        return None;
    }

    let middle = (left + right) / 2;
    let mut close = |y: i32| hit(middle, y) == Some(Kind::Close);
    let top = match close(window.top) {
        true => window.top,
        false => boundary(window.top, line, &mut close),
    };
    let lowest = window.top + pixels(DOWN);
    let mut y = line;
    while close(y) {
        y += step;
        // No title bar is that high: the app does not tell its buttons.
        if y > lowest {
            return None;
        }
    }
    let bottom = boundary(y - step, y, |y| !close(y));

    // A gap goes to the button before it.
    let (first, last) = (edges.first()?.1, edges.last()?.2);
    let ends = edges.iter().skip(1).map(|e| e.1).chain([last]);
    let mut from = first;
    let parts = edges
        .iter()
        .zip(ends)
        .map(|(e, to)| (e.0, to - std::mem::replace(&mut from, to)))
        .collect();
    Some(Found {
        area: Area {
            left: first - window.right,
            top: top - window.top,
            right: last - window.right,
            bottom: bottom - window.top,
        },
        parts,
        bar: None,
    })
}

/// What the buttons take on the left of a title bar, in points.
pub const SIDE: f32 = 34.0;

impl Found {
    /// The same ones for the left, the cross first.
    pub fn on_left(&self) -> Vec<(Kind, f32)> {
        let has = |kind: &Kind| self.parts.iter().any(|p| p.0 == *kind);
        let kinds = [Kind::Close, Kind::Minimize, Kind::Zoom];
        kinds.into_iter().filter(has).map(|kind| (kind, SIDE)).collect()
    }

    /// The same buttons where Windows draws them, in pixels from the same corner. In its own title bars, it answers
    /// with the sizes of older versions. `None` when it does not draw as many.
    pub fn drawn_at(mut self, area: Area) -> Option<Found> {
        let count = self.parts.len() as i32;
        if count == 2 {
            return None;
        }
        let side = |i: i32| area.left + (area.right - area.left) * i / count;
        for (i, part) in (0..).zip(&mut self.parts) {
            part.1 = side(i + 1) - side(i);
        }
        let bar = Some(area.bottom);
        Some(Found { area, bar, ..self })
    }

    /// Up to the corner of the screen, for a maximized window: a pointer thrown there closes it.
    pub fn to_corner(mut self) -> Found {
        if let Some(close) = self.parts.last_mut() {
            close.1 -= self.area.right;
        }
        (self.area.top, self.area.right) = (0, 0);
        self
    }
}

/// The first place from which `inside` holds: it does at `to`, not at `from`.
fn boundary(mut from: i32, mut to: i32, mut inside: impl FnMut(i32) -> bool) -> i32 {
    while to - from > 1 {
        let middle = from + (to - from) / 2;
        if inside(middle) {
            to = middle;
        } else {
            from = middle;
        }
    }
    to
}

/// The color that comes most often: what is drawn on a title bar takes less place than the bar.
pub fn common_color(rgba: &[u8]) -> Option<[u8; 3]> {
    let mut counts = std::collections::HashMap::new();
    for pixel in rgba.as_chunks::<4>().0 {
        *counts.entry([pixel[0], pixel[1], pixel[2]]).or_insert(0u32) += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(color, count)| (*count, *color))
        .map(|(color, _)| color)
}

/// Gives each window a place among `slots`, and leaves those that have one where they are.
pub fn share(slots: &mut [Option<WindowId>], windows: &[WindowId]) {
    for slot in slots.iter_mut() {
        *slot = slot.filter(|w| windows.contains(w));
    }
    for window in windows {
        if !slots.contains(&Some(*window))
            && let Some(free) = slots.iter_mut().find(|s| s.is_none())
        {
            *free = Some(*window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Area = Area {
        left: 100,
        top: 50,
        right: 900,
        bottom: 650,
    };

    /// Three buttons of 46 by 30, under an edge of 4, with a pixel on their right.
    fn usual(x: i32, y: i32) -> Option<Kind> {
        let (x, y) = (899 - x, y - 50);
        (x > 0 && (4..34).contains(&y)).then_some(())?;
        [Kind::Close, Kind::Zoom, Kind::Minimize]
            .get((x - 1) as usize / 46)
            .copied()
    }

    #[test]
    fn finds_the_buttons() {
        for scale in [1.0, 1.25] {
            let found = find(WINDOW, scale, usual).expect("buttons");
            assert_eq!(
                found.parts,
                [(Kind::Minimize, 46), (Kind::Zoom, 46), (Kind::Close, 46)]
            );
            let area = (
                found.area.left,
                found.area.top,
                found.area.right,
                found.area.bottom,
            );
            assert_eq!(area, (-139, 4, -1, 34));
        }
    }

    #[test]
    fn covers_what_is_drawn() {
        let found = find(WINDOW, 1.0, usual).expect("buttons");
        let corner = found.clone().to_corner();
        assert_eq!(
            (corner.area.top, corner.area.right, corner.area.left),
            (0, 0, -139)
        );
        assert_eq!(corner.parts[2], (Kind::Close, 47));
        let drawn = Area {
            left: -147,
            top: 1,
            right: -1,
            bottom: 31,
        };
        let found = found.drawn_at(drawn).expect("three buttons");
        assert_eq!(found.parts.iter().map(|p| p.1).sum::<i32>(), 146);
        assert_eq!((found.area, found.bar), (drawn, Some(31)));
        let left = found.on_left();
        assert_eq!(
            left.iter().map(|p| p.0).collect::<Vec<_>>(),
            [Kind::Close, Kind::Minimize, Kind::Zoom]
        );
    }

    #[test]
    fn a_dialog_may_only_close() {
        let found = find(WINDOW, 1.0, |x, y| usual(x, y).filter(|k| *k == Kind::Close));
        assert_eq!(found.expect("a button").parts, [(Kind::Close, 46)]);
    }

    #[test]
    fn leaves_what_it_does_not_understand() {
        assert_eq!(find(WINDOW, 1.0, |_, _| None), None);
        assert_eq!(find(WINDOW, 1.0, |_, _| Some(Kind::Close)), None);
        assert_eq!(
            find(WINDOW, 1.0, |x, y| usual(x, y).filter(|k| *k != Kind::Close)),
            None
        );
        // Twice the same.
        let twice = |x, y| usual(x, y).map(|k| if k == Kind::Minimize { Kind::Close } else { k });
        assert_eq!(find(WINDOW, 1.0, twice), None);
    }

    #[test]
    fn reads_the_color_of_the_bar() {
        let (bar, text) = ([30, 30, 30, 255], [200, 0, 0, 255]);
        assert_eq!(common_color(&[bar, text, bar].concat()), Some([30, 30, 30]));
        assert_eq!(common_color(&[]), None);
    }

    #[test]
    fn a_window_keeps_its_place() {
        let id = |n| WindowId(n);
        let mut slots = [None; 2];
        share(&mut slots, &[id(1), id(2), id(3)]);
        assert_eq!(slots, [Some(id(1)), Some(id(2))]);
        share(&mut slots, &[id(3), id(2)]);
        assert_eq!(slots, [Some(id(3)), Some(id(2))]);
    }
}
