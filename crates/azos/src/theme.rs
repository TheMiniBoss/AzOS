//! The whole look of AzOS in one place: change it here. Each style has its places, its sizes and its matter.

use veka::graphics::CornerRadii;
use veka::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// A bar, a floating Dock, and the matter of Veka's popovers.
    Waves,
    /// Clear glass, the mark of AzOS in the bar, and icons that grow as the pointer goes over them.
    Glass,
    /// A single strip at the bottom, with the icons in the middle and the clock in its corner.
    Strip,
}

/// The places and the sizes of a style, in points.
pub struct Look {
    pub name: &'static str,
    /// The height of the bar at the top; none without it.
    pub bar: Option<f32>,
    /// The height of the Dock with the space around it.
    pub dock: f32,
    /// What its window takes more, over the apps, for the menus of the icons. Clicks go through it.
    pub above: f32,
    pub icon: f32,
    /// An icon with its mark.
    pub tile: Size,
    /// How much an icon grows under the pointer, and how much the ones beside it.
    pub grown: [f32; 2],
    /// What the icons leave on the sides of the Dock.
    pub sides: f32,
    /// The corners of a panel, of a group in it, and of a button.
    pub corners: [f32; 3],
    pub start: Size,
    pub start_icon: f32,
    /// The narrowest an app is in the start panel.
    pub start_cell: f32,
}

const WAVES: Look = Look {
    name: "Waves",
    bar: Some(32.0),
    dock: 88.0,
    above: 0.0,
    icon: 44.0,
    tile: Size::new(10.0, 8.0),
    grown: [1.14, 1.0],
    sides: 80.0,
    corners: [24.0, 16.0, 14.0],
    start: Size::new(640.0, 600.0),
    start_icon: 48.0,
    start_cell: 92.0,
};

const GLASS: Look = Look {
    name: "Glass",
    bar: Some(28.0),
    dock: 92.0,
    icon: 48.0,
    tile: Size::new(12.0, 8.0),
    grown: [1.26, 1.1],
    corners: [30.0, 18.0, 16.0],
    start: Size::new(860.0, 640.0),
    start_icon: 64.0,
    start_cell: 116.0,
    ..WAVES
};

const STRIP: Look = Look {
    name: "Strip",
    bar: None,
    dock: 48.0,
    above: 48.0,
    icon: 26.0,
    tile: Size::new(14.0, 14.0),
    grown: [1.0, 1.0],
    // The corner on the right, and as much on the left.
    sides: 440.0,
    corners: [10.0, 8.0, 6.0],
    start_icon: 36.0,
    ..WAVES
};

pub const STYLES: [Style; 3] = [Style::Waves, Style::Glass, Style::Strip];

impl Style {
    pub fn look(self) -> &'static Look {
        match self {
            Style::Waves => &WAVES,
            Style::Glass => &GLASS,
            Style::Strip => &STRIP,
        }
    }
}

const STYLE: &str = "style";

/// The style in use. A view that reads it follows it.
pub fn style() -> Style {
    let saved = UserDefaults::standard().get::<String>(STYLE).unwrap_or_default();
    STYLES
        .into_iter()
        .find(|s| s.look().name == saved)
        .unwrap_or(Style::Waves)
}

pub fn look() -> &'static Look {
    style().look()
}

/// For the next times too.
pub fn use_style(style: Style) {
    UserDefaults::standard().set(STYLE, &style.look().name.to_string());
}

pub const QUICK: Size = Size::new(336.0, 300.0);
/// What the line of an update adds to it.
const UPDATE: f32 = 64.0;
/// What an app that plays adds to it.
const MEDIA: f32 = 84.0;
pub const CALENDAR: Size = Size::new(336.0, 380.0);
/// The picture of a window, and the line of its title over it.
pub const PREVIEW: Size = Size::new(208.0, 124.0);
pub const PREVIEW_TITLE: f32 = 24.0;
/// Around the previews, and between them.
pub const PREVIEW_GAP: f32 = 8.0;
/// Between a panel and what it comes from.
const GAP: f32 = 8.0;

/// The start panel, in the middle; smaller on a small screen. `free` is what the bar and the Dock leave.
pub fn start_frame(free: Rect) -> Rect {
    let size = look().start;
    let w = size.width.min(free.width() - 2.0 * GAP);
    let h = size.height.min(free.height() - 2.0 * GAP);
    let y = match style() {
        Style::Waves => free.max_y() - h,
        Style::Glass => free.y() + (free.height() - h) / 2.0,
        Style::Strip => free.max_y() - GAP - h,
    };
    Rect::new(free.x() + (free.width() - w) / 2.0, y, w, h)
}

/// The size of the quick settings.
pub fn quick(update: bool, media: bool) -> Size {
    let more = [(update, UPDATE), (media, MEDIA)];
    let more: f32 = more.iter().filter(|(on, _)| *on).map(|(_, h)| h).sum();
    Size::new(QUICK.width, QUICK.height + more)
}

/// What the notifications add to the calendar.
pub const NOTE: f32 = 72.0;
pub const NOTES_TITLE: f32 = 36.0;

/// The size of the calendar, with this many notifications; `None` when Windows does not give them.
pub fn calendar(notes: Option<usize>) -> Size {
    let more = match notes {
        Some(0) => 0.0,
        // The others with the wheel.
        Some(count) => NOTES_TITLE + PREVIEW_GAP + count.min(3) as f32 * (NOTE + PREVIEW_GAP),
        None => NOTES_TITLE + PREVIEW_GAP,
    };
    Size::new(CALENDAR.width, CALENDAR.height + more)
}

/// A panel in the corner it comes from.
pub fn corner_frame(free: Rect, size: Size) -> Rect {
    let h = size.height.min(free.height() - 2.0 * GAP);
    let y = match look().bar {
        Some(_) => free.y() + GAP,
        None => free.max_y() - GAP - h,
    };
    Rect::new(free.max_x() - size.width - GAP, y, size.width, h)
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
    // The Dock has its own space above it; a strip does not.
    let gap = if look().bar.is_some() { 0.0 } else { GAP };
    Rect::new(
        (center - w / 2.0).min(last).max(first),
        free.max_y() - gap - h,
        w,
        h,
    )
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

/// The matter of the style. The more there is to read on it, the more it blurs.
fn lay(content: Element, shape: Shape, blur: f32) -> Element {
    match style() {
        Style::Waves => content.material(Material::ultra_thin().blur(blur).shape(shape)),
        // The edge of the window would cut a shadow.
        Style::Glass => content.glass_with(
            Glass::regular()
                .clarity(1.0 - blur / 20.0)
                .shape(shape)
                .shadow(0.0),
        ),
        Style::Strip => content.backdrop(
            BackdropBlur::default()
                .radius(40.0)
                .tint(Token::WindowBackground, 0.72)
                .saturation(1.7)
                .noise(0.02)
                .shape(shape),
        ),
    }
}

/// What the bar lies on.
pub fn strip(content: Element) -> Element {
    match style() {
        // The bent edges of a glass are for a shape that floats.
        Style::Glass => content.backdrop(
            BackdropBlur::default()
                .radius(14.0)
                .tint(Token::WindowBackground, 0.2),
        ),
        _ => lay(content, Shape::Rectangle, 8.0),
    }
}

/// What the Dock lies on.
pub fn island(content: Element) -> Element {
    lay(content, round(22.0), 4.0)
}

/// What a panel lies on.
pub fn panel(content: Element) -> Element {
    let radius = look().corners[0];
    let laid = lay(content, round(radius), 14.0);
    if style() == Style::Strip {
        let edge = RoundedRectangle(radius).stroke(Token::Foreground.opacity(0.14), 1.0);
        laid.overlay(edge.allows_hit_testing(false))
    } else {
        laid
    }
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
    content.background_shape(Token::custom(TILE), round(look().corners[1]))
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
