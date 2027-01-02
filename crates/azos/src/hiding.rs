//! The Dock that hides, and comes back when the pointer goes to its edge of the screen. Off until the user asks for it.

use std::sync::atomic::{AtomicBool, Ordering};

use veka::prelude::*;

use crate::desktop::{Behind, Desktop, Under};
use crate::{place, system};

#[derive(Default)]
pub struct Kept {
    pub on: bool,
    /// The Dock that the pointer has called.
    near: Option<usize>,
    /// What was there when a Dock came, and on which screen.
    pub behind: Option<(usize, Option<Behind>)>,
}

const HIDES: &str = "dock_hides";

/// For every thread.
static ON: AtomicBool = AtomicBool::new(false);

/// Whether the Dock hides.
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Before the windows take their places.
pub fn start(desktop: &Shared<Desktop>) {
    set(desktop, UserDefaults::standard().get(HIDES).unwrap_or(false));
}

/// For the next times too.
pub fn ask(desktop: &Shared<Desktop>, on: bool) {
    UserDefaults::standard().set(HIDES, &on);
    set(desktop, on);
    place::update(&screens());
}

fn set(desktop: &Shared<Desktop>, on: bool) {
    ON.store(on, Ordering::Relaxed);
    desktop.update(|d| d.hiding.on = on);
    if on {
        system::watch_edge();
    }
}

/// The pointer calls the Dock of a screen, or leaves it.
pub fn near(desktop: &Shared<Desktop>, near: Option<usize>) {
    if desktop.with(|d| d.hiding.near) == near {
        return;
    }
    // Before it comes: later, it would be on it.
    let comes = near
        .filter(|rank| desktop.with(|d| !d.dock_out(*rank) && matches!(d.under(*rank), Under::Picture(_))));
    let behind = comes.map(|rank| (rank, system::behind_panel(rank)));
    desktop.update(|d| {
        d.hiding.near = near;
        if behind.is_some() {
            d.hiding.behind = behind;
        }
    });
}

impl Desktop {
    /// Whether the Dock of a screen is there: what it has opened keeps it.
    pub fn dock_out(&self, rank: usize) -> bool {
        !self.hiding.on
            || self.hiding.near == Some(rank)
            || self.open.is_some_and(|(_, on)| on == rank)
            || self.preview.as_ref().is_some_and(|p| p.icon.rank == rank)
    }

    /// What the matter of the Dock bends: the windows go under the one that hides.
    pub fn under_dock(&self, rank: usize) -> Under {
        match (self.under(rank), &self.hiding.behind) {
            (Under::Picture(_), Some((on, Some(behind)))) if self.hiding.on && *on == rank => {
                Under::Picture(Some(behind.clone()))
            }
            (under, _) => under,
        }
    }
}
