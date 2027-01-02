//! The place of each window: a bar and a Dock on each screen, and the panels on the one that asks for them.
//!
//! A screen is known here by its rank, the main one first.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard};

use azos_core::edge::Edge;
use veka::prelude::*;
use veka::ui::window::{capture_behind_window, dismiss_window_id};

use crate::desktop::{Desktop, on_main, show};
use crate::{hiding, preview, system, theme};

/// Each window is declared at launch: the screens after these stay as they are.
pub const MOST: usize = 8;

#[derive(Clone, PartialEq)]
pub struct Place {
    pub screen: Screen,
    /// What the bar and the Dock leave.
    pub free: Rect,
    /// The window of the Dock, with the room of its menus.
    pub dock: Rect,
}

/// For every thread.
static PLACES: Mutex<Vec<Place>> = Mutex::new(Vec::new());

fn places() -> MutexGuard<'static, Vec<Place>> {
    PLACES.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn all() -> Vec<Place> {
    places().clone()
}

pub fn of(rank: usize) -> Option<Place> {
    places().get(rank).cloned()
}

pub fn bar(rank: usize) -> String {
    named("bar", rank)
}

pub fn dock(rank: usize) -> String {
    named("dock", rank)
}

fn named(window: &str, rank: usize) -> String {
    match rank {
        0 => window.into(),
        _ => format!("{window} {}", rank + 1),
    }
}

/// The windows that stay on a screen in the style in use.
pub fn windows(rank: usize) -> Vec<String> {
    let bar = theme::look().bar.map(|_| bar(rank));
    bar.into_iter().chain([dock(rank)]).collect()
}

/// Changes the style: the windows take their new places.
pub fn use_style(style: theme::Style) {
    theme::use_style(style);
    update(&screens());
}

/// Puts the bars and the Docks where the screens are now. The ones of a new screen open, the ones of a screen that
/// left close.
pub fn update(screens: &[Screen]) {
    thread_local!(static OPEN: RefCell<HashSet<String>> = RefCell::new(windows(0).into_iter().collect()));
    let screens = &screens[..screens.len().min(MOST)];
    // None for a moment, when the only one is replaced.
    if screens.is_empty() {
        return;
    }
    let wanted: HashSet<_> = (0..screens.len()).flat_map(windows).collect();
    let before = OPEN.replace(wanted.clone());
    for name in before.difference(&wanted) {
        system::release(name);
        // The ones of the main screen are there from the launch to the end.
        if [bar(0), dock(0)].contains(name) {
            hide_window(name);
        } else {
            dismiss_window_id(name);
        }
    }
    for name in wanted.difference(&before) {
        show_window(name);
    }
    let look = theme::look();
    let now = screens.iter().enumerate().map(|(rank, screen)| {
        let whole = screen.frame;
        let top = look.bar.map_or(whole.y(), |height| {
            let name = bar(rank);
            let frame = system::reserve(screen, &name, Edge::Top, height);
            set_window_frame_on(name, screen, frame);
            frame.max_y()
        });
        let name = dock(rank);
        let strip = if hiding::on() {
            system::along(screen, &name, look.dock)
        } else {
            system::reserve(screen, &name, Edge::Bottom, look.dock)
        };
        let (y, height) = (strip.y() - look.above, strip.height() + look.above);
        let frame = Rect::new(strip.x(), y, strip.width(), height);
        set_window_frame_on(name, screen, frame);
        Place {
            screen: screen.clone(),
            free: Rect::new(whole.x(), top, whole.width(), strip.y() - top),
            dock: frame,
        }
    });
    let now: Vec<_> = now.collect();
    if *places() != now {
        *places() = now;
        // What is open may have lost its screen.
        on_main(|desktop| {
            preview::close(desktop);
            show(desktop, None);
        });
    }
    system::uncover();
    on_main(capture);
}

/// Veka captures what is under the bars and the Docks where the wallpaper is live.
pub fn capture(desktop: &Shared<Desktop>) {
    for (rank, place) in all().into_iter().enumerate() {
        let live = desktop.with(|d| d.live.contains(&place.screen.id));
        for name in [bar(rank), dock(rank)] {
            capture_behind_window(name, live);
        }
    }
}
