//! AzOS: the bar, the Dock and the launcher, over the desktop of Windows.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod desktop;
#[cfg_attr(windows, path = "system.rs")]
#[cfg_attr(not(windows), path = "sample.rs")]
mod system;
mod theme;
mod views;

use veka::prelude::*;

use desktop::Desktop;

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

fn main() {
    let desktop = Shared::new(Desktop::default());
    let (bar, dock, launcher) = (desktop.clone(), desktop.clone(), desktop.clone());
    let started = desktop.clone();
    let width = screens()
        .iter()
        .find(|s| s.primary)
        .map_or(1280.0, |s| s.frame.width());

    let result = App::new()
        .app_id("AzOS")
        // The launcher is a grid of apps: each one is a button.
        .design_allow(["VG-MODERN-04"])
        .activation_policy(ActivationPolicy::Accessory)
        .window_with(
            shell("bar", "AzOS bar", Size::new(width, theme::BAR)).activates(false),
            move || {
                let started = started.clone();
                views::bar(bar.clone()).on_appear(move || system::start(&started))
            },
        )
        .window_with(
            shell("dock", "AzOS Dock", Size::new(width, theme::DOCK)).activates(false),
            move || views::dock(dock.clone()).on_appear(|| system::place(&screens())),
        )
        .window_with(
            shell("launcher", "AzOS launcher", theme::LAUNCHER).visible(false),
            move || views::launcher(launcher.clone()),
        )
        .on_screens_change(system::place)
        .run();
    system::stop();
    if let Err(e) = result {
        eprintln!("AzOS: {e}");
        std::process::exit(1);
    }
}
