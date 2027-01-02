//! How a picture lies in its window.

use crate::files::Entry;

/// No larger than this, whatever the picture: a graphics card takes no wider texture, and no screen shows more.
pub const MOST: u32 = 8192;
/// Up to this many times its own size.
const CLOSEST: f32 = 16.0;

/// What the Photos app opens.
pub fn is_picture(entry: &Entry) -> bool {
    const KINDS: [&str; 13] = [
        "jpg", "jpeg", "jfif", "png", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif", "avif", "ico",
    ];
    !entry.folder && entry.extension().is_some_and(|e| KINDS.contains(&e.as_str()))
}

/// The size to decode: the same shape, and no side over `most`.
pub fn within(size: (u32, u32), most: u32) -> (u32, u32) {
    let longest = size.0.max(size.1);
    if longest <= most {
        return size;
    }
    let small = |side: u32| (u64::from(side) * u64::from(most) / u64::from(longest)).max(1) as u32;
    (small(size.0), small(size.1))
}

/// The turn and the mirror that the camera left in the picture, as its EXIF tag says: quarters of a turn to the
/// right, then whether left and right change places.
pub fn orientation(tag: u16) -> (u8, bool) {
    match tag {
        2 => (0, true),
        3 => (2, false),
        4 => (2, true),
        5 => (1, true),
        6 => (1, false),
        7 => (3, true),
        8 => (3, false),
        _ => (0, false),
    }
}

/// A picture in its window. Lengths are in points, from the middle of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Framing {
    /// Points for a pixel of the picture. `None`: the whole picture is in the window.
    scale: Option<f32>,
    /// Where the middle of the picture is.
    pub middle: (f32, f32),
}

impl Default for Framing {
    fn default() -> Self {
        Framing {
            scale: None,
            middle: (0.0, 0.0),
        }
    }
}

/// The picture as it is turned, in pixels, and the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub picture: (f32, f32),
    pub window: (f32, f32),
    /// Points for a pixel, when a pixel of the picture takes one of the screen.
    pub actual: f32,
}

impl Place {
    /// The whole picture, and never larger than it is.
    fn fit(&self) -> f32 {
        let (w, h) = self.picture;
        (self.window.0 / w.max(1.0))
            .min(self.window.1 / h.max(1.0))
            .min(self.actual)
            .max(0.0001)
    }
}

impl Framing {
    pub fn scale(&self, place: &Place) -> f32 {
        self.scale.unwrap_or_else(|| place.fit())
    }

    pub fn is_whole(&self) -> bool {
        self.scale.is_none()
    }

    /// Of its own size, such as 100.
    pub fn percent(&self, place: &Place) -> u32 {
        (self.scale(place) * 100.0 / place.actual).round() as u32
    }

    /// Nearer or farther, with what is at `point` staying there.
    pub fn zoom(&self, place: &Place, by: f32, point: (f32, f32)) -> Framing {
        let fit = place.fit();
        let before = self.scale(place);
        let after = (before * by).min(place.actual * CLOSEST);
        if after <= fit {
            return Framing::default();
        }
        let by = after / before;
        let keep = |middle: f32, point: f32| point + (middle - point) * by;
        Framing {
            scale: Some(after),
            middle: (keep(self.middle.0, point.0), keep(self.middle.1, point.1)),
        }
        .held(place)
    }

    /// The whole picture, or its own size around `point`.
    pub fn toggle(&self, place: &Place, point: (f32, f32)) -> Framing {
        if self.is_whole() {
            // A small picture is at its own size already: twice, then.
            let to = if place.fit() < place.actual { 1.0 } else { 2.0 };
            self.zoom(place, to * place.actual / place.fit(), point)
        } else {
            Framing::default()
        }
    }

    pub fn moved(&self, place: &Place, by: (f32, f32)) -> Framing {
        Framing {
            middle: (self.middle.0 + by.0, self.middle.1 + by.1),
            ..*self
        }
        .held(place)
    }

    /// Without a gap on one side while the other side is cut.
    pub fn held(&self, place: &Place) -> Framing {
        let scale = self.scale(place);
        let hold = |middle: f32, picture: f32, window: f32| {
            let most = ((picture * scale - window) / 2.0).max(0.0);
            middle.clamp(-most, most)
        };
        Framing {
            scale: self.scale,
            middle: (
                hold(self.middle.0, place.picture.0, place.window.0),
                hold(self.middle.1, place.picture.1, place.window.1),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: Place = Place {
        picture: (4000.0, 2000.0),
        window: (1000.0, 1000.0),
        actual: 0.5,
    };

    #[test]
    fn shows_the_whole_picture_first() {
        let whole = Framing::default();
        assert_eq!((whole.scale(&PLACE), whole.percent(&PLACE)), (0.25, 50));
        let small = Place {
            picture: (100.0, 50.0),
            ..PLACE
        };
        assert_eq!(whole.percent(&small), 100);
    }

    #[test]
    fn what_is_under_the_pointer_stays() {
        let near = Framing::default().zoom(&PLACE, 4.0, (300.0, 0.0));
        assert_eq!((near.scale(&PLACE), near.middle), (1.0, (-900.0, 0.0)));
        // All the way back, the whole picture again.
        assert_eq!(near.zoom(&PLACE, 0.01, (9.0, 9.0)), Framing::default());
        assert_eq!(near.zoom(&PLACE, 1000.0, (0.0, 0.0)).percent(&PLACE), 1600);
    }

    #[test]
    fn holds_the_picture_in_the_window() {
        let near = Framing::default().zoom(&PLACE, 4.0, (0.0, 0.0));
        assert_eq!(near.moved(&PLACE, (9999.0, -9999.0)).middle, (1500.0, -500.0));
        assert_eq!(Framing::default().moved(&PLACE, (50.0, 50.0)).middle, (0.0, 0.0));
    }

    #[test]
    fn goes_from_the_whole_picture_to_its_own_size() {
        let own = Framing::default().toggle(&PLACE, (0.0, 0.0));
        assert_eq!(own.percent(&PLACE), 100);
        assert!(own.toggle(&PLACE, (0.0, 0.0)).is_whole());
    }

    #[test]
    fn keeps_the_shape_of_a_large_picture() {
        assert_eq!(within((16384, 4096), MOST), (8192, 2048));
        assert_eq!(within((300, 200), MOST), (300, 200));
    }
}
