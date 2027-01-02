//! The buttons of AzOS over those of the other apps, when the user asks for them: one small window for each app.

use azos_core::buttons::{Buttons, Kind};
use azos_core::windows::WindowId;
use veka::graphics::CornerRadii;
use veka::prelude::*;
use veka::ui::views::stack;

use crate::desktop::Desktop;
use crate::{shell, system, theme, views};

/// How many apps at most, the front ones first.
pub const MOST: usize = 6;
const CORNER: f32 = 8.0;
const DISC: f32 = 22.0;

fn names() -> [String; MOST] {
    std::array::from_fn(|slot| format!("buttons {slot}"))
}

/// Declares their windows, which open when they are asked for.
pub fn declare(app: App, desktop: &Shared<Desktop>) -> App {
    names().into_iter().enumerate().fold(app, |app, (slot, name)| {
        let desktop = desktop.clone();
        // Out of the screens, until there are buttons to cover.
        let window = shell(
            &name,
            &format!("AzOS buttons {}", slot + 1),
            Size::new(138.0, 32.0),
        )
        .level(WindowLevel::Normal)
        .position(Point::new(-30000.0, -30000.0))
        .activates(false);
        app.window_group(name, window, move || {
            let opened = desktop.clone();
            view(desktop.clone(), slot).on_appear(move || {
                let (covers, left) = opened.with(|d| (d.covers, d.left));
                if covers {
                    system::cover_buttons(&names(), left);
                }
            })
        })
    })
}

const BUTTONS: &str = "window_buttons";
const LEFT: &str = "window_buttons_left";

pub fn start(desktop: &Shared<Desktop>) {
    desktop.update(|d| d.left = UserDefaults::standard().get(LEFT).unwrap_or(false));
    if UserDefaults::standard().get(BUTTONS).unwrap_or(false) {
        cover(desktop, true);
    }
}

/// For the next times too.
pub fn ask(desktop: &Shared<Desktop>, on: bool) {
    UserDefaults::standard().set(BUTTONS, &on);
    cover(desktop, on);
}

/// Changes their side.
pub fn ask_left(desktop: &Shared<Desktop>, left: bool) {
    UserDefaults::standard().set(LEFT, &left);
    system::uncover_buttons();
    desktop.update(|d| d.left = left);
    system::cover_buttons(&names(), left);
}

fn cover(desktop: &Shared<Desktop>, on: bool) {
    desktop.update(|d| d.covers = on);
    if on {
        names().into_iter().for_each(open_window);
    } else {
        system::uncover_buttons();
        names().into_iter().for_each(dismiss_window_id);
        desktop.update(|d| d.buttons = Default::default());
    }
}

fn view(desktop: Shared<Desktop>, slot: usize) -> Element {
    component(move || {
        let Some(buttons) = desktop.with(|d| d.buttons[slot].clone()) else {
            return HStack![].into_element();
        };
        let parts = buttons.parts.iter().map(|(kind, width)| {
            button(buttons.window, *kind, &buttons).frame_flex(
                Flex::new().min(*width).max(*width),
                Flex::new().max(f32::INFINITY),
            )
        });
        if let Some(title) = &buttons.title {
            return bar(&buttons, title, parts.collect());
        }
        let corner = if buttons.maximized {
            0.0
        } else {
            (CORNER - buttons.above).max(0.0)
        };
        let shape = Shape::RoundedRectangle(CornerRadii {
            top_right: corner,
            ..CornerRadii::all(0.0)
        });
        let drawn = stack(Axis::Horizontal, 0.0, parts.collect()).background_shape(color(&buttons), shape);
        let width = Flex::new().min(buttons.width).max(buttons.width);
        views::cornered(drawn, width, buttons.height).theme(theme::theme())
    })
}

fn color(buttons: &Buttons) -> Color {
    let [r, g, b] = buttons.color.map(u32::from);
    Color::hex(r << 16 | g << 8 | b)
}

fn ink(buttons: &Buttons) -> Color {
    Color::hex(if buttons.is_dark() { 0xFFFFFF } else { 0x000000 })
}

/// A whole title bar: what is not a button moves the window.
fn bar(buttons: &Buttons, title: &str, parts: Vec<Element>) -> Element {
    let window = buttons.window;
    let taken: f32 = buttons.parts.iter().map(|p| p.1).sum();
    let ink = ink(buttons).opacity(if buttons.active { 0.85 } else { 0.45 });
    let name = Text(title)
        .font(Font::Footnote)
        .font_weight(Weight::SemiBold)
        .foreground(ink)
        .line_limit(1)
        // As much on the right as the buttons take: in the middle of the window.
        .padding_hv(taken + 8.0, 0.0)
        .frame_flex(Flex::new().max(f32::INFINITY), Flex::new().max(f32::INFINITY))
        .background_shape(color(buttons), Shape::Rectangle)
        .content_shape(Shape::Rectangle)
        .gesture(
            DragGesture::new()
                .minimum_distance(0.0)
                .on_changed(move |drag| {
                    // A mouse can move and stay there: the time tells the press.
                    if drag.time == 0.0 {
                        system::press(window);
                    } else {
                        system::drag(window);
                    }
                })
                .on_ended(move |_| system::let_go(window)),
        )
        .on_right_click(move |_| system::menu(window));
    let drawn = name.overlay(HStack![spacing: 0.0; stack(Axis::Horizontal, 0.0, parts), Spacer()]);
    let width = Flex::new().min(buttons.width).max(buttons.width);
    views::cornered(drawn, width, buttons.height).theme(theme::theme())
}

fn button(window: WindowId, kind: Kind, buttons: &Buttons) -> Element {
    let (white, ink) = (buttons.is_dark(), ink(buttons));
    let (maximized, active, above) = (buttons.maximized, buttons.active, buttons.above);
    component(move || {
        let over = State::new(false);
        let faint = if white { 0.07 } else { 0.1 };
        let (ink, disc) = match (over.get(), kind) {
            (true, Kind::Close) => (Color::hex(0xFFFFFF), Color::hex(0xE5484D)),
            (true, _) => (ink, ink.opacity(2.2 * faint)),
            (false, _) if active => (ink, ink.opacity(faint)),
            (false, _) => (ink.opacity(0.45), ink.opacity(faint / 2.0)),
        };
        let (name, action): (_, fn(WindowId)) = match kind {
            Kind::Minimize => ("Minimize", system::minimize),
            Kind::Zoom if maximized => ("Restore", system::zoom),
            Kind::Zoom => ("Maximize", system::zoom),
            Kind::Close => ("Close", |window| system::close(&[window])),
        };
        let content = glyph(kind, maximized, ink)
            .frame(DISC, DISC)
            .background_shape(disc, Shape::RoundedRectangle(CornerRadii::all(DISC / 2.0)))
            // In the middle of the title bar, which starts higher.
            .padding_insets(Insets {
                bottom: above,
                ..Insets::default()
            })
            .frame_flex(Flex::new().max(f32::INFINITY), Flex::new().max(f32::INFINITY))
            // A button of Veka is a capsule: its corners, and the one of the screen with them, would do nothing.
            .content_shape(Shape::Rectangle);
        content
            .on_tap(move || action(window))
            .on_hover(move |on| over.set(on))
            .accessibility_add_traits(veka::ui::views::AccessibilityTraits::IS_BUTTON)
            .accessibility_label(name)
    })
}

fn glyph(kind: Kind, maximized: bool, ink: Color) -> Element {
    let square = |side: f32| RoundedRectangle(2.0).stroke(ink, 1.3).frame(side, side);
    let line = |length: f32| RoundedRectangle(0.7).fill(ink).frame(length, 1.6);
    match kind {
        Kind::Minimize => line(9.0),
        Kind::Zoom if maximized => {
            ZStack![square(6.5).offset(1.5, -1.5), square(6.5).offset(-1.5, 1.5),].into_element()
        }
        Kind::Zoom => square(8.5),
        Kind::Close => ZStack![
            line(12.0).rotation_effect(45.0),
            line(12.0).rotation_effect(-45.0),
        ]
        .into_element(),
    }
}
