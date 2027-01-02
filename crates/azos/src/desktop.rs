//! What the views show, and what they can ask for.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use azos_core::apps::{self, App, Icon};
use azos_core::buttons::Buttons;
use azos_core::clock::Clock;
use azos_core::dock::{self, Click, Item};
use azos_core::media::Media;
use azos_core::status::Status;
use azos_core::windows::WindowList;
use veka::prelude::*;
use veka::ui::run_on_main_thread;

use crate::{
    alarms, buttons, calculator, capture, files, hiding, music, notes, notices, overview, paint, photos,
    place, preview, settings, system, tasks, terminal, theme, videos,
};

#[derive(Default)]
pub struct Desktop {
    pub windows: WindowList,
    pub apps: Vec<App>,
    /// By the identity of an app, or the path of a program.
    icons: HashMap<String, ImageData>,
    pub status: Option<Status>,
    pub clock: Clock,
    /// What an app plays, and its cover.
    pub media: Option<(Media, Option<ImageData>)>,
    pub notices: notices::Kept,
    /// The panel that is open, and on which screen.
    pub open: Option<(Panel, usize)>,
    /// The apps the user pinned; `None` until the first change.
    pub pins: Option<Vec<String>>,
    /// Whether the taskbar of Windows stays on screen; `None` when AzOS cannot hide it.
    pub taskbar: Option<bool>,
    /// Whether the Windows key alone opens the start panel.
    pub win_key: bool,
    /// Whether AzOS covers the buttons of the other apps with its own, and what each of them shows.
    pub covers: bool,
    /// Whether they go on the left, with the title in the middle.
    pub left: bool,
    pub buttons: [Option<Buttons>; buttons::MOST],
    /// What is behind the bar and the Dock, by the identity of the screen.
    pub wallpapers: HashMap<String, Behind>,
    /// The screens whose wallpaper another program draws: Veka captures it.
    pub live: HashSet<String>,
    /// What was on screen when the panel opened.
    pub screen: Option<Behind>,
    pub preview: Option<preview::Shown>,
    pub hiding: hiding::Kept,
    pub settings: settings::Kept,
    /// A new version of AzOS waits for a restart.
    pub update: bool,
}

/// A picture, and where it lies on the screen, in points.
pub type Behind = (ImageData, Rect);

/// What the matter of a window bends.
pub enum Under {
    Picture(Option<Behind>),
    /// What is there, captured by Veka.
    Live,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Panel {
    Start,
    Quick,
    Calendar,
    /// All the open windows.
    Overview,
}

impl Panel {
    pub fn window(self) -> &'static str {
        match self {
            Panel::Start => "start",
            Panel::Quick => "quick",
            Panel::Calendar => "calendar",
            Panel::Overview => overview::WINDOW,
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

    pub fn under(&self, rank: usize) -> Under {
        let Some(screen) = screens().into_iter().nth(rank) else {
            return Under::Picture(None);
        };
        if self.live.contains(&screen.id) {
            return Under::Live;
        }
        Under::Picture(self.wallpapers.get(&screen.id).cloned())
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

/// Brings an app in front, or starts it.
pub fn go_to(desktop: &Shared<Desktop>, app: &str) {
    let items = desktop.with(Desktop::dock);
    let item = items.iter().find(|i| i.app.as_deref() == Some(app));
    match item.and_then(|i| i.windows.first()) {
        Some(window) => system::click(Click::Activate(*window)),
        None if app.is_empty() => {}
        None => click(desktop, Click::Launch(app.into())),
    }
}

/// Does what a click on an app asks.
pub fn click(desktop: &Shared<Desktop>, click: Click) {
    match click {
        Click::Launch(app) if app == apps::SETTINGS => settings::open(desktop),
        Click::Launch(app) if app == apps::FILES => files::open(),
        Click::Launch(app) if app == apps::TASKS => tasks::open(),
        Click::Launch(app) if app == apps::PHOTOS => photos::open(),
        Click::Launch(app) if app == apps::MUSIC => music::open(),
        Click::Launch(app) if app == apps::VIDEOS => videos::open(),
        Click::Launch(app) if app == apps::PAINT => paint::open(),
        Click::Launch(app) if app == apps::TERMINAL => terminal::open(),
        Click::Launch(app) if app == apps::NOTES => notes::open(),
        Click::Launch(app) if app == apps::CALCULATOR => calculator::open(),
        Click::Launch(app) if app == apps::CLOCK => alarms::open(),
        Click::Launch(app) if app == apps::SCREENSHOT => capture::open(),
        click => system::click(click),
    }
}

/// Opens a panel on a screen, or closes the one that is open: there is one at a time.
pub fn show(desktop: &Shared<Desktop>, panel: Option<(Panel, usize)>) {
    let before = desktop.with(|d| d.open);
    if before == panel {
        return;
    }
    if panel.is_some() {
        preview::close(desktop);
    }
    if let Some((before, _)) = before {
        hide_window(before.window());
        system::keep_live(&[]);
    }
    let screen = panel.and_then(|(panel, rank)| match (panel, desktop.with(|d| d.under(rank))) {
        (Panel::Overview, Under::Picture(wallpaper)) => wallpaper,
        // Blurred: it shows the windows that are laid over it.
        (Panel::Overview, Under::Live) => system::blurred(rank),
        _ => system::behind_panel(rank),
    });
    desktop.update(|d| {
        // It comes with the panel, over the same picture.
        if let Some((_, rank)) = panel.filter(|(_, rank)| !d.dock_out(*rank)) {
            d.hiding.behind = Some((rank, screen.clone()));
        }
        d.open = panel;
        d.notices
            .look(panel.is_some_and(|(panel, _)| panel == Panel::Calendar));
        if panel.is_some() {
            d.screen = screen;
        }
    });
    if let Some((panel, rank)) = panel {
        if let Some(place) = place::of(rank) {
            let frame = match panel {
                Panel::Start => theme::start_frame(place.free),
                Panel::Overview => place.free,
                Panel::Quick => theme::corner_frame(place.free, quick_size(desktop)),
                Panel::Calendar => theme::corner_frame(place.free, notices::size(desktop)),
            };
            set_window_frame_on(panel.window(), &place.screen, frame);
        }
        show_window(panel.window());
        system::close_outside(before.map(|(before, _)| before).filter(|before| *before != panel));
    }
}

fn quick_size(desktop: &Shared<Desktop>) -> Size {
    desktop.with(|d| theme::quick(d.update, d.media.is_some()))
}

/// An app plays something else, or nothing any more.
pub fn play(desktop: &Shared<Desktop>, mut media: Option<Media>) {
    let before = quick_size(desktop);
    let cover = media.as_mut().and_then(|m| m.cover.take()).and_then(image);
    desktop.update(|d| d.media = media.map(|m| (m, cover)));
    let size = quick_size(desktop);
    if size != before {
        resize(desktop, Panel::Quick, size);
    }
}

/// A panel of the corner makes room for what comes, if it is open.
pub fn resize(desktop: &Shared<Desktop>, panel: Panel, size: Size) {
    if let Some((_, rank)) = desktop.with(|d| d.open).filter(|(open, _)| *open == panel)
        && let Some(place) = place::of(rank)
    {
        let frame = theme::corner_frame(place.free, size);
        set_window_frame_on(panel.window(), &place.screen, frame);
    }
}

/// Opens this panel on this screen, or closes it if it is open there.
pub fn toggle(desktop: &Shared<Desktop>, panel: Panel, rank: usize) {
    let (open, wanted) = (desktop.with(|d| d.open), Some((panel, rank)));
    show(desktop, wanted.filter(|_| open != wanted));
}
