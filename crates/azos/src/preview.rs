//! When the previews of the windows of an app are over the Dock.
//!
//! They come after the pointer has stayed on an icon, follow it from one icon to the next, and leave it the time to
//! reach them.

use std::cell::{Cell, RefCell};
use std::thread;
use std::time::Duration;

use azos_core::windows::WindowId;
use veka::prelude::*;

use crate::desktop::{Behind, Desktop, on_main};
use crate::{system, theme};

pub const WINDOW: &str = "preview";
const BEFORE: Duration = Duration::from_millis(400);
const AFTER: Duration = Duration::from_millis(250);

/// The previews on screen.
#[derive(Clone)]
pub struct Shown {
    /// The app, as in the Dock.
    pub key: String,
    /// The middle of its icon, from the left of the screen.
    center: f32,
    pub behind: Option<Behind>,
}

thread_local! {
    /// What the bar and the Dock leave of the screen.
    static FREE: Cell<Rect> = const { Cell::new(Rect::ZERO) };
    /// What the pointer is on, and how many times that changed.
    static OVER: RefCell<(u32, Option<(String, f32)>)> = const { RefCell::new((0, None)) };
}

pub fn set_free(free: Rect) {
    FREE.set(free);
}

/// The pointer comes on the icon of an app, or leaves it.
pub fn point(desktop: &Shared<Desktop>, icon: Option<(String, f32)>) {
    let open = desktop.with(|d| d.preview.is_some());
    let turn = OVER.with_borrow_mut(|over| {
        *over = (over.0.wrapping_add(1), icon.clone());
        over.0
    });
    if icon.is_some() && open {
        return set(desktop, icon);
    }
    let wait = if icon.is_some() { BEFORE } else { AFTER };
    thread::spawn(move || {
        thread::sleep(wait);
        on_main(move |desktop| {
            let (last, icon) = OVER.with_borrow(Clone::clone);
            if last == turn {
                set(desktop, icon);
            }
        });
    });
}

/// The pointer is on the previews, or leaves them.
pub fn hold(desktop: &Shared<Desktop>, on: bool) {
    let shown = desktop.with(|d| d.preview.clone());
    point(desktop, shown.filter(|_| on).map(|s| (s.key, s.center)));
}

/// At once, even if the pointer stays there.
pub fn close(desktop: &Shared<Desktop>) {
    OVER.with_borrow_mut(|over| *over = (over.0.wrapping_add(1), None));
    set(desktop, None);
}

/// The windows of an app, at most as many as fit on the screen.
pub fn windows(desktop: &Desktop, key: &str) -> Vec<WindowId> {
    let item = desktop.dock().into_iter().find(|i| i.key == key);
    let mut windows = item.map(|i| i.windows).unwrap_or_default();
    windows.truncate(theme::previews_in(FREE.get().width()));
    windows
}

fn set(desktop: &Shared<Desktop>, icon: Option<(String, f32)>) {
    let (before, panel) = desktop.with(|d| (d.preview.clone(), d.open));
    let icon = icon.filter(|_| panel.is_none());
    let windows = icon.as_ref().map(|(key, _)| desktop.with(|d| windows(d, key)));
    match (icon, windows) {
        (Some((key, center)), Some(windows)) if !windows.is_empty() => {
            let screen = screens().into_iter().find(|s| s.primary);
            // Once: later, the previews themselves would be on it.
            let behind = match before {
                Some(before) => before.behind,
                None => system::behind_panel(),
            };
            desktop.update(|d| d.preview = Some(Shown { key, center, behind }));
            if let Some(screen) = screen {
                let frame = theme::preview_frame(FREE.get(), center, windows.len());
                set_window_frame_on(WINDOW, &screen, frame);
            }
            show_window(WINDOW);
            system::follow_pictures(windows);
        }
        _ if before.is_some() => {
            hide_window(WINDOW);
            system::follow_pictures(Vec::new());
            desktop.update(|d| {
                d.preview = None;
                // A minimized window keeps its last picture.
                let windows = d.windows.windows();
                d.pictures.retain(|id, _| windows.iter().any(|w| w.id == *id));
            });
        }
        _ => {}
    }
}

/// A window opened or closed: the place they take changes.
pub fn fit(desktop: &Shared<Desktop>) {
    let shown = desktop.with(|d| d.preview.clone());
    if let Some(shown) = shown {
        set(desktop, Some((shown.key, shown.center)));
    }
}
