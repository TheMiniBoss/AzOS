//! All the open windows at once, live, to go to one of them or close it.

use azos_core::dock::Click;
use azos_core::overview::{Step, lay, step};
use azos_core::windows::WindowId;
use veka::prelude::*;
use veka::ui::views::{KeyPressResult, stack};

use crate::desktop::{Behind, Desktop, Panel, show};
use crate::views::{fill, icon_view, plain};
use crate::{place, system, theme};

pub const WINDOW: &str = "overview";
/// Around the windows, between them, the line of their title, and the highest one.
const AROUND: f32 = 36.0;
const GAP: f32 = 24.0;
const LINE: f32 = 36.0;
const MOST: f32 = 420.0;
/// What is lit around a window.
const EDGE: f32 = 6.0;

/// What a view of it shows.
struct Shown {
    id: WindowId,
    title: String,
    icon: Option<ImageData>,
    /// None for a minimized window, which has no picture.
    size: Option<(f32, f32)>,
}

fn shown(desktop: &Desktop) -> Vec<Shown> {
    let items = desktop.dock();
    let of = |id| items.iter().find(|i| i.windows.contains(&id));
    let windows = desktop.windows.windows().iter().map(|w| Shown {
        id: w.id,
        title: w.title.clone(),
        icon: of(w.id).and_then(|i| desktop.icon(i.app.as_deref(), i.program.as_deref())),
        size: (!w.minimized).then(|| system::size(w.id)).flatten(),
    });
    windows.collect()
}

pub fn view(desktop: Shared<Desktop>) -> Element {
    component(move || {
        let chosen = State::new(None::<usize>);
        let focused = State::new(true);
        let (rank, windows, behind) = desktop.with(|d| {
            let rank = d.open.filter(|(panel, _)| *panel == Panel::Overview);
            // Nothing when it is closed: each window is laid anew the next time.
            let windows = rank.map(|_| shown(d)).unwrap_or_default();
            (rank.map(|(_, rank)| rank), windows, d.screen.clone())
        });
        let free = rank.and_then(place::of).map_or(Rect::default(), |p| p.free);
        let room = (free.width() - 2.0 * AROUND, free.height() - 2.0 * AROUND);
        let sizes: Vec<_> = windows.iter().map(|w| w.size).collect();
        let places = lay(&sizes, room, (GAP, LINE, MOST));
        let ids: Vec<_> = windows.iter().map(|w| w.id).collect();
        let count = ids.len();
        let mut rows: Vec<Vec<Element>> = Vec::new();
        for (i, (window, place)) in windows.into_iter().zip(&places).enumerate() {
            if place.row == rows.len() {
                rows.push(Vec::new());
            }
            let picture = Size::new(place.width, place.height - LINE);
            let lit = chosen.get() == Some(i);
            rows[place.row].push(card(&desktop, window, rank.unwrap_or(0), picture, lit));
        }
        let content = if rows.is_empty() {
            Text("No open window").font(Font::Title3)
        } else {
            let rows = rows
                .into_iter()
                .map(|r| stack(Axis::Horizontal, GAP, r))
                .collect();
            stack(Axis::Vertical, GAP, rows)
        };
        let (out, keys, kept) = (desktop.clone(), desktop.clone(), ids.clone());
        let laid = content
            .frame_flex(fill(), fill())
            .content_shape(Shape::Rectangle)
            .on_tap(move || show(&out, None))
            .focusable()
            .focused(focused)
            .on_any_key_press(move |press| {
                let to = match press.key {
                    KeyEquivalent::Escape => {
                        show(&keys, None);
                        return KeyPressResult::Handled;
                    }
                    KeyEquivalent::Enter => {
                        if let Some(id) = chosen.get().and_then(|i| ids.get(i)) {
                            go(&keys, *id);
                        }
                        return KeyPressResult::Handled;
                    }
                    KeyEquivalent::ArrowLeft => Step::Left,
                    KeyEquivalent::ArrowRight => Step::Right,
                    KeyEquivalent::ArrowUp => Step::Up,
                    KeyEquivalent::ArrowDown => Step::Down,
                    _ => return KeyPressResult::Ignored,
                };
                chosen.set(step(&places, chosen.get(), to));
                KeyPressResult::Handled
            })
            .on_change(count, move || system::keep_live(&kept))
            .on_change(rank, move || {
                chosen.set(None);
                focused.set(true);
            });
        ZStack![ground(behind, free), laid]
            .foreground(Color::White)
            .theme(theme::theme())
    })
}

fn go(desktop: &Shared<Desktop>, id: WindowId) {
    system::click(Click::Activate(id));
    show(desktop, None);
}

/// The wallpaper, darker, in the place of the windows.
fn ground(behind: Option<Behind>, free: Rect) -> Element {
    let dark = Rectangle().fill(Color::hex(0x0B0F1A).opacity(0.45));
    let Some((picture, whole)) = behind.filter(|(_, r)| r.width() > 0.0 && r.height() > 0.0) else {
        return Rectangle().fill(Color::hex(0x141A28));
    };
    let (u, v) = (
        |x: f32| (x - whole.x()) / whole.width(),
        |y: f32| (y - whole.y()) / whole.height(),
    );
    let part =
        Image(picture)
            .resizable()
            .image_region(u(free.x()), v(free.y()), u(free.max_x()), v(free.max_y()));
    ZStack![part.frame_flex(fill(), fill()), dark]
}

fn card(desktop: &Shared<Desktop>, window: Shown, rank: usize, picture: Size, lit: bool) -> Element {
    let Shown {
        id,
        title,
        icon,
        size,
    } = window;
    let (width, height) = (picture.width, picture.height);
    // The icon shows until Windows lays the window over it.
    let mut inside = icon_view(icon.clone(), &title, 64.0).frame(width, height);
    if size.is_some() {
        inside = inside.on_geometry_change(move |room| system::show_live(WINDOW, id, rank, room));
    }
    let ground = Shape::RoundedRectangle(veka::graphics::CornerRadii::all(8.0));
    let inside = inside.background_shape(Color::White.opacity(0.1), ground);
    let to = desktop.clone();
    let open = plain(inside, false, 8.0, move || go(&to, id))
        .accessibility_label(title.clone())
        .frame(width, height);
    let close = plain(
        SystemImage("xmark")
            .font(Font::Footnote)
            .foreground(Color::White)
            .frame(24, 24),
        false,
        12.0,
        move || system::close(&[id]),
    )
    .accessibility_label("Close")
    .frame(24, 24);
    let line = HStack![spacing: Spacing::Xs;
        icon_view(icon, &title, 18.0),
        Text(title).font(Font::Footnote).font_weight(Weight::Medium).line_limit(1),
        Spacer(),
        close,
    ]
    .padding_hv(Spacing::Xs, 0.0)
    .frame(width, LINE);
    let edge = RoundedRectangle(12.0)
        .stroke(Color::White.opacity(if lit { 0.9 } else { 0.0 }), 2.5)
        .padding(-EDGE)
        .allows_hit_testing(false);
    VStack![spacing: 0; open, line].overlay(edge).id(id.0 as i64)
}
