//! Ties the views to Windows.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use std::path::{Path, PathBuf};

use azos_core::apps::{
    CALCULATOR, CLOCK, FILES, Icon, MUSIC, NOTES, PAINT, PHOTOS, SETTINGS, TASKS, TERMINAL, VIDEOS, with_ours,
};
use azos_core::dock::Click;
use azos_core::edge::{Area, Edge};
use azos_core::files::{Entry, Job};
use azos_core::hiding::{Band, Hiding};
use azos_core::media::Order;
use azos_core::music::{Ask as ToPlayer, Told};
use azos_core::notifications::Ask;
use azos_core::settings::Change;
use azos_core::tasks::Reading;
use azos_core::update;
use azos_core::windows::{Snapshot, WindowChange, WindowId};
use azos_windows::behind::{self, Wallpaper};
use azos_windows::buttons::Overlay;
use azos_windows::edge::{self, Reserved};
use azos_windows::preview::Preview;
use azos_windows::rescue::Patient;
use azos_windows::shortcuts::Shortcuts;
use azos_windows::video::Frames;
use azos_windows::winkey::{self, PrintKey, WinKey};
use azos_windows::{apps, clock, media, notifications, status, taskbar, windows};
use raw_window_handle::RawWindowHandle;
use veka::prelude::*;
use veka::ui::run_on_main_thread;
use veka::{HostFormat, LiveImage};

use crate::desktop::{
    Behind, Desktop, Panel, image, keep, on_main, play, saved_pins, saved_taskbar, saved_win_key, show,
    toggle,
};
use crate::place::{self, Place};
use crate::{
    alarms, calculator, capture, files, hiding, music, notes, notices, paint, photos, settings, tasks,
    terminal, videos,
};

const ICON: u32 = 128;

/// What stops with AzOS. On the main thread.
#[derive(Default)]
struct Running {
    /// By the name of the window.
    edges: HashMap<String, Reserved>,
    /// The screen that a video or a game takes, and the ranks of the bars that left.
    covered: Option<Area>,
    hidden: HashSet<usize>,
    /// The windows that the previews, or the view of all of them, show.
    live: HashMap<WindowId, Preview>,
    _windows: Option<windows::Watcher>,
    _status: Option<status::Watcher>,
    _shortcuts: Option<Shortcuts>,
    _print_key: Option<PrintKey>,
    win_key: Option<WinKey>,
    buttons: Option<Overlay>,
    notices: Option<mpsc::Sender<Ask>>,
}

thread_local! {
    static RUNNING: RefCell<Running> = RefCell::default();
}

/// Whether AzOS takes the place of the taskbar.
static REPLACES: AtomicBool = AtomicBool::new(false);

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

    // The rescue program installs it.
    if let Some(build) = update::build().filter(|_| desktop.with(|d| d.taskbar.is_some())) {
        let remote = desktop.remote();
        thread::spawn(move || follow_updates(&remote, build));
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
                d.windows.update(with_our_apps(now));
            });
        }
    });
    let remote = desktop.remote();
    let status = status::Watcher::new(move |now| remote.update(move |d| d.status = Some(now)));
    media::follow(|now| on_main(move |desktop| play(desktop, now)));
    let asks = notifications::follow(|now| on_main(move |desktop| notices::told(desktop, now)));
    RUNNING.with_borrow_mut(|r| r.notices = Some(asks));
    let shortcuts = shortcut();
    let uses_win_key = saved_win_key();
    desktop.update(|d| d.win_key = uses_win_key);
    use_win_key(uses_win_key);
    RUNNING.with_borrow_mut(|r| {
        r._windows = told("the windows", windows);
        r._status = told("the status", status);
        r._shortcuts = shortcuts;
        r._print_key = told("PrintScreen", PrintKey::new());
    });

    let remote = desktop.remote();
    thread::spawn(move || read_apps(&remote, &wanted));

    let remote = desktop.remote();
    thread::spawn(move || follow_wallpaper(&remote));

    let remote = desktop.remote();
    thread::spawn(move || {
        let (mut time, mut covered) = (None, None);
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
            // Windows counts its place again now and then.
            place::all().iter().for_each(|place| free_edge(&place.screen));
            // A video or a game takes the whole screen: the bar and the Dock leave it.
            // The one of the screenshots is ours, and stays a moment: of ours, only Videos counts.
            let counts = || FILLED.load(Ordering::Relaxed) || !windows::ours_in_front(&[]);
            let now = windows::fullscreen().filter(|_| counts());
            if covered != now {
                covered = now;
                run_on_main_thread(move || {
                    RUNNING.with_borrow_mut(|r| r.covered = now);
                    uncover();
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

/// Ctrl+Alt+Space and the Windows key open and close the start panel, Ctrl+Alt+W all the windows, and PrintScreen takes
/// the screen. Over an app run as administrator, PrintScreen stays with Windows, and Ctrl+PrintScreen does not.
fn shortcut() -> Option<Shortcuts> {
    const KEYS: [&str; 3] = ["Ctrl+Alt+Space", "Ctrl+Alt+W", "Ctrl+PrintScreen"];
    let [start, all, shot] = KEYS.map(|keys| keys.parse().expect("a valid shortcut"));
    let held = Shortcuts::new(vec![start, all, shot, winkey::PRINT, winkey::ALONE], |pressed| {
        let panel = match pressed {
            1 => Panel::Overview,
            2 | 3 => return capture::take(Duration::ZERO),
            _ => Panel::Start,
        };
        on_main(move |desktop| toggle(desktop, panel, pointed()));
    });
    let (held, given) = told("the shortcuts", held)?;
    for (keys, _) in KEYS.iter().zip(given).filter(|(_, given)| given.is_err()) {
        eprintln!("AzOS: another app already has {keys}");
    }
    Some(held)
}

/// The rank of the screen in use.
pub fn pointed() -> usize {
    let pointed = windows::pointed();
    let on = place::all()
        .iter()
        .position(|p| Some(whole(&p.screen)) == pointed);
    on.unwrap_or(0)
}

/// The installed apps, then their icons, those of the open windows first.
fn read_apps(desktop: &veka::ui::SharedRemote<Desktop>, wanted: &mpsc::Receiver<String>) {
    let installed = apps::installed().unwrap_or_default();
    let ids: Vec<String> = installed.iter().map(|a| a.id.clone()).collect();
    let program = std::env::current_exe()
        .ok()
        .map(|path| path.display().to_string());
    let installed = with_ours(installed, program);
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

/// Downloads each new version as it comes out.
fn follow_updates(desktop: &veka::ui::SharedRemote<Desktop>, build: u32) {
    let Ok(folder) = azos_windows::update::folder() else {
        return;
    };
    let releases = azos_windows::update::releases();
    loop {
        // Without a network, the next time will do.
        if let Ok(Some(_)) = azos_windows::update::prepare(&folder, &releases, build) {
            desktop.update(|d| d.update = true);
        }
        thread::sleep(Duration::from_secs(4 * 3600));
    }
}

/// Follows the wallpaper of each screen.
fn follow_wallpaper(desktop: &veka::ui::SharedRemote<Desktop>) {
    let (mut shown, mut live, mut said) = (HashMap::new(), HashSet::new(), false);
    loop {
        for Place { screen, .. } in place::all() {
            let (area, id) = (whole(&screen), screen.id.clone());
            let now = is_live(&screen);
            if live.contains(&id) != now {
                if now {
                    live.insert(id.clone());
                } else {
                    live.remove(&id);
                }
                let live = live.clone();
                on_main(move |desktop| {
                    desktop.update(|d| d.live = live);
                    place::capture(desktop);
                });
            }
            let read = Wallpaper::now(area).and_then(|wallpaper| {
                let wanted = (wallpaper, screen.clone());
                if shown.get(&id) == Some(&wanted) {
                    return Ok(());
                }
                let size = ((area.right - area.left) as u32, (area.bottom - area.top) as u32);
                let (picture, of) = (wanted.0.picture(size)?, id.clone());
                desktop.update(move |d| {
                    d.wallpapers
                        .extend(image(picture).map(|i| (of, (i, screen.frame))));
                });
                shown.insert(id, wanted);
                Ok(())
            });
            if !said && told("the wallpaper", read).is_none() {
                said = true;
            }
        }
        thread::sleep(Duration::from_secs(2));
    }
}

/// What a panel is about to cover: the screen as it is now.
pub fn behind_panel(rank: usize) -> Option<Behind> {
    let screen = place::of(rank)?.screen;
    let picture = told("the screen", behind::screen(whole(&screen)))?;
    Some((image(picture)?, screen.frame))
}

/// The same, as far as its colors go.
pub fn blurred(rank: usize) -> Option<Behind> {
    let screen = place::of(rank)?.screen;
    let picture = told("the screen", behind::colors(whole(&screen)))?;
    Some((image(picture)?, screen.frame))
}

/// The size of a window, for its shape.
pub fn size(window: WindowId) -> Option<(f32, f32)> {
    let (width, height) = windows::size(window)?;
    Some((width as f32, height as f32))
}

/// Shows a window, as it is now, in this part of a window of ours, which is on the screen `rank`.
pub fn show_live(ours: &'static str, window: WindowId, rank: usize, room: Rect) {
    // After the frame that is being drawn: the previews may open with it.
    run_on_main_thread(move || {
        let Some(RawWindowHandle::Win32(on)) = veka::window_handle(ours) else {
            return;
        };
        let scale = place::of(rank).map_or(1.0, |p| p.screen.scale);
        let side = |points: f32| (points * scale).round() as i32;
        let room = Area {
            left: side(room.x()),
            top: side(room.y()),
            right: side(room.max_x()),
            bottom: side(room.max_y()),
        };
        RUNNING.with_borrow_mut(|r| {
            if !r.live.contains_key(&window) {
                let live = told("the window", Preview::new(window, on.hwnd.get()));
                r.live.extend(live.map(|l| (window, l)));
            }
            if let Some(live) = r.live.get(&window) {
                let _ = told("the window", live.place(room));
            }
        });
    });
}

/// Stops showing the others.
pub fn keep_live(windows: &[WindowId]) {
    RUNNING.with_borrow_mut(|r| r.live.retain(|window, _| windows.contains(window)));
}

/// Whether another program draws the wallpaper of this screen.
pub fn is_live(screen: &Screen) -> bool {
    behind::is_live(whole(screen))
}

/// Keeps the windows of these names over the buttons of the other apps, once they are all open.
/// `left`: with them on the left where Windows draws the title bar.
pub fn cover_buttons(names: &[String], left: bool) {
    let handle = |name: &String| match veka::window_handle(name.as_str()) {
        Some(RawWindowHandle::Win32(handle)) => Some(handle.hwnd.get()),
        _ => None,
    };
    let Some(slots) = names.iter().map(handle).collect::<Option<Vec<_>>>() else {
        return;
    };
    RUNNING.with_borrow_mut(|r| {
        if r.buttons.is_none() {
            let overlay = Overlay::new(slots, left, |slot, buttons| {
                on_main(move |desktop| {
                    desktop.update(|d| {
                        if d.covers {
                            d.buttons[slot] = Some(buttons);
                        }
                    });
                });
            });
            r.buttons = told("the buttons of the windows", overlay);
        }
    });
}

pub fn uncover_buttons() {
    let overlay = RUNNING.with_borrow_mut(|r| r.buttons.take());
    drop(overlay);
}

pub fn minimize(window: WindowId) {
    let _ = told("the window", windows::minimize(window));
}

// A press on a title bar that AzOS draws, in order, each after Veka is done with what it holds.

pub fn press(window: WindowId) {
    run_on_main_thread(move || {
        let _ = told("the window", windows::press(window));
    });
}

pub fn drag(window: WindowId) {
    run_on_main_thread(move || {
        let _ = told("the window", windows::drag(window));
    });
}

pub fn let_go(window: WindowId) {
    run_on_main_thread(move || {
        let _ = told("the window", windows::let_go(window));
    });
}

pub fn menu(window: WindowId) {
    let _ = told("the window", windows::menu(window));
}

pub fn zoom(window: WindowId) {
    let _ = told("the window", windows::zoom(window));
}

/// A click in another app, or in one of AzOS, closes the panel that opens now. The one it replaces may
/// still be on screen: Veka hides and shows the windows a bit later.
pub fn close_outside(replaced: Option<Panel>) {
    let handle = |name| match veka::window_handle(name) {
        Some(RawWindowHandle::Win32(handle)) => Some(WindowId(handle.hwnd.get())),
        _ => None,
    };
    let ours = OUR_APPS.iter().map(|(window, _)| *window);
    let others: Vec<_> = ours
        .chain(replaced.map(Panel::window))
        .filter_map(handle)
        .collect();
    static OPENED: AtomicU32 = AtomicU32::new(0);
    let this = OPENED.fetch_add(1, Ordering::Relaxed) + 1;
    thread::spawn(move || {
        let (mut ours, mut waits) = (false, 0);
        loop {
            thread::sleep(Duration::from_millis(150));
            let now = windows::ours_in_front(&others);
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
        on_main(move |desktop| {
            // Between two panels, another app has the keyboard for a moment.
            if OPENED.load(Ordering::Relaxed) == this {
                show(desktop, None);
            }
        });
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
    place::update(&screens());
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

/// Keeps the edge of a screen for a window, above the taskbar or in its place: maximized windows leave it its room.
/// Gives this place, in points.
pub fn reserve(screen: &Screen, name: &str, edge: Edge, height: f32) -> Rect {
    let height = pixels(height, screen);
    let area = RUNNING.with_borrow_mut(|r| {
        if !r.edges.contains_key(name)
            && let Some(RawWindowHandle::Win32(handle)) = veka::window_handle(name)
        {
            let reserved = told("the edge of the screen", Reserved::new(handle.hwnd.get(), edge));
            r.edges.extend(reserved.map(|e| (name.to_string(), e)));
        }
        match r.edges.get_mut(name) {
            Some(edge) if REPLACES.load(Ordering::Relaxed) => edge.place_over(whole(screen), height),
            Some(edge) => edge.place(whole(screen), height),
            None => whole(screen).strip(edge, height),
        }
    });
    let points = |pixels: i32| pixels as f32 / screen.scale;
    Rect::new(
        points(area.left),
        points(area.top),
        points(area.right - area.left),
        points(area.bottom - area.top),
    )
}

/// The place of a Dock that hides, in points. Only a line is kept for it: Windows counts again what it leaves to the
/// others when the line goes, so once AzOS is closed.
pub fn along(screen: &Screen, name: &str, height: f32) -> Rect {
    let line = reserve(screen, name, Edge::Bottom, 1.0 / screen.scale);
    free_edge(screen);
    Rect::new(line.x(), line.max_y() - height, line.width(), height)
}

/// The maximized windows go down to the edge that the Dock leaves, and the hidden taskbar with it.
fn free_edge(screen: &Screen) {
    if hiding::on() && REPLACES.load(Ordering::Relaxed) {
        let _ = told("the edge of the screen", edge::free_bottom(whole(screen)));
    }
}

/// Follows the pointer as long as the Dock hides.
pub fn watch_edge() {
    static WATCHES: AtomicBool = AtomicBool::new(false);
    if WATCHES.swap(true, Ordering::Relaxed) {
        return;
    }
    thread::spawn(|| {
        let (mut hiding, start) = (Hiding::default(), Instant::now());
        while hiding::on() {
            thread::sleep(Duration::from_millis(50));
            let Some((at, pressed)) = windows::mouse() else {
                continue;
            };
            let bands: Vec<_> = place::all().iter().map(band).collect();
            if let Some(near) = hiding.point(at, pressed, &bands, start.elapsed()) {
                on_main(move |desktop| hiding::near(desktop, near));
            }
        }
        WATCHES.store(false, Ordering::Relaxed);
        on_main(|desktop| hiding::near(desktop, None));
    });
}

fn band(place: &Place) -> Band {
    let (screen, whole) = (&place.screen, whole(&place.screen));
    let bottom = pixels(place.dock.max_y(), screen);
    Band {
        place: Area {
            top: pixels(place.dock.y(), screen),
            bottom,
            ..whole
        },
        // Nothing stops the pointer over the taskbar.
        calls: if bottom == whole.bottom { 1 } else { 8 },
    }
}

/// Gives the edge of a window back, before it closes.
pub fn release(name: &str) {
    RUNNING.with_borrow_mut(|r| r.edges.remove(name));
}

/// The bar and the Dock leave the screen that a video or a game takes, and come back on the others.
pub fn uncover() {
    RUNNING.with_borrow_mut(|r| {
        let places = place::all();
        r.hidden.retain(|rank| *rank < places.len());
        for (rank, place) in places.iter().enumerate() {
            let names = place::windows(rank);
            if r.covered == Some(whole(&place.screen)) {
                if r.hidden.insert(rank) {
                    names.into_iter().for_each(hide_window);
                }
            } else if r.hidden.remove(&rank) {
                names.into_iter().for_each(show_window);
            }
        }
    });
}

/// The changes that Windows has not made yet: what was read before them is old.
static PENDING: AtomicU32 = AtomicU32::new(0);

/// The thread that reads and changes the settings of Windows, in order. `None` only reads them.
fn settings() -> &'static mpsc::Sender<Option<Change>> {
    static SETTINGS: OnceLock<mpsc::Sender<Option<Change>>> = OnceLock::new();
    SETTINGS.get_or_init(|| {
        let (ask, asked) = mpsc::channel();
        thread::spawn(move || follow_settings(&asked));
        ask
    })
}

/// Reads the settings of Windows, then follows them for as long as their window is open.
pub fn read_settings() {
    let _ = settings().send(None);
}

pub fn change(change: Change) {
    PENDING.fetch_add(1, Ordering::Relaxed);
    let _ = settings().send(Some(change));
}

fn follow_settings(asked: &mpsc::Receiver<Option<Change>>) {
    static OPEN: AtomicBool = AtomicBool::new(true);
    let mut next = asked.recv().ok();
    while let Some(change) = next {
        if let Some(change) = change {
            if let Err(e) = azos_windows::settings::apply(&change) {
                let why = e.message();
                on_main(move |desktop| settings::refuse(desktop, &change, why));
            }
            PENDING.fetch_sub(1, Ordering::Relaxed);
        }
        // A slider asks many at once.
        next = asked.try_recv().ok();
        if next.is_some() {
            continue;
        }
        let now = azos_windows::settings::read();
        on_main(move |desktop| {
            OPEN.store(veka::window_handle(settings::WINDOW).is_some(), Ordering::Relaxed);
            if PENDING.load(Ordering::Relaxed) == 0 {
                settings::show(desktop, now);
            }
        });
        // Another app may change them too.
        next = loop {
            match asked.recv_timeout(Duration::from_secs(3)) {
                Ok(asked) => break Some(asked),
                Err(mpsc::RecvTimeoutError::Timeout) if OPEN.load(Ordering::Relaxed) => break Some(None),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break None,
            }
        };
    }
}

/// The windows of the apps of AzOS, and what Windows would call these apps.
const OUR_APPS: [(&str, &str); 11] = [
    (settings::WINDOW, SETTINGS),
    (files::WINDOW, FILES),
    (tasks::WINDOW, TASKS),
    (photos::WINDOW, PHOTOS),
    (music::WINDOW, MUSIC),
    (videos::WINDOW, VIDEOS),
    (paint::WINDOW, PAINT),
    (terminal::WINDOW, TERMINAL),
    (notes::WINDOW, NOTES),
    (calculator::WINDOW, CALCULATOR),
    (alarms::WINDOW, CLOCK),
];

/// The apps of AzOS are windows of one program: each has its own place in the Dock.
fn with_our_apps(mut now: Snapshot) -> Snapshot {
    for (name, app) in OUR_APPS {
        let Some(RawWindowHandle::Win32(handle)) = veka::window_handle(name) else {
            continue;
        };
        for window in &mut now.windows {
            if window.id.0 == handle.hwnd.get() {
                window.app_id = Some(app.into());
            }
        }
    }
    now
}

// The files

pub use azos_windows::files::{copied as copied_files, places};
pub use azos_windows::settings::drives;

pub fn read_folder(path: &Path) -> Result<Vec<Entry>, String> {
    azos_windows::files::read(path).map_err(|e| azos_windows::files::why(&e))
}

/// What Windows says of an error.
pub use azos_windows::files::why;

pub fn file_picture(path: &Path) -> Option<Icon> {
    apps::file_picture(&path.display().to_string(), ICON).ok()
}

/// Does this on a thread of its own, and tells the window of the files when it fails.
fn for_files(action: impl FnOnce() -> Result<(), String> + Send + 'static) {
    thread::spawn(move || {
        let done = action();
        run_on_main_thread(move || files::done(done));
    });
}

pub fn open_file(path: PathBuf) {
    for_files(move || azos_windows::files::open(&path).map_err(|e| e.message()));
}

pub fn open_file_with(path: PathBuf) {
    // Closing the question without an answer is an error for Windows.
    thread::spawn(move || azos_windows::files::open_with(&path));
}

pub fn reveal(path: PathBuf) {
    for_files(move || azos_windows::files::reveal(&path).map_err(|e| e.to_string()));
}

/// What Windows calls a window of ours. Only the main thread knows.
pub fn owner(window: &str) -> Option<isize> {
    match veka::window_handle(window) {
        Some(RawWindowHandle::Win32(handle)) => Some(handle.hwnd.get()),
        _ => None,
    }
}

/// Does it for one of our windows, and tells how it ended.
pub fn work(job: Job, window: &'static str, done: fn(Result<(), String>)) {
    let owner = owner(window);
    thread::spawn(move || {
        let result = azos_windows::files::apply(&job, owner);
        let result = result.map(|_| ()).map_err(|e| e.message());
        run_on_main_thread(move || done(result));
    });
}

pub fn copy_files(paths: &[PathBuf], cut: bool, window: &str) {
    if let Some(owner) = owner(window) {
        let _ = told("the clipboard", azos_windows::files::copy(paths, cut, owner));
    }
}

pub fn forget_files() {
    if let Some(owner) = owner(files::WINDOW) {
        let _ = told("the clipboard", azos_windows::files::forget(owner));
    }
}

/// A picture, and its own size.
pub fn read_picture(path: &Path) -> Result<(Icon, (u32, u32)), String> {
    azos_windows::photos::read(path).map_err(|e| e.message())
}

// The screenshots

/// A screen as it is now, and its windows, the front one first.
pub fn still(screen: &Screen) -> Option<(Icon, Vec<Area>)> {
    told("the screen", azos_windows::capture::screen(whole(screen)))
}

/// Puts a picture on the clipboard, and in the folder where Windows keeps its own.
pub fn keep_still(picture: &Icon, owner: Option<isize>) -> Result<PathBuf, String> {
    let [_, _, _, _, pictures, ..] = places();
    let folder = pictures
        .ok_or("Windows has no Pictures folder")?
        .join("Screenshots");
    std::fs::create_dir_all(&folder).map_err(|e| why(&e))?;
    let name = azos_core::capture::name(&clock::now());
    let path = (1..)
        .map(|n| match n {
            1 => folder.join(format!("{name}.png")),
            n => folder.join(format!("{name} ({n}).png")),
        })
        .find(|path| !path.exists())
        .expect("there is always a next number");
    azos_windows::capture::save(picture, &path).map_err(|e| e.message())?;
    let png = std::fs::read(&path).map_err(|e| why(&e))?;
    let owner = owner.ok_or("Kept in Pictures, but not copied")?;
    azos_windows::capture::copy(picture, &png, owner)
        .map_err(|e| format!("Kept in Pictures, but not copied: {}", e.message()))?;
    Ok(path)
}

pub use azos_windows::clock::{now as clock, ring};

// The drawings

/// What the PNG of a picture holds.
pub fn png(picture: &Icon) -> Result<Vec<u8>, String> {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("azos-{}-{number}.png", std::process::id()));
    let saved = azos_windows::capture::save(picture, &path).map_err(|e| e.message());
    let png = saved.and_then(|()| std::fs::read(&path).map_err(|e| why(&e)));
    let _ = std::fs::remove_file(&path);
    png
}

/// Puts a picture on the clipboard.
pub fn copy_picture(picture: &Icon, owner: Option<isize>) -> Result<(), String> {
    let owner = owner.ok_or("its window has closed")?;
    azos_windows::capture::copy(picture, &png(picture)?, owner).map_err(|e| e.message())
}

// The music

pub use azos_windows::music::{player, song};

/// The pictures of a video, on the graphics card.
pub struct Film {
    live: LiveImage,
    pub size: (u32, u32),
}

impl Film {
    pub fn image(&self) -> ImageData {
        self.live.image()
    }

    /// Why the window cannot show them.
    pub fn error(&self) -> Option<String> {
        self.live.error()
    }
}

/// Our Videos fills the screen, or no longer.
static FILLED: AtomicBool = AtomicBool::new(false);

pub fn fill_screen(on: bool) {
    FILLED.store(on, Ordering::Relaxed);
}

/// Where the player of a video draws.
struct Canvas<F> {
    show: F,
    live: Option<LiveImage>,
}

impl<F: Fn(Result<Film, String>) + Send + 'static> azos_windows::video::Screen for Canvas<F> {
    fn sized(&mut self, textures: &[u64], size: (u32, u32)) {
        // SAFETY: shared textures of this size and format, as `azos_windows::video` makes them.
        let live = unsafe { LiveImage::from_native(textures, size.0, size.1, HostFormat::Bgra8Unorm) };
        match live {
            Ok(live) => {
                self.live = Some(live.clone());
                (self.show)(Ok(Film { live, size }));
            }
            Err(e) => (self.show)(Err(e.to_string())),
        }
    }

    fn drew(&mut self, texture: usize) {
        if let Some(live) = &self.live {
            live.show(texture);
        }
    }

    fn failed(&mut self, why: String) {
        (self.show)(Err(why));
    }
}

/// Plays videos for `window`, which is open. `show` gets the pictures of each size, and then they move by themselves.
pub fn video_player(
    window: &str,
    show: impl Fn(Result<Film, String>) + Send + 'static,
    tell: impl Fn(u64, Told) + Send + 'static,
) -> mpsc::Sender<ToPlayer> {
    let frames = Frames::new(veka::app::window_gpu(window), Canvas { show, live: None });
    azos_windows::music::video_player(frames, tell)
}

// The tasks

#[derive(Default)]
pub struct Reader(azos_windows::tasks::Reader);

impl Reader {
    pub fn read(&mut self) -> Result<Reading, String> {
        self.0.read().map_err(|e| e.to_string())
    }
}

pub use azos_windows::tasks::title as program_title;

pub fn end_processes(processes: Vec<(u32, i64)>) {
    thread::spawn(move || {
        let ends = processes
            .into_iter()
            .map(|(id, started)| azos_windows::tasks::end(id, started));
        // Each one, even after one that stays.
        let refused: Vec<_> = ends.filter_map(Result::err).collect();
        run_on_main_thread(move || tasks::ended(refused.into_iter().next().map_or(Ok(()), Err)));
    });
}

/// Opens a page of the Settings of Windows.
pub fn open_page(page: &'static str) {
    thread::spawn(move || told("the Settings of Windows", azos_windows::settings::open_page(page)));
}

/// What the user wants of the notifications.
pub fn ask_notices(ask: Ask) {
    RUNNING.with_borrow(|r| r.notices.as_ref().map(|notes| notes.send(ask)));
}

/// Whether AzOS quits for its update.
static UPDATES: AtomicBool = AtomicBool::new(false);

/// Quits, and the rescue program starts the new version.
pub fn update() {
    UPDATES.store(true, Ordering::Relaxed);
    quit();
}

/// The code that AzOS ends with.
pub fn code() -> i32 {
    if UPDATES.load(Ordering::Relaxed) {
        update::EXIT
    } else {
        0
    }
}

/// Gives the edges of the screens back.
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

/// Asks the app that plays. It may take its time.
pub fn ask(order: Order) {
    thread::spawn(move || told("the media", media::ask(order)));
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

pub struct Shell {
    pub name: &'static str,
    pub program: String,
    pub arguments: Vec<String>,
    pub variables: Vec<(String, String)>,
}

/// The command lines of this computer. The first one is that of a new tab.
pub fn shells() -> Vec<Shell> {
    let folder = |variable: &str| std::env::var_os(variable).map(PathBuf::from);
    let shell = |name, program: PathBuf, arguments: &[&str]| {
        program.exists().then(|| Shell {
            name,
            // Without quotes, Windows would look for a program at each space.
            program: format!("\"{}\"", program.display()),
            arguments: arguments.iter().map(|&a| a.into()).collect(),
            variables: Vec::new(),
        })
    };
    let system = folder("SystemRoot").map(|f| f.join("System32"));
    let newest = folder("ProgramFiles").map(|f| f.join(r"PowerShell\7\pwsh.exe"));
    let old = system
        .as_ref()
        .map(|f| f.join(r"WindowsPowerShell\v1.0\powershell.exe"));
    let prompt = system.map(|f| f.join("cmd.exe"));
    [
        newest.and_then(|p| shell("PowerShell", p, &["-NoLogo"])),
        old.and_then(|p| shell("Windows PowerShell", p, &["-NoLogo"])),
        prompt.and_then(|p| shell("Command Prompt", p, &[])),
    ]
    .into_iter()
    .flatten()
    .collect()
}
