//! The place of each window: a bar and a Dock on each screen, and the panels on the one that asks for them.
//!
//! A screen is known here by its rank, the main one first.

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard};

use azos_core::edge::Edge;
use veka::prelude::*;
use veka::ui::window::{capture_behind_window, dismiss_window_id};

use crate::desktop::{Desktop, on_main, show};
use crate::{preview, system, theme};

/// Each window is declared at launch: the screens after these stay as they are.
pub const MOST: usize = 8;

#[derive(Clone, PartialEq)]
pub struct Place {
    pub screen: Screen,
    /// What the bar and the Dock leave.
    pub free: Rect,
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

/// Puts the bars and the Docks where the screens are now. The ones of a new screen open, the ones of a screen that
/// left close.
pub fn update(screens: &[Screen]) {
    thread_local!(static OPEN: Cell<usize> = const { Cell::new(1) });
    let screens = &screens[..screens.len().min(MOST)];
    // None for a moment, when the only one is replaced.
    if screens.is_empty() {
        return;
    }
    let before = OPEN.replace(screens.len());
    for name in (screens.len()..before).flat_map(|rank| [bar(rank), dock(rank)]) {
        system::release(&name);
        dismiss_window_id(name);
    }
    for name in (before..screens.len()).flat_map(|rank| [bar(rank), dock(rank)]) {
        show_window(name);
    }
    let now = screens.iter().enumerate().map(|(rank, screen)| {
        let top = system::put(screen, &bar(rank), Edge::Top, theme::BAR);
        let bottom = system::put(screen, &dock(rank), Edge::Bottom, theme::DOCK);
        let (x, width) = (screen.frame.x(), screen.frame.width());
        Place {
            screen: screen.clone(),
            free: Rect::new(x, top.max_y(), width, bottom.y() - top.max_y()),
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
