//! The whole look of AzOS in one place: change it here. The matter of Veka's popovers, for everything.

use veka::graphics::CornerRadii;
use veka::prelude::*;

/// The height of the bar, in points.
pub const BAR: f32 = 32.0;
/// The height of the Dock with the space around it.
pub const DOCK: f32 = 88.0;
pub const DOCK_ICON: f32 = 44.0;
pub const START: Size = Size::new(640.0, 600.0);
pub const START_ICON: f32 = 48.0;
pub const QUICK: Size = Size::new(336.0, 236.0);
/// The picture of a window, and the line of its title over it.
pub const PREVIEW: Size = Size::new(208.0, 124.0);
pub const PREVIEW_TITLE: f32 = 24.0;
/// Around the previews, and between them.
pub const PREVIEW_GAP: f32 = 8.0;
/// Between a panel and what it comes from.
const GAP: f32 = 8.0;

/// The start panel over the Dock, in the middle; smaller on a small screen. `free` is what the bar and the Dock
/// leave.
pub fn start_frame(free: Rect) -> Rect {
    let w = START.width.min(free.width() - 2.0 * GAP);
    let h = START.height.min(free.height() - GAP);
    Rect::new(free.x() + (free.width() - w) / 2.0, free.max_y() - h, w, h)
}

/// The quick settings under the corner of the bar.
pub fn quick_frame(free: Rect) -> Rect {
    let h = QUICK.height.min(free.height() - 2.0 * GAP);
    Rect::new(free.max_x() - QUICK.width - GAP, free.y() + GAP, QUICK.width, h)
}

/// How many previews fit in this width.
pub fn previews_in(width: f32) -> usize {
    (((width - 2.0 * GAP - PREVIEW_GAP) / (PREVIEW.width + PREVIEW_GAP)) as usize).max(1)
}

/// `count` previews over the Dock, around the middle of an icon as far as the screen allows.
pub fn preview_frame(free: Rect, center: f32, count: usize) -> Rect {
    let w = count as f32 * (PREVIEW.width + PREVIEW_GAP) + PREVIEW_GAP;
    let h = PREVIEW.height + PREVIEW_TITLE + 3.0 * PREVIEW_GAP;
    let (first, last) = (free.x() + GAP, free.max_x() - GAP - w);
    Rect::new((center - w / 2.0).min(last).max(first), free.max_y() - h, w, h)
}

const LIT: &str = "AzOS.Lit";
const TILE: &str = "AzOS.Tile";

pub fn theme() -> Theme {
    let both = |name, light: f32, dark: f32| {
        (
            Token::custom(name),
            Color::hex(0xFFFFFF).opacity(light),
            Color::hex(0xFFFFFF).opacity(dark),
        )
    };
    let (lit, tile) = (both(LIT, 0.45, 0.16), both(TILE, 0.3, 0.09));
    Theme::new("AzOS")
        .color(Token::Tint, Color::hex(0x0A78FF), Color::hex(0x3D9BFF))
        // Readable on a clear matter.
        .color(
            Token::Placeholder,
            Color::hex(0x000000).opacity(0.5),
            Color::hex(0xFFFFFF).opacity(0.62),
        )
        .color(lit.0, lit.1, lit.2)
        .color(tile.0, tile.1, tile.2)
}

fn round(radius: f32) -> Shape {
    Shape::RoundedRectangle(CornerRadii::all(radius))
}

/// The matter of the menus and the popovers of Veka. The more there is to read on it, the more it blurs.
fn matter(shape: Shape, blur: f32) -> AbstractWaves {
    Material::ultra_thin().blur(blur).shape(shape)
}

/// What the bar lies on.
pub fn strip(content: Element) -> Element {
    content.material(matter(Shape::Rectangle, 8.0))
}

/// What the Dock lies on.
pub fn island(content: Element) -> Element {
    content.material(matter(round(22.0), 4.0))
}

/// What a panel lies on.
pub fn panel(content: Element) -> Element {
    content.material(matter(round(24.0), 14.0))
}

/// What is under the pointer or picked.
pub fn lit(content: Element, on: bool, radius: f32) -> Element {
    if on {
        content.background_shape(Token::custom(LIT), round(radius))
    } else {
        content
    }
}

/// A group of things in a panel.
pub fn tile(content: Element) -> Element {
    content.background_shape(Token::custom(TILE), round(16.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_stay_on_the_screen() {
        let free = Rect::new(0.0, 32.0, 1000.0, 600.0);
        let middle = preview_frame(free, 500.0, 2);
        assert_eq!((middle.center().x, middle.max_y()), (500.0, free.max_y()));
        assert_eq!(preview_frame(free, 20.0, 2).x(), GAP);
        let most = previews_in(free.width());
        let wide = preview_frame(free, 980.0, most);
        assert!(wide.x() >= GAP && wide.max_x() <= free.width() - GAP);
    }
}
