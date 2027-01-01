//! What the views show, and what they can ask for.

use std::cell::RefCell;
use std::collections::HashMap;

use azos_core::apps::{App, Icon};
use azos_core::clock::Clock;
use azos_core::dock::{self, Item};
use azos_core::status::Status;
use azos_core::windows::{WindowId, WindowList};
use veka::prelude::*;
use veka::ui::run_on_main_thread;

use crate::{preview, system};

#[derive(Default)]
pub struct Desktop {
    pub windows: WindowList,
    pub apps: Vec<App>,
    /// By the identity of an app, or the path of a program.
    icons: HashMap<String, ImageData>,
    pub status: Option<Status>,
    pub clock: Clock,
    /// The panel on screen.
    pub open: Option<Panel>,
    /// The apps the user pinned; `None` until the first change.
    pub pins: Option<Vec<String>>,
    /// Whether the taskbar of Windows stays on screen; `None` when AzOS cannot hide it.
    pub taskbar: Option<bool>,
    /// Whether the Windows key alone opens the start panel.
    pub win_key: bool,
    /// What is behind the bar and the Dock.
    pub wallpaper: Option<Behind>,
    /// What was on screen when the panel opened.
    pub screen: Option<Behind>,
    pub preview: Option<preview::Shown>,
    /// Small pictures of the windows, for the previews.
    pub pictures: HashMap<WindowId, ImageData>,
}

/// A picture, and where it lies on the screen, in points.
pub type Behind = (ImageData, Rect);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Panel {
    Start,
    Quick,
}

impl Panel {
    pub fn window(self) -> &'static str {
        match self {
            Panel::Start => "start",
            Panel::Quick => "quick",
        }
    }
}

impl Desktop {
    pub fn dock(&self) -> Vec<Item> {
        dock::items(&self.windows, &self.apps, &self.pins())
    }

    pub fn pins(&self) -> Vec<String> {
        self.pins.clone().unwrap_or_else(|| dock::first_pins(&self.apps))
    }

    pub fn add_icon(&mut self, of: String, icon: Icon) {
        if let Some(image) = image(icon) {
            self.icons.insert(of, image);
        }
    }

    pub fn icon(&self, app: Option<&str>, program: Option<&str>) -> Option<ImageData> {
        [app, program]
            .into_iter()
            .flatten()
            .find_map(|of| self.icons.get(of))
            .cloned()
    }
}

thread_local! {
    /// For what comes from another thread.
    static DESKTOP: RefCell<Option<Shared<Desktop>>> = const { RefCell::new(None) };
}

/// The desktop that [`on_main`] finds.
pub fn keep(desktop: &Shared<Desktop>) {
    DESKTOP.set(Some(desktop.clone()));
}

/// From any thread, does this on the one of the interface.
pub fn on_main(action: impl FnOnce(&Shared<Desktop>) + Send + 'static) {
    run_on_main_thread(move || {
        if let Some(desktop) = DESKTOP.with_borrow(Clone::clone) {
            action(&desktop);
        }
    });
}

pub fn image(icon: Icon) -> Option<ImageData> {
    ImageData::from_rgba(icon.width, icon.height, icon.rgba).ok()
}

const PINS: &str = "pins";

/// The apps pinned last time. Their identities hold no line break.
pub fn saved_pins() -> Option<Vec<String>> {
    let saved = UserDefaults::standard().get::<String>(PINS)?;
    Some(saved.lines().map(String::from).collect())
}

pub fn pin(desktop: &Shared<Desktop>, app: &str, on: bool) {
    let mut pins = desktop.with(Desktop::pins);
    pins.retain(|p| p != app);
    if on {
        pins.push(app.into());
    }
    UserDefaults::standard().set(PINS, &pins.join("\n"));
    desktop.update(|d| d.pins = Some(pins));
}

const TASKBAR: &str = "taskbar";

pub fn saved_taskbar() -> bool {
    UserDefaults::standard().get(TASKBAR).unwrap_or(false)
}

pub fn show_taskbar(desktop: &Shared<Desktop>, shown: bool) {
    UserDefaults::standard().set(TASKBAR, &shown);
    desktop.update(|d| d.taskbar = Some(shown));
    system::replace_taskbar(!shown);
}

const WIN_KEY: &str = "win_key";

pub fn saved_win_key() -> bool {
    UserDefaults::standard().get(WIN_KEY).unwrap_or(true)
}

pub fn use_win_key(desktop: &Shared<Desktop>, on: bool) {
    UserDefaults::standard().set(WIN_KEY, &on);
    desktop.update(|d| d.win_key = on);
    system::use_win_key(on);
}

/// Opens a panel, or closes the one on screen: there is one at a time.
pub fn show(desktop: &Shared<Desktop>, panel: Option<Panel>) {
    let before = desktop.with(|d| d.open);
    if before == panel {
        return;
    }
    if panel.is_some() {
        preview::close(desktop);
    }
    if let Some(before) = before {
        hide_window(before.window());
    }
    let screen = panel.and_then(|_| system::behind_panel());
    desktop.update(|d| {
        d.open = panel;
        if panel.is_some() {
            d.screen = screen;
        }
    });
    if let Some(panel) = panel {
        show_window(panel.window());
        system::close_outside();
    }
}

/// Opens this panel, or closes it if it is open.
pub fn toggle(desktop: &Shared<Desktop>, panel: Panel) {
    let open = desktop.with(|d| d.open);
    show(desktop, (open != Some(panel)).then_some(panel));
}
