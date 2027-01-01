//! Ties the views to Windows.

use std::cell::RefCell;
use std::collections::HashSet;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::Duration;

use azos_core::dock::Click;
use azos_core::edge::{Area, Edge};
use azos_core::windows::{WindowChange, WindowId};
use azos_windows::behind::{self, Wallpaper};
use azos_windows::edge::Reserved;
use azos_windows::rescue::Patient;
use azos_windows::shortcuts::Shortcuts;
use azos_windows::winkey::{self, WinKey};
use azos_windows::{apps, clock, status, taskbar, windows};
use raw_window_handle::RawWindowHandle;
use veka::prelude::*;
use veka::ui::run_on_main_thread;

use crate::desktop::{
    Behind, Desktop, Panel, image, keep, on_main, saved_pins, saved_taskbar, saved_win_key, show, toggle,
};
use crate::{preview, theme};

const ICON: u32 = 128;

/// What stops with AzOS. On the main thread.
#[derive(Default)]
struct Running {
    bar: Option<Reserved>,
    dock: Option<Reserved>,
    _windows: Option<windows::Watcher>,
    _status: Option<status::Watcher>,
    _shortcuts: Option<Shortcuts>,
    win_key: Option<WinKey>,
}

thread_local! {
    static RUNNING: RefCell<Running> = RefCell::default();
}

/// Whether AzOS takes the place of the taskbar.
static REPLACES: AtomicBool = AtomicBool::new(false);

/// The main screen, for the threads.
static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);

/// AzOS is on screen: follows Windows from now on.
pub fn start(desktop: &Shared<Desktop>) {
    desktop.update(|d| d.pins = saved_pins());
    keep(desktop);
    if let Some(patient) = Patient::from_env() {
        // Only under the rescue program, which shows the taskbar again whatever happens to AzOS.
        desktop.update(|d| d.taskbar = Some(saved_taskbar()));
        replace_taskbar(!saved_taskbar());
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
    let shortcuts = shortcut();
    let uses_win_key = saved_win_key();
    desktop.update(|d| d.win_key = uses_win_key);
    use_win_key(uses_win_key);
    RUNNING.with_borrow_mut(|r| {
        r._windows = told("the windows", windows);
        r._status = told("the status", status);
        r._shortcuts = shortcuts;
    });

    let remote = desktop.remote();
    thread::spawn(move || read_apps(&remote, &wanted));

    let remote = desktop.remote();
    thread::spawn(move || follow_wallpaper(&remote));

    let remote = desktop.remote();
    thread::spawn(move || {
        let (mut time, mut covered) = (None, false);
        loop {
            // Explorer shows it again when it restarts.
            if REPLACES.load(Ordering::Relaxed) && taskbar::is_shown() {
                taskbar::show(false);
            }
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

/// Ctrl+Alt+Space and the Windows key open and close the start panel.
fn shortcut() -> Option<Shortcuts> {
    let keys = "Ctrl+Alt+Space".parse().expect("a valid shortcut");
    let held = Shortcuts::new(vec![keys, winkey::ALONE], |_| {
        on_main(|desktop| toggle(desktop, Panel::Start));
    });
    let (held, given) = told("the shortcuts", held)?;
    if given[0].is_err() {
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

/// Follows the wallpaper of the main screen.
fn follow_wallpaper(desktop: &veka::ui::SharedRemote<Desktop>) {
    let (mut shown, mut said) = (None, false);
    loop {
        let screen = SCREEN.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let read = Wallpaper::now().and_then(|now| {
            let wanted = screen.map(|s| (now, s));
            if wanted.is_none() || wanted == shown {
                return Ok(());
            }
            if let Some((wallpaper, screen)) = &wanted {
                let area = whole(screen);
                let size = ((area.right - area.left) as u32, (area.bottom - area.top) as u32);
                let (picture, frame) = (wallpaper.picture(size)?, screen.frame);
                desktop.update(move |d| d.wallpaper = image(picture).map(|i| (i, frame)));
            }
            shown = wanted;
            Ok(())
        });
        if !said && told("the wallpaper", read).is_none() {
            said = true;
        }
        thread::sleep(Duration::from_secs(2));
    }
}

/// What a panel is about to cover: the screen as it is now.
pub fn behind_panel() -> Option<Behind> {
    let screen = SCREEN.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    let picture = told("the screen", behind::screen(whole(&screen)))?;
    Some((image(picture)?, screen.frame))
}

/// Keeps the pictures of these windows up to date, until the next call.
pub fn follow_pictures(windows: Vec<WindowId>) {
    static TURN: AtomicU32 = AtomicU32::new(0);
    let this = TURN.fetch_add(1, Ordering::Relaxed) + 1;
    let scale = SCREEN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map_or(1.0, |s| s.scale);
    let side = |points: f32| (points * scale).round() as u32;
    let most = (side(theme::PREVIEW.width), side(theme::PREVIEW.height));
    if windows.is_empty() {
        return;
    }
    thread::spawn(move || {
        while TURN.load(Ordering::Relaxed) == this {
            for &window in &windows {
                // A minimized one keeps its last picture, or its icon.
                if let Ok(picture) = azos_windows::preview::picture(window, most) {
                    on_main(move |desktop| {
                        if let Some(picture) = image(picture) {
                            desktop.update(|d| d.pictures.insert(window, picture));
                        }
                    });
                }
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
}

/// A click in another app closes the panel.
pub fn close_outside() {
    static OPENED: AtomicU32 = AtomicU32::new(0);
    let this = OPENED.fetch_add(1, Ordering::Relaxed) + 1;
    thread::spawn(move || {
        let (mut ours, mut waits) = (false, 0);
        loop {
            thread::sleep(Duration::from_millis(150));
            let now = windows::ours_in_front();
            if ours && !now {
                break;
            }
            ours |= now;
            waits += 1;
            // Another panel has opened since, or Windows did not give the keyboard to this one.
            if OPENED.load(Ordering::Relaxed) != this || (!ours && waits > 20) {
                return;
            }
        }
        on_main(|desktop| show(desktop, None));
    });
}

/// Takes the Windows key pressed alone, or gives it back to the Start menu.
pub fn use_win_key(on: bool) {
    let key = on.then(WinKey::new).and_then(|key| told("the Windows key", key));
    RUNNING.with_borrow_mut(|r| r.win_key = key);
}

/// The Dock goes to the edge of the screen when the taskbar leaves it.
pub fn replace_taskbar(on: bool) {
    REPLACES.store(on, Ordering::Relaxed);
    taskbar::show(!on);
    place(&screens());
}

/// The bar at the top and the Dock at the bottom of the main screen, above the taskbar or in its place. Maximized
/// windows leave them their room.
pub fn place(screens: &[Screen]) {
    let Some(screen) = screens.iter().find(|s| s.primary) else {
        return;
    };
    *SCREEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(screen.clone());
    RUNNING.with_borrow_mut(|r| {
        let bar = put(screen, "bar", Edge::Top, theme::BAR, &mut r.bar);
        let dock = put(screen, "dock", Edge::Bottom, theme::DOCK, &mut r.dock);
        let free = Rect::new(
            screen.frame.x(),
            bar.max_y(),
            screen.frame.width(),
            dock.y() - bar.max_y(),
        );
        preview::set_free(free);
        set_window_frame_on(Panel::Start.window(), screen, theme::start_frame(free));
        set_window_frame_on(Panel::Quick.window(), screen, theme::quick_frame(free));
    });
}

/// The frames of Veka are in points of their own screen.
fn pixels(points: f32, screen: &Screen) -> i32 {
    (points * screen.scale).round() as i32
}

fn whole(screen: &Screen) -> Area {
    let f = screen.frame;
    Area {
        left: pixels(f.x(), screen),
        top: pixels(f.y(), screen),
        right: pixels(f.max_x(), screen),
        bottom: pixels(f.max_y(), screen),
    }
}

/// Gives the place of the window, in points.
fn put(screen: &Screen, name: &str, edge: Edge, height: f32, reserved: &mut Option<Reserved>) -> Rect {
    let height = pixels(height, screen);
    if reserved.is_none()
        && let Some(RawWindowHandle::Win32(handle)) = veka::window_handle(name)
    {
        *reserved = told("the edge of the screen", Reserved::new(handle.hwnd.get(), edge));
    }
    let area = match reserved {
        Some(reserved) if REPLACES.load(Ordering::Relaxed) => reserved.place_over(whole(screen), height),
        Some(reserved) => reserved.place(whole(screen), height),
        None => whole(screen).strip(edge, height),
    };
    let points = |pixels: i32| pixels as f32 / screen.scale;
    let frame = Rect::new(
        points(area.left),
        points(area.top),
        points(area.right - area.left),
        points(area.bottom - area.top),
    );
    set_window_frame_on(name, screen, frame);
    frame
}

/// Gives the edges of the screen back.
pub fn stop() {
    drop(RUNNING.take());
    if REPLACES.swap(false, Ordering::Relaxed) {
        taskbar::show(true);
    }
}

pub fn quit() {
    veka::ui::views::quit_app();
}

pub fn set_muted(muted: bool) {
    let _ = told("the volume", status::set_muted(muted));
}

pub fn set_volume(volume: u8) {
    let _ = told("the volume", status::set_volume(volume));
}

pub enum Power {
    Lock,
    Restart,
    Off,
}

pub fn power(action: Power) {
    let (program, arguments) = match action {
        Power::Lock => ("rundll32.exe", ["user32.dll,LockWorkStation"].as_slice()),
        Power::Restart => ("shutdown.exe", ["/r", "/t", "0"].as_slice()),
        Power::Off => ("shutdown.exe", ["/s", "/t", "0"].as_slice()),
    };
    // No console window.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(program);
    let started = command.args(arguments).creation_flags(CREATE_NO_WINDOW).spawn();
    let _ = told("Windows", started);
}

pub fn user() -> String {
    std::env::var("USERNAME").unwrap_or_default()
}

pub fn click(click: Click) {
    // On this thread, which has just had the click: Windows lets only such an app bring a window in front.
    let _ = told(
        "the window",
        match click {
            Click::Launch(app) => return launch(app),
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

fn launch(app: String) {
    // Some apps take seconds to answer.
    thread::spawn(move || told("the app", apps::launch(&app)));
}
