//! AzOS: the bar, the Dock and their panels, over the desktop of Windows.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod desktop;
mod place;
mod preview;
#[cfg_attr(windows, path = "system.rs")]
#[cfg_attr(not(windows), path = "sample.rs")]
mod system;
mod theme;
mod views;

use veka::prelude::*;

use desktop::{Desktop, Panel};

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
        window(place::bar(rank), "bar", theme::BAR),
        move || views::bar(bar.clone(), rank).on_appear(|| place::update(&screens())),
    )
    .window_group(
        place::dock(rank),
        window(place::dock(rank), "Dock", theme::DOCK),
        move || views::dock(dock.clone(), rank).on_appear(|| place::update(&screens())),
    )
}

fn main() {
    let desktop = Shared::new(Desktop::default());
    let (bar, dock, started) = (desktop.clone(), desktop.clone(), desktop.clone());
    let (start, quick, previews) = (desktop.clone(), desktop.clone(), desktop.clone());
    let others = desktop;
    let app = App::new();
    let width = screens()
        .iter()
        .find(|s| s.primary)
        .map_or(1280.0, |s| s.frame.width());
    // From the launch: the way Veka draws depends on it.
    let live = screens().iter().any(system::is_live);

    let app = app
        .app_id("AzOS")
        // The start panel is a grid of apps: each one is a button.
        .design_allow(["VG-MODERN-04"])
        .activation_policy(ActivationPolicy::Accessory)
        .window_with(
            shell("bar", "AzOS bar", Size::new(width, theme::BAR))
                .activates(false)
                .capture_behind(live),
            move || {
                let started = started.clone();
                views::bar(bar.clone(), 0).on_appear(move || system::start(&started))
            },
        )
        .window_with(
            shell("dock", "AzOS Dock", Size::new(width, theme::DOCK)).activates(false),
            move || views::dock(dock.clone(), 0).on_appear(|| place::update(&screens())),
        )
        .window_with(
            shell(Panel::Start.window(), "AzOS start", theme::START).visible(false),
            move || views::start(start.clone()),
        )
        .window_with(
            shell(Panel::Quick.window(), "AzOS quick settings", theme::QUICK).visible(false),
            move || views::quick(quick.clone()),
        )
        .window_with(
            shell(preview::WINDOW, "AzOS previews", theme::PREVIEW)
                .activates(false)
                .visible(false),
            move || views::previews(previews.clone()),
        )
        .on_screens_change(place::update);
    let result = (1..place::MOST)
        .fold(app, |app, rank| on_screen(app, &others, rank))
        .run();
    system::stop();
    if let Err(e) = result {
        eprintln!("AzOS: {e}");
        std::process::exit(1);
    }
}
