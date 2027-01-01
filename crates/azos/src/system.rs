//! Ties the views to Windows.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use azos_core::dock::Click;
use azos_core::edge::{Area, Edge};
use azos_core::windows::{WindowChange, WindowId};
use azos_windows::edge::Reserved;
use azos_windows::rescue::Patient;
use azos_windows::shortcuts::Shortcuts;
use azos_windows::{apps, clock, status, windows};
use raw_window_handle::RawWindowHandle;
use veka::prelude::*;
use veka::ui::run_on_main_thread;

use crate::desktop::{Desktop, show_launcher};
use crate::theme;

const ICON: u32 = 128;

/// What stops with AzOS. On the main thread.
#[derive(Default)]
struct Running {
    bar: Option<Reserved>,
    dock: Option<Reserved>,
    _windows: Option<windows::Watcher>,
    _status: Option<status::Watcher>,
    _shortcuts: Option<Shortcuts>,
}

thread_local! {
    static RUNNING: RefCell<Running> = RefCell::default();
}

/// AzOS is on screen: follows Windows from now on.
pub fn start(desktop: &Shared<Desktop>) {
    if let Some(patient) = Patient::from_env() {
        let _ = patient.ready();
        let patient = std::sync::Arc::new(patient);
        thread::spawn(move || {
            loop {
                // From the main thread: when it is frozen, the rescue program must know.
                let patient = patient.clone();
                run_on_main_thread(move || {
                    let _ = patient.beat();
                });
                thread::sleep(Duration::from_secs(2));
            }
        });
    }

    let (programs, wanted) = mpsc::channel::<String>();
    let remote = desktop.remote();
    let windows = windows::Watcher::new(move |change| {
        if let WindowChange::Opened(w) | WindowChange::Changed(w) = &change
            && let Some(program) = &w.program
        {
            let _ = programs.send(program.clone());
        }
        // Read again rather than replay the change: the two cannot drift apart.
        if let Ok(now) = windows::snapshot() {
            remote.update(move |d| {
                d.windows.update(now);
            });
        }
    });
    let remote = desktop.remote();
    let status = status::Watcher::new(move |now| remote.update(move |d| d.status = Some(now)));
    let shortcuts = shortcut(desktop);
    RUNNING.with_borrow_mut(|r| {
        r._windows = told("the windows", windows);
        r._status = told("the status", status);
        r._shortcuts = shortcuts;
    });

    let remote = desktop.remote();
    thread::spawn(move || read_apps(&remote, &wanted));

    let remote = desktop.remote();
    thread::spawn(move || {
        let (mut time, mut covered) = (None, false);
        loop {
            let now = clock::now();
            if time != Some(now) {
                time = Some(now);
                remote.update(move |d| d.clock = now);
            }
            // A video or a game takes the whole screen: the bar and the Dock leave it.
            if covered != windows::fullscreen() {
                covered = !covered;
                run_on_main_thread(move || {
                    for name in ["bar", "dock"] {
                        if covered {
                            hide_window(name);
                        } else {
                            show_window(name);
                        }
                    }
                });
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
}

fn told<T>(what: &str, result: Result<T, impl std::fmt::Display>) -> Option<T> {
    result
        .map_err(|e| eprintln!("AzOS: no answer from {what}: {e}"))
        .ok()
}

/// Ctrl+Alt+Space opens and closes the launcher.
fn shortcut(desktop: &Shared<Desktop>) -> Option<Shortcuts> {
    let keys = "Ctrl+Alt+Space".parse().expect("a valid shortcut");
    // The value stays on the main thread; its remote finds it there.
    thread_local!(static DESKTOP: RefCell<Option<Shared<Desktop>>> = const { RefCell::new(None) });
    DESKTOP.set(Some(desktop.clone()));
    let held = Shortcuts::new(vec![keys], |_| {
        run_on_main_thread(|| {
            if let Some(desktop) = DESKTOP.with_borrow(Clone::clone) {
                let open = desktop.with(|d| d.launcher);
                show_launcher(&desktop, !open);
            }
        });
    });
    let (held, given) = told("the shortcuts", held)?;
    if given.iter().any(Result::is_err) {
        eprintln!("AzOS: another app already has Ctrl+Alt+Space");
    }
    Some(held)
}

/// The installed apps, then their icons, those of the open windows first.
fn read_apps(desktop: &veka::ui::SharedRemote<Desktop>, wanted: &mpsc::Receiver<String>) {
    let installed = apps::installed().unwrap_or_default();
    let ids: Vec<String> = installed.iter().map(|a| a.id.clone()).collect();
    desktop.update(move |d| d.apps = installed);
    let mut known = HashSet::new();
    let mut program = |path: String| {
        if known.insert(path.clone())
            && let Ok(icon) = apps::program_icon(&path, ICON)
        {
            desktop.update(move |d| d.add_icon(path, icon));
        }
    };
    for id in ids {
        wanted.try_iter().for_each(&mut program);
        if let Ok(icon) = apps::app_icon(&id, ICON) {
            desktop.update(move |d| d.add_icon(id, icon));
        }
    }
    wanted.iter().for_each(program);
}

/// The bar at the top and the Dock at the bottom of the main screen, above the taskbar. Maximized windows
/// leave them their place.
pub fn place(screens: &[Screen]) {
    let Some(screen) = screens.iter().find(|s| s.primary) else {
        return;
    };
    set_window_frame_on("launcher", screen, theme::launcher_frame(screen.work_area));
    RUNNING.with_borrow_mut(|r| {
        put(screen, "bar", Edge::Top, theme::BAR, &mut r.bar);
        put(screen, "dock", Edge::Bottom, theme::DOCK, &mut r.dock);
    });
}

fn put(screen: &Screen, name: &str, edge: Edge, height: f32, reserved: &mut Option<Reserved>) {
    // The frames of Veka are in points of their own screen.
    let pixels = |points: f32| (points * screen.scale).round() as i32;
    let f = screen.frame;
    let whole = Area {
        left: pixels(f.x()),
        top: pixels(f.y()),
        right: pixels(f.max_x()),
        bottom: pixels(f.max_y()),
    };
    if reserved.is_none()
        && let Some(RawWindowHandle::Win32(handle)) = veka::window_handle(name)
    {
        *reserved = told("the edge of the screen", Reserved::new(handle.hwnd.get(), edge));
    }
    let area = match reserved {
        Some(reserved) => reserved.place(whole, pixels(height)),
        None => whole.strip(edge, pixels(height)),
    };
    let points = |pixels: i32| pixels as f32 / screen.scale;
    let frame = Rect::new(
        points(area.left),
        points(area.top),
        points(area.right - area.left),
        points(area.bottom - area.top),
    );
    set_window_frame_on(name, screen, frame);
}

/// Gives the edges of the screen back.
pub fn stop() {
    drop(RUNNING.take());
}

pub fn quit() {
    veka::ui::views::quit_app();
}

pub fn set_muted(muted: bool) {
    let _ = told("the volume", status::set_muted(muted));
}

pub fn click(click: Click) {
    // On this thread, which has just had the click: Windows lets only such an app bring a window in front.
    let _ = told(
        "the window",
        match click {
            Click::Activate(window) => windows::activate(window),
            Click::Minimize(window) => windows::minimize(window),
        },
    );
}

pub fn close(windows: &[WindowId]) {
    for window in windows {
        let _ = told("the window", windows::close(*window));
    }
}

pub fn launch(app: &str) {
    let app = app.to_string();
    // Some apps take seconds to answer.
    thread::spawn(move || told("the app", apps::launch(&app)));
}
