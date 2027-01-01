//! The whole look of AzOS in one place: change it here. For now, the Abstract Waves of Veka.

use veka::graphics::CornerRadii;
use veka::prelude::*;

/// The height of the bar, in points.
pub const BAR: f32 = 34.0;
/// The height of the Dock with the space around it.
pub const DOCK: f32 = 96.0;
pub const DOCK_ICON: f32 = 48.0;
pub const LAUNCHER: Size = Size::new(720.0, 560.0);
pub const LAUNCHER_ICON: f32 = 52.0;

/// The launcher in the middle of the free part of the screen, smaller on a small one.
pub fn launcher_frame(free: Rect) -> Rect {
    let (w, h) = (
        LAUNCHER.width.min(free.width()),
        LAUNCHER.height.min(free.height()),
    );
    Rect::new(
        free.x() + (free.width() - w) / 2.0,
        free.y() + (free.height() - h) / 2.0,
        w,
        h,
    )
}

const BACKING: &str = "AzOS.Backing";
const LIT: &str = "AzOS.Lit";

pub fn theme() -> Theme {
    Theme::new("AzOS")
        .color(Token::Tint, Color::hex(0x0A78FF), Color::hex(0x3D9BFF))
        // Veka cannot bend the desktop behind a window yet: the waves lie on a veil of color instead.
        .color(
            Token::custom(BACKING),
            Color::hex(0xEEF2FA).opacity(0.72),
            Color::hex(0x14182A).opacity(0.66),
        )
        .color(
            Token::custom(LIT),
            Color::hex(0x0A78FF).opacity(0.16),
            Color::hex(0x8FC2FF).opacity(0.2),
        )
}

/// What the bar lies on: the quiet waves of a panel, for small text.
pub fn strip(content: Element) -> Element {
    let shape = Shape::Rectangle;
    content
        .material(Material::panel().shape(shape))
        .background_shape(Token::custom(BACKING), shape)
}

/// What the Dock and the launcher lie on: colored waves, `calm` ones under text. They are still, so that the desktop costs nothing
/// while nobody touches it.
pub fn surface(content: Element, radius: f32, calm: bool) -> Element {
    let shape = Shape::RoundedRectangle(CornerRadii::all(radius));
    let waves = Material::abstract_waves();
    let waves = if calm {
        let size = waves.wave_size * 2.6;
        waves.wave_size(size).intensity(0.28)
    } else {
        waves.intensity(0.6)
    };
    content
        .material(waves.shape(shape).chroma(Chroma::Always).speed(0.0))
        .background_shape(Token::custom(BACKING), shape)
}

/// What is under the pointer or picked.
pub fn lit(content: Element, on: bool, radius: f32) -> Element {
    if on {
        content.background_shape(
            Token::custom(LIT),
            Shape::RoundedRectangle(CornerRadii::all(radius)),
        )
    } else {
        content
    }
}
