//! Where Windows lays the wallpaper on a screen.

/// The choice of the user in the settings of Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Fill,
    Whole,
    Stretch,
    Center,
    Tile,
}

/// The left, top, width and height of a picture in a screen, in pixels. A tiled one repeats from there.
pub fn place(fit: Fit, picture: (u32, u32), screen: (u32, u32)) -> (i32, i32, u32, u32) {
    let (w, h) = (f64::from(picture.0.max(1)), f64::from(picture.1.max(1)));
    let (sw, sh) = (f64::from(screen.0), f64::from(screen.1));
    let scale = match fit {
        Fit::Fill => (sw / w).max(sh / h),
        Fit::Whole => (sw / w).min(sh / h),
        Fit::Stretch => return (0, 0, screen.0, screen.1),
        Fit::Center => 1.0,
        Fit::Tile => return (0, 0, picture.0, picture.1),
    };
    let (w, h) = ((w * scale).round(), (h * scale).round());
    let middle = |room: f64, side: f64| ((room - side) / 2.0).round() as i32;
    (middle(sw, w), middle(sh, h), w as u32, h as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lays_the_picture_as_windows_does() {
        let screen = (1920, 1080);
        assert_eq!(place(Fit::Fill, (1000, 1000), screen), (0, -420, 1920, 1920));
        assert_eq!(place(Fit::Whole, (1000, 1000), screen), (420, 0, 1080, 1080));
        assert_eq!(place(Fit::Stretch, (10, 10), screen), (0, 0, 1920, 1080));
        assert_eq!(place(Fit::Center, (2000, 1000), screen), (-40, 40, 2000, 1000));
        assert_eq!(place(Fit::Tile, (64, 64), screen), (0, 0, 64, 64));
    }
}
