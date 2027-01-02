//! The Paint app: what its tools do to the pixels, and what can be undone.

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use crate::apps::Icon;

pub type Color = [u8; 3];
pub type Point = (f32, f32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Brush,
    Eraser,
    Line,
    Rectangle,
    Ellipse,
    Fill,
    /// Takes the color under the pointer.
    Pick,
}

impl Tool {
    /// The line it draws, in pixels, from where the pointer went.
    pub fn line(self, went: &[Point]) -> Vec<Point> {
        let (Some(&(x0, y0)), Some(&(x1, y1))) = (went.first(), went.last()) else {
            return Vec::new();
        };
        match self {
            Tool::Brush | Tool::Eraser => went.to_vec(),
            Tool::Line => vec![(x0, y0), (x1, y1)],
            Tool::Rectangle => vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)],
            Tool::Ellipse => {
                const SIDES: u16 = 96;
                let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                let (rx, ry) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
                (0..=SIDES)
                    .map(|i| {
                        let turn = f32::from(i) / f32::from(SIDES) * std::f32::consts::TAU;
                        (cx + rx * turn.cos(), cy + ry * turn.sin())
                    })
                    .collect()
            }
            Tool::Fill | Tool::Pick => Vec::new(),
        }
    }
}

pub fn blank(width: u32, height: u32) -> Icon {
    Icon {
        width,
        height,
        rgba: vec![255; width as usize * height as usize * 4],
    }
}

/// A picture with holes, on white.
pub fn on_white(mut picture: Icon) -> Icon {
    for pixel in picture.rgba.as_chunks_mut::<4>().0 {
        let [r, g, b, a] = *pixel;
        *pixel = mixed([255; 3], [r, g, b], f32::from(a) / 255.0);
    }
    picture
}

fn mixed(under: Color, over: Color, part: f32) -> [u8; 4] {
    let mix = |i: usize| {
        let (u, o) = (f32::from(under[i]), f32::from(over[i]));
        (u + (o - u) * part).round() as u8
    };
    [mix(0), mix(1), mix(2), 255]
}

/// Draws a line of this width through the points, with round ends.
pub fn draw(picture: &mut Icon, line: &[Point], width: f32, color: Color) {
    let radius = width.max(1.0) / 2.0;
    let (w, h) = (picture.width as usize, picture.height as usize);
    // Only the part around the line: a photo has many more pixels.
    let bounds = |side: fn(&Point) -> f32, most: usize| {
        let least = line.iter().map(side).fold(f32::INFINITY, f32::min);
        let last = line.iter().map(side).fold(f32::NEG_INFINITY, f32::max);
        let from = ((least - radius - 1.0).floor().max(0.0) as usize).min(most);
        from..((last + radius + 1.0).ceil().max(0.0) as usize).clamp(from, most)
    };
    let (across, down) = (bounds(|p| p.0, w), bounds(|p| p.1, h));
    // How much of each pixel the line covers, over its whole length: where it crosses itself, it is not darker.
    let mut covered = vec![0u8; across.len() * down.len()];
    let mut segments: Vec<(Point, Point)> = line.windows(2).map(|p| (p[0], p[1])).collect();
    if let [dot] = line {
        segments.push((*dot, *dot));
    }
    for ((x0, y0), (x1, y1)) in segments {
        let reach = radius + 1.0;
        let range = |a: f32, b: f32, whole: &Range<usize>| {
            let from = ((a.min(b) - reach).floor().max(0.0) as usize).clamp(whole.start, whole.end);
            from..((a.max(b) + reach).ceil().max(0.0) as usize).clamp(from, whole.end)
        };
        let (dx, dy) = (x1 - x0, y1 - y0);
        let long = dx * dx + dy * dy;
        for y in range(y0, y1, &down) {
            for x in range(x0, x1, &across) {
                let (px, py) = (x as f32 + 0.5 - x0, y as f32 + 0.5 - y0);
                let along = if long > 0.0 {
                    ((px * dx + py * dy) / long).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let far = (px - dx * along).hypot(py - dy * along);
                let part = ((radius + 0.5 - far).clamp(0.0, 1.0) * 255.0) as u8;
                let kept = &mut covered[(y - down.start) * across.len() + x - across.start];
                *kept = part.max(*kept);
            }
        }
    }
    if across.is_empty() {
        return;
    }
    let pixels = picture.rgba.as_chunks_mut::<4>().0;
    for (y, covered) in down.zip(covered.chunks_exact(across.len())) {
        for (pixel, &part) in pixels[y * w..][across.clone()].iter_mut().zip(covered) {
            if part > 0 {
                let [r, g, b, _] = *pixel;
                *pixel = mixed([r, g, b], color, f32::from(part) / 255.0);
            }
        }
    }
}

fn index(picture: &Icon, at: Point) -> Option<usize> {
    let inside = at.0 >= 0.0 && at.1 >= 0.0 && at.0 < picture.width as f32 && at.1 < picture.height as f32;
    inside.then(|| at.1 as usize * picture.width as usize + at.0 as usize)
}

pub fn color_at(picture: &Icon, at: Point) -> Option<Color> {
    let i = index(picture, at)? * 4;
    Some([picture.rgba[i], picture.rgba[i + 1], picture.rgba[i + 2]])
}

/// Fills what has about the same color, from this place. False when nothing changes.
pub fn fill(picture: &mut Icon, at: Point, color: Color) -> bool {
    /// The soft edge of a line counts as its inside, otherwise a pale ring stays around it.
    const NEAR: u8 = 60;
    let (Some(start), Some(from)) = (index(picture, at), color_at(picture, at)) else {
        return false;
    };
    if from == color {
        return false;
    }
    let width = picture.width as usize;
    let pixels = picture.rgba.as_chunks_mut::<4>().0;
    let near = |p: &[u8; 4]| (0..3).all(|i| p[i].abs_diff(from[i]) <= NEAR);
    let mut done = vec![false; pixels.len()];
    let mut waiting = vec![start];
    while let Some(i) = waiting.pop() {
        if done[i] || !near(&pixels[i]) {
            continue;
        }
        // The whole row at once.
        let row = i / width * width;
        let mut left = i;
        while left > row && !done[left - 1] && near(&pixels[left - 1]) {
            left -= 1;
        }
        let mut right = i;
        while right + 1 < row + width && !done[right + 1] && near(&pixels[right + 1]) {
            right += 1;
        }
        for i in left..=right {
            done[i] = true;
            pixels[i] = [color[0], color[1], color[2], 255];
            waiting.extend(i.checked_sub(width));
            waiting.extend(Some(i + width).filter(|i| *i < done.len()));
        }
    }
    true
}

/// A picture, and the file that "Save" writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub picture: Arc<Icon>,
    pub file: Option<PathBuf>,
}

/// The pictures before and after. A new one and an opened one are steps too: nothing is ever lost by mistake.
#[derive(Debug, Clone)]
pub struct History {
    past: Vec<Step>,
    now: Step,
    next: Vec<Step>,
}

impl History {
    /// What the steps may take, in bytes.
    const MOST: usize = 400 << 20;

    pub fn new(now: Step) -> History {
        History {
            past: Vec::new(),
            now,
            next: Vec::new(),
        }
    }

    pub fn now(&self) -> &Step {
        &self.now
    }

    pub fn push(&mut self, step: Step) {
        self.next.clear();
        self.past.push(std::mem::replace(&mut self.now, step));
        let size = |s: &Step| s.picture.rgba.len();
        let mut all: usize = self.past.iter().map(size).sum();
        while all > History::MOST && self.past.len() > 1 {
            all -= size(&self.past.remove(0));
        }
    }

    /// The same picture, in another file.
    pub fn saved_in(&mut self, file: PathBuf) {
        self.now.file = Some(file);
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.next.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(before) = self.past.pop() {
            self.next.push(std::mem::replace(&mut self.now, before));
        }
    }

    pub fn redo(&mut self) {
        if let Some(after) = self.next.pop() {
            self.past.push(std::mem::replace(&mut self.now, after));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = [255, 0, 0];
    const WHITE: Color = [255; 3];

    fn at(picture: &Icon, x: f32, y: f32) -> Color {
        color_at(picture, (x, y)).unwrap()
    }

    #[test]
    fn a_line_is_as_wide_as_asked_with_round_ends() {
        let mut picture = blank(40, 20);
        draw(&mut picture, &[(10.0, 10.0), (30.0, 10.0)], 6.0, RED);
        let wide = (0..20).filter(|y| at(&picture, 20.0, *y as f32) == RED).count();
        assert_eq!(wide, 6);
        assert_eq!(at(&picture, 8.0, 10.0), RED);
        assert_eq!(at(&picture, 5.0, 10.0), WHITE);
        // The corner of the end is round.
        assert_eq!(at(&picture, 7.0, 7.0), WHITE);
    }

    #[test]
    fn a_click_draws_a_dot_and_the_outside_is_left() {
        let mut picture = blank(10, 10);
        draw(&mut picture, &[(5.0, 5.0)], 4.0, RED);
        assert_eq!(at(&picture, 5.0, 5.0), RED);
        draw(&mut picture, &[(-50.0, -50.0), (500.0, 900.0)], 3.0, RED);
        draw(&mut picture, &[(-50.0, -50.0)], 3.0, RED);
        draw(&mut picture, &[], 3.0, RED);
        assert!(color_at(&picture, (10.0, 0.0)).is_none() && color_at(&picture, (-0.5, 0.0)).is_none());
    }

    #[test]
    fn a_fill_stops_at_a_line_and_takes_its_soft_edge() {
        let mut picture = blank(60, 60);
        let circle = Tool::Ellipse.line(&[(10.0, 10.0), (50.0, 50.0)]);
        draw(&mut picture, &circle, 3.0, [0; 3]);
        assert!(fill(&mut picture, (30.0, 30.0), RED));
        assert_eq!(at(&picture, 30.0, 30.0), RED);
        assert_eq!(at(&picture, 2.0, 2.0), WHITE);
        assert!(!fill(&mut picture, (30.0, 30.0), RED) && !fill(&mut picture, (99.0, 1.0), RED));
    }

    #[test]
    fn shapes_go_from_a_corner_to_the_other() {
        let corners = Tool::Rectangle.line(&[(1.0, 2.0), (9.0, 9.0), (5.0, 6.0)]);
        assert_eq!(
            corners,
            [(1.0, 2.0), (5.0, 2.0), (5.0, 6.0), (1.0, 6.0), (1.0, 2.0)]
        );
        let round = Tool::Ellipse.line(&[(0.0, 0.0), (10.0, 4.0)]);
        assert!(
            round
                .iter()
                .all(|p| (-0.01..=10.01).contains(&p.0) && (-0.01..=4.01).contains(&p.1))
        );
        assert!(Tool::Line.line(&[]).is_empty());
    }

    #[test]
    fn holes_become_white() {
        let holes = Icon {
            width: 2,
            height: 1,
            rgba: vec![0, 0, 0, 0, 10, 20, 30, 255],
        };
        assert_eq!(on_white(holes).rgba, [255, 255, 255, 255, 10, 20, 30, 255]);
    }

    #[test]
    fn undo_also_comes_back_from_a_new_picture_and_to_its_file() {
        let step = |w, file: Option<&str>| Step {
            picture: Arc::new(blank(w, 1)),
            file: file.map(PathBuf::from),
        };
        let mut history = History::new(step(1, Some("a.png")));
        history.push(step(2, None));
        assert_eq!(history.now().file, None);
        history.undo();
        assert_eq!(history.now().file, Some("a.png".into()));
        assert!(!history.can_undo() && history.can_redo());
        history.redo();
        history.undo();
        history.push(step(3, None));
        assert!(!history.can_redo());
        history.undo();
        history.undo();
        assert_eq!(history.now().picture.width, 1);
    }
}
