//! The Screenshot app: the screen as it was, to take a part of it, a window or all of it. The picture goes to the
//! clipboard and in a file.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use azos_core::apps::{Icon, SCREENSHOT};
use azos_core::capture::{between, part, under};
use azos_core::edge::Area;
use veka::foundation::{Cursor, Key as Press};
use veka::prelude::*;
use veka::ui::run_on_main_thread;
use veka::ui::views::{DragGesture, KeyPressResult};

use crate::desktop::{Desktop, image};
use crate::settings::{quiet, symbol};
use crate::views::fill;
use crate::{photos, place, system, theme};

/// The names of its windows: the whole screen, and what was taken.
pub const WINDOW: &str = "capture";
pub const TAKEN: &str = "captured";

/// The window of what was taken, and how far it is from the corner.
const CARD: Size = Size::new(264.0, 212.0);
const AWAY: f32 = 16.0;
/// How long it stays.
const STAYS: Duration = Duration::from_secs(6);

/// A screen as it was.
struct Still {
    screen: Screen,
    pixels: Arc<Icon>,
    image: ImageData,
    windows: Vec<Area>,
}

#[derive(Default)]
struct Capture {
    still: Option<Still>,
    /// What was taken, and its file or what went wrong.
    taken: Option<(ImageData, Result<PathBuf, String>)>,
    /// One more at each picture.
    turn: u32,
}

thread_local! {
    static STATE: RefCell<Option<Shared<Capture>>> = const { RefCell::new(None) };
}

fn state() -> Shared<Capture> {
    STATE.with_borrow_mut(|s| s.get_or_insert_with(|| Shared::new(Capture::default())).clone())
}

/// Declares its windows, made by `shell`.
pub fn declare(app: App, shell: fn(&str, &str, Size) -> Window) -> App {
    app.window_with(
        shell(WINDOW, "AzOS screenshot", Size::new(800.0, 600.0)).visible(false),
        || choose(state()),
    )
    .window_with(
        shell(TAKEN, "AzOS screenshot taken", CARD)
            .activates(false)
            .visible(false),
        || taken(state()),
    )
}

/// Its icon.
pub fn start(desktop: &Shared<Desktop>) {
    let drawn = ImageRenderer::new(symbol("viewfinder", 0x2F9E8F, 64.0))
        .is_opaque(false)
        .scale(2.0)
        .rgba();
    match drawn {
        Ok((width, height, rgba)) => desktop.update(|d| {
            d.add_icon(SCREENSHOT.into(), Icon { width, height, rgba });
        }),
        Err(e) => eprintln!("AzOS: no icon for the screenshots: {e}"),
    }
}

/// From the start panel, once it has left the screen.
pub fn open() {
    take(Duration::from_millis(400));
}

/// Takes the screen that the pointer is on. From any thread.
pub fn take(after: Duration) {
    thread::spawn(move || {
        thread::sleep(after);
        let Some(screen) = place::of(system::pointed()).map(|p| p.screen) else {
            return;
        };
        let Some((pixels, windows)) = system::still(&screen) else {
            return;
        };
        let Some(image) = image(pixels.clone()) else {
            return;
        };
        run_on_main_thread(move || {
            let capture = state();
            // The key again, while the user chooses.
            if capture.with(|c| c.still.is_some()) {
                show_window(WINDOW);
                return;
            }
            set_window_frame_on(WINDOW, &screen, screen.frame);
            hide_window(TAKEN);
            capture.update(|c| {
                c.turn += 1;
                c.taken = None;
                c.still = Some(Still {
                    screen,
                    pixels: Arc::new(pixels),
                    image,
                    windows,
                });
            });
            show_window(WINDOW);
        });
    });
}

fn leave() -> Option<Still> {
    hide_window(WINDOW);
    let capture = state();
    let mut still = None;
    capture.update(|c| still = c.still.take());
    still
}

/// Keeps this part of the screen.
fn keep(area: Area) {
    let Some(still) = leave() else {
        return;
    };
    let (turn, owner) = (state().with(|c| c.turn), system::owner(WINDOW));
    thread::spawn(move || {
        let picture = part(&still.pixels, area);
        let file = system::keep_still(&picture, owner);
        let Some(seen) = image(picture) else {
            return;
        };
        run_on_main_thread(move || {
            let capture = state();
            // Another one has begun.
            if capture.with(|c| c.turn) != turn {
                return;
            }
            capture.update(|c| c.taken = Some((seen, file)));
            let id = &still.screen.id;
            if let Some(place) = place::all().iter().find(|p| p.screen.id == *id) {
                let (x, y) = (place.free.max_x(), place.free.max_y());
                let at = Rect::new(
                    x - CARD.width - AWAY,
                    y - CARD.height - AWAY,
                    CARD.width,
                    CARD.height,
                );
                set_window_frame_on(TAKEN, &place.screen, at);
                show_window(TAKEN);
            }
        });
        thread::sleep(STAYS);
        run_on_main_thread(move || forget(turn));
    });
}

/// Puts away what was taken, unless another one took its place.
fn forget(turn: u32) {
    let capture = state();
    if capture.with(|c| c.turn == turn && c.taken.is_some()) {
        hide_window(TAKEN);
        capture.update(|c| c.taken = None);
    }
}

fn choose(capture: Shared<Capture>) -> Element {
    component(move || {
        let focused = State::new(true);
        // Where the pointer is, and where it was pressed, in points.
        let pointer = State::new(None::<Point>);
        let pressed = State::new(None::<Point>);
        let turn = capture.with(|c| c.turn);
        let still = capture.with(|c| {
            c.still
                .as_ref()
                .map(|s| (s.image.clone(), s.windows.clone(), s.screen.clone()))
        });
        let Some((picture, windows, screen)) = still else {
            return Rectangle().fill(Color::Black);
        };
        let scale = screen.scale;
        let pixel = move |at: Point| ((at.x * scale).round() as i32, (at.y * scale).round() as i32);
        let size = pixel(Point::new(screen.frame.width(), screen.frame.height()));
        let windows = std::rc::Rc::new(windows);
        let all = windows.clone();
        let area = move |from: Option<Point>, to: Option<Point>| {
            let to = to.map_or((-1, -1), pixel);
            from.and_then(|from| between(pixel(from), to, size))
                .unwrap_or_else(|| under(&all, to, size))
        };
        let shown = area.clone();
        let over = component(move || {
            let drawing = pressed.get().zip(pointer.get());
            let drawing = drawing.is_some_and(|(a, b)| between(pixel(a), pixel(b), size).is_some());
            around(shown(pressed.get(), pointer.get()), scale, screen.frame, drawing)
        });
        ZStack![
            Image(picture).resizable().frame_flex(fill(), fill()),
            over.allows_hit_testing(false),
        ]
        .content_shape(Shape::Rectangle)
        .gesture(
            DragGesture::new()
                .minimum_distance(0.0)
                .on_changed(move |drag| {
                    pressed.set(Some(drag.start_location));
                    pointer.set(Some(drag.location));
                })
                .on_ended(move |drag| {
                    pressed.set(None);
                    keep(area(Some(drag.start_location), Some(drag.location)));
                }),
        )
        .on_continuous_hover(move |hover| {
            if let Some(at) = hover.location() {
                pointer.set(Some(at));
            }
        })
        .cursor(Cursor::Crosshair)
        .focusable()
        .focused(focused)
        .on_any_key_press(move |press| {
            match press.key {
                Press::Escape => {
                    leave();
                }
                Press::Enter => keep(under(&[], (0, 0), size)),
                _ => return KeyPressResult::Ignored,
            }
            KeyPressResult::Handled
        })
        .id(i64::from(turn))
        .on_change(turn, move || {
            pointer.set(None);
            pressed.set(None);
            focused.set(true);
        })
        .theme(theme::theme())
    })
}

/// Darkens what is around the area, and says how to choose it, or its size while it is drawn.
fn around(area: Area, scale: f32, screen: Rect, drawing: bool) -> Element {
    let [left, top, right, bottom] =
        [area.left, area.top, area.right, area.bottom].map(|side| side as f32 / scale);
    let (width, height) = (screen.width(), screen.height());
    let at = |view: Element, r: Rect| {
        view.frame(r.width(), r.height())
            .position(r.x() + r.width() / 2.0, r.y() + r.height() / 2.0)
    };
    let dark = |x: f32, y: f32, w: f32, h: f32| {
        at(
            Rectangle().fill(Color::Black.opacity(0.45)),
            Rect::new(x, y, w.max(0.0), h.max(0.0)),
        )
    };
    let edge = Rectangle().fill(Color::Clear).stroke(Color::White, 1.5);
    let says = if drawing {
        format!("{} × {}", area.right - area.left, area.bottom - area.top)
    } else {
        "Drag over a part, click a window, or press Enter for the whole screen. Esc leaves.".into()
    };
    let says = Text(says)
        .foreground(Color::White)
        .padding_hv(Spacing::Large, Spacing::Small)
        .background_shape(Color::Black.opacity(0.75), Shape::Capsule);
    ZStack![
        dark(0.0, 0.0, width, top),
        dark(0.0, bottom, width, height - bottom),
        dark(0.0, top, left, bottom - top),
        dark(right, top, width - right, bottom - top),
        at(edge, Rect::new(left, top, right - left, bottom - top)),
        says.position(width / 2.0, height - 140.0),
    ]
}

/// The picture that was taken. A click opens it.
fn taken(capture: Shared<Capture>) -> Element {
    component(move || {
        let Some((picture, file)) = capture.with(|c| c.taken.clone()) else {
            return Rectangle().fill(Color::Clear);
        };
        let turn = capture.with(|c| c.turn);
        let says = match &file {
            Ok(_) => "Copied, and kept in Pictures".to_string(),
            Err(why) => why.clone(),
        };
        let card = VStack![spacing: Spacing::Small;
            Image(picture).resizable().scaled_to_fit().frame_flex(fill(), fill()),
            quiet(says).line_limit(2),
        ]
        .padding(Spacing::Medium)
        .frame_flex(fill(), fill())
        .background_shape(
            Token::WindowBackground,
            Shape::RoundedRectangle(CornerRadii::all(16.0)),
        );
        ButtonWith(card, move || {
            if let Ok(path) = &file {
                photos::open_on(path);
            }
            forget(turn);
        })
        .button_style(ButtonStyle::Plain)
        .accessibility_label("Open the screenshot")
        .theme(theme::theme())
    })
}
