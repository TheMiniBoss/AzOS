//! Where the open windows go when they are all shown at once.

/// The shape of a window that is not shown, or has none.
const SHAPE: f32 = 1.5;
/// No window is so narrow or so wide that the others become small, nor its title unreadable.
const SHAPES: (f32, f32) = (0.7, 2.4);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// From the top.
    pub row: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Left,
    Right,
    Up,
    Down,
}

/// The places of windows of these sizes, in order, as large as they can be in `room`. All have the same height, which
/// ends with `line` for the title, and `gap` is between them. None is higher than `most`.
pub fn lay(sizes: &[Option<(f32, f32)>], room: (f32, f32), (gap, line, most): (f32, f32, f32)) -> Vec<Place> {
    let shapes: Vec<f32> = sizes
        .iter()
        .map(|size| {
            let shape = size
                .filter(|s| s.0 > 0.0 && s.1 > 0.0)
                .map_or(SHAPE, |s| s.0 / s.1);
            shape.clamp(SHAPES.0, SHAPES.1)
        })
        .collect();
    let best = (1..=shapes.len())
        .map(|count| {
            let rows = split(&shapes, count);
            let down = (room.1 - gap * (count - 1) as f32) / count as f32 - line;
            let height = rows
                .iter()
                .map(|row| (room.0 - gap * (row.len() - 1) as f32) / row.iter().sum::<f32>())
                .fold(down.min(most), f32::min)
                .max(1.0);
            (height, rows)
        })
        // The first of the best ones: fewer rows are easier to read.
        .reduce(|best, next| if next.0 > best.0 + 0.5 { next } else { best });
    let Some((height, rows)) = best else {
        return Vec::new();
    };
    let all = rows.len() as f32 * (height + line + gap) - gap;
    let mut places = Vec::new();
    for (row, shapes) in rows.iter().enumerate() {
        let across = shapes.iter().sum::<f32>() * height + gap * (shapes.len() - 1) as f32;
        let mut x = (room.0 - across) / 2.0;
        for shape in *shapes {
            let width = shape * height;
            places.push(Place {
                x,
                y: (room.1 - all) / 2.0 + row as f32 * (height + line + gap),
                width,
                height: height + line,
                row,
            });
            x += width + gap;
        }
    }
    places
}

/// Cuts a list into `count` rows, not empty, about as wide as each other.
fn split(shapes: &[f32], count: usize) -> Vec<&[f32]> {
    let mut rows = Vec::new();
    let mut rest = shapes;
    for left in (1..=count).rev() {
        let wanted = rest.iter().sum::<f32>() / left as f32;
        let (mut taken, mut width) = (0, 0.0);
        // Each row after this one has a window too.
        while taken < rest.len() + 1 - left
            && (taken == 0 || left == 1 || width + rest[taken] / 2.0 <= wanted)
        {
            width += rest[taken];
            taken += 1;
        }
        let (row, after) = rest.split_at(taken);
        rows.push(row);
        rest = after;
    }
    rows
}

/// The place that an arrow of the keyboard goes to. The first press only shows where it starts.
pub fn step(places: &[Place], from: Option<usize>, step: Step) -> Option<usize> {
    let Some((at, place)) = from.and_then(|at| Some((at, places.get(at)?))) else {
        return (!places.is_empty()).then_some(0);
    };
    let row = match step {
        Step::Left => return Some(at.saturating_sub(1)),
        Step::Right => return Some((at + 1).min(places.len() - 1)),
        Step::Up => place.row.checked_sub(1),
        Step::Down => Some(place.row + 1),
    };
    let middle = |p: &Place| p.x + p.width / 2.0;
    let far = |i: &usize| (middle(&places[*i]) - middle(place)).abs();
    (0..places.len())
        .filter(|i| Some(places[*i].row) == row)
        .min_by(|a, b| far(a).total_cmp(&far(b)))
        .or(Some(at))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: (f32, f32) = (1200.0, 700.0);
    const SPACE: (f32, f32, f32) = (20.0, 30.0, 500.0);

    #[test]
    fn they_stay_in_the_room_and_apart() {
        let sizes = [
            Some((1920.0, 1080.0)),
            Some((700.0, 400.0)),
            None,
            Some((300.0, 900.0)),
            Some((5000.0, 40.0)),
            Some((0.0, 0.0)),
        ];
        for count in 0..40 {
            let sizes: Vec<_> = sizes.into_iter().cycle().take(count).collect();
            let places = lay(&sizes, ROOM, SPACE);
            assert_eq!(places.len(), count);
            for (i, p) in places.iter().enumerate() {
                assert!(p.x >= -0.1 && p.x + p.width <= ROOM.0 + 0.1, "{count}: {p:?}");
                assert!(p.y >= -0.1 && p.y + p.height <= ROOM.1 + 0.1, "{count}: {p:?}");
                if let Some(next) = places.get(i + 1) {
                    let beside = next.row == p.row && next.x >= p.x + p.width + 19.9;
                    let under = next.row == p.row + 1 && next.y >= p.y + p.height + 19.9;
                    assert!(beside || under, "{count}: {p:?} {next:?}");
                }
            }
        }
    }

    #[test]
    fn they_are_as_large_as_they_can_be() {
        let wide = Some((1600.0, 1000.0));
        let one = lay(&[wide], ROOM, SPACE);
        assert_eq!((one[0].height, one[0].x), (530.0, 200.0));
        // Two beside each other are larger than two rows.
        let two = lay(&[wide; 2], ROOM, SPACE);
        assert_eq!((two[0].row, two[1].row), (0, 0));
        let four = lay(&[wide; 4], ROOM, SPACE);
        assert_eq!(four.iter().map(|p| p.row).collect::<Vec<_>>(), [0, 0, 1, 1]);
    }

    #[test]
    fn arrows_go_to_the_nearest() {
        let places = lay(&[Some((1600.0, 1000.0)); 5], ROOM, SPACE);
        assert_eq!(
            places.iter().map(|p| p.row).collect::<Vec<_>>(),
            [0, 0, 0, 1, 1],
            "{places:?}"
        );
        assert_eq!(step(&places, None, Step::Down), Some(0));
        assert_eq!(step(&places, Some(0), Step::Left), Some(0));
        assert_eq!(step(&places, Some(1), Step::Right), Some(2));
        assert_eq!(step(&places, Some(4), Step::Right), Some(4));
        assert_eq!(step(&places, Some(0), Step::Down), Some(3));
        assert_eq!(step(&places, Some(2), Step::Down), Some(4));
        assert_eq!(step(&places, Some(0), Step::Up), Some(0));
        assert_eq!(step(&[], None, Step::Up), None);
        // The window that was there has closed.
        assert_eq!(step(&places, Some(9), Step::Up), Some(0));
    }
}
