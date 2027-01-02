//! AzOS: the bar, the Dock and their panels, over the desktop of Windows.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alarms;
mod buttons;
mod calculator;
mod calendar;
mod capture;
mod desktop;
mod files;
mod hiding;
mod music;
mod notes;
mod notices;
mod overview;
mod paint;
mod photos;
mod pictures;
mod place;
mod preview;
mod settings;
#[cfg_attr(windows, path = "system.rs")]
#[cfg_attr(not(windows), path = "sample.rs")]
mod system;
mod tasks;
mod terminal;
mod theme;
mod videos;
mod views;

use veka::prelude::*;

use desktop::{Desktop, Panel};

/// Until they have their place.
const BAR: f32 = 32.0;
const DOCK: f32 = 88.0;

/// A window of the shell: over the apps, and in no list of windows.
fn shell(id: &str, title: &str, size: Size) -> Window {
    Window::new(title)
        .id(id)
        .size(size)
        .min_size(Size::new(1.0, 1.0))
        .resizable(false)
        .chrome(Chrome::transparent())
        .level(WindowLevel::Floating)
        .in_task_switcher(false)
}

/// Declares the bar and the Dock of a screen other than the main one. They open when it is there.
fn on_screen(app: App, desktop: &Shared<Desktop>, rank: usize) -> App {
    let (bar, dock) = (desktop.clone(), desktop.clone());
    let window = |id: String, what: &str, height| {
        let title = format!("AzOS {what} {}", rank + 1);
        shell(&id, &title, Size::new(1280.0, height)).activates(false)
    };
    app.window_group(
        place::bar(rank),
        window(place::bar(rank), "bar", BAR),
        move || views::bar(bar.clone(), rank).on_appear(|| place::update(&screens())),
    )
    .window_group(
        place::dock(rank),
        window(place::dock(rank), "Dock", DOCK),
        move || views::dock(dock.clone(), rank).on_appear(|| place::update(&screens())),
    )
}

const ID: &str = "AzOS";

fn main() {
    // Before the windows, which depend on the saved style.
    veka::ui::set_app_id(ID);
    let look = theme::look();
    let desktop = Shared::new(Desktop::default());
    let (bar, dock, started) = (desktop.clone(), desktop.clone(), desktop.clone());
    let (start, quick, previews) = (desktop.clone(), desktop.clone(), desktop.clone());
    let (all, month) = (desktop.clone(), desktop.clone());
    let others = desktop;
    hiding::start(&others);
    let app = App::new();
    let width = screens()
        .iter()
        .find(|s| s.primary)
        .map_or(1280.0, |s| s.frame.width());
    // From the launch: the way Veka draws depends on it.
    let live = screens().iter().any(system::is_live);

    let app = settings::declare(buttons::declare(app, &others), &others);
    let app = notes::declare(photos::declare(tasks::declare(files::declare(app))));
    let app = videos::declare(app);
    let app = calculator::declare(music::declare(paint::declare(terminal::declare(app))))
        .app_id(ID)
        // The start panel is a grid of apps: each one is a button.
        .design_allow(["VG-MODERN-04"])
        .activation_policy(ActivationPolicy::Accessory)
        .window_with(
            shell("bar", "AzOS bar", Size::new(width, BAR))
                .activates(false)
                .visible(look.bar.is_some())
                .capture_behind(live),
            move || views::bar(bar.clone(), 0).on_appear(|| place::update(&screens())),
        )
        .window_with(
            shell("dock", "AzOS Dock", Size::new(width, look.dock + look.above))
                .activates(false)
                .capture_behind(live),
            move || {
                let started = started.clone();
                views::dock(dock.clone(), 0).on_appear(move || {
                    place::update(&screens());
                    system::start(&started);
                    buttons::start(&started);
                    settings::start(&started);
                    files::start(&started);
                    tasks::start(&started);
                    photos::start(&started);
                    music::start(&started);
                    videos::start(&started);
                    paint::start(&started);
                    terminal::start(&started);
                    notes::start(&started);
                    calculator::start(&started);
                    capture::start(&started);
                    alarms::start(&started);
                })
            },
        )
        .window_with(
            shell(Panel::Start.window(), "AzOS start", look.start).visible(false),
            move || views::start(start.clone()),
        )
        .window_with(
            shell(Panel::Quick.window(), "AzOS quick settings", theme::QUICK).visible(false),
            move || views::quick(quick.clone()),
        )
        .window_with(
            shell(Panel::Calendar.window(), "AzOS calendar", theme::CALENDAR).visible(false),
            move || calendar::view(month.clone()),
        )
        .window_with(
            shell(overview::WINDOW, "AzOS windows", theme::QUICK).visible(false),
            move || overview::view(all.clone()),
        )
        .window_with(
            shell(preview::WINDOW, "AzOS previews", theme::PREVIEW)
                .activates(false)
                .visible(false),
            move || views::previews(previews.clone()),
        )
        .on_screens_change(place::update);
    // After the bar and the Dock: the first window counts more than the others.
    let result = (1..place::MOST)
        .fold(
            capture::declare(alarms::declare(app, shell), shell),
            |app, rank| on_screen(app, &others, rank),
        )
        .run();
    system::stop();
    if let Err(e) = result {
        eprintln!("AzOS: {e}");
        std::process::exit(1);
    }
    std::process::exit(system::code());
}
