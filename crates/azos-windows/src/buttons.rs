//! Keeps windows of AzOS over the buttons of the windows of the other apps.
//!
//! Nothing enters the apps, and nothing of them changes: they are only asked which button is at a place, as Windows
//! does under the pointer. Without AzOS, their own buttons are there again. An app that does not answer is left alone.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use azos_core::buttons::{Buttons, Found, Kind, common_color, find, share};
use azos_core::edge::Area;
use azos_core::windows::WindowId;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_BUTTON_BOUNDS, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, MONITOR_DEFAULTTONEAREST, MonitorFromWindow, ScreenToClient,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::HWINEVENTHOOK;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, CWP_SKIPINVISIBLE, CWP_SKIPTRANSPARENT, ChildWindowFromPointEx, DispatchMessageW,
    EVENT_OBJECT_CLOAKED, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART,
    EnumWindows, GA_ROOT, GW_HWNDPREV, GWL_EXSTYLE, GetAncestor, GetForegroundWindow, GetWindow,
    GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, HTCLOSE, HTMAXBUTTON, HTMINBUTTON,
    HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, IsIconic, IsWindowVisible, IsZoomed, MSG,
    MsgWaitForMultipleObjects, OBJID_WINDOW, PM_NOREMOVE, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
    SMTO_ABORTIFHUNG, SMTO_BLOCK, SWP_ASYNCWINDOWPOS, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SendMessageTimeoutW, SetWindowPos, WINEVENT_SKIPOWNPROCESS, WM_NCHITTEST,
    WM_QUIT, WS_EX_TOPMOST, WindowFromPoint,
};
use windows::core::{BOOL, Result};

use crate::behind;
use crate::thread::Loop;
use crate::windows::{Hooks, hwnd, id, place, title, traits, whole};

/// After a change of size: the app lays itself out, and Windows plays its animation.
const SETTLE: Duration = Duration::from_millis(250);
/// An app that has just opened may not have its buttons yet.
const AGAIN: Duration = Duration::from_secs(1);
const TRIES: u32 = 4;
/// How often the color under the buttons is read again.
const COLOR: Duration = Duration::from_secs(2);
/// Events come in bursts.
const APART: Duration = Duration::from_millis(15);
/// Without an event.
const IDLE: Duration = Duration::from_millis(500);

const EVENTS: [(u32, u32); 5] = [
    (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
    (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
    (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
    (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
    (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
];

/// Until it is dropped.
pub struct Overlay {
    _thread: Loop,
}

impl Overlay {
    /// `slots` are the `HWND`s of the windows of AzOS that go over the buttons. `draw` is called on another thread,
    /// with the number of one of them and what it must show. `left`: where Windows draws the title bar, AzOS draws it
    /// whole instead, with the buttons on the left.
    pub fn new(
        slots: Vec<isize>,
        left: bool,
        draw: impl FnMut(usize, Buttons) + Send + 'static,
    ) -> Result<Overlay> {
        let thread = Loop::start("AzOS buttons", move |ready| {
            follow(slots, left, Box::new(draw), ready)
        })?;
        Ok(Overlay { _thread: thread })
    }
}

/// For a program without windows of its own: Windows gives it the real pixels of the screens.
pub fn use_pixels() {
    // SAFETY: no pointer. Refused if it is already so.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// The buttons of a window and what they lie on, as AzOS sees them now.
pub fn read(window: WindowId) -> Option<(Found, Option<[u8; 3]>)> {
    let hwnd = hwnd(window);
    let scale = scale(hwnd)?;
    let frame = frame(hwnd)?;
    let found = search(hwnd, frame, scale)?;
    let color = color(hwnd, &found, frame, scale, false);
    Some((found, color))
}

/// What is known of a window of an app.
struct Known {
    size: (i32, i32),
    maximized: bool,
    scale: f32,
    found: Option<Found>,
    tries: u32,
    /// When to look for the buttons again.
    look: Option<Instant>,
    color: Option<[u8; 3]>,
    /// When to read the color again.
    paint: Instant,
    active: bool,
}

struct Keeper {
    left: bool,
    slots: Vec<HWND>,
    shared: Vec<Option<WindowId>>,
    drawn: Vec<Option<Buttons>>,
    known: HashMap<WindowId, Known>,
    draw: Box<dyn FnMut(usize, Buttons)>,
}

thread_local! {
    /// Windows came, left, or changed order.
    static CHANGED: Cell<bool> = const { Cell::new(true) };
    static MOVED: RefCell<Vec<WindowId>> = const { RefCell::new(Vec::new()) };
}

fn follow(
    slots: Vec<isize>,
    left: bool,
    draw: Box<dyn FnMut(usize, Buttons)>,
    ready: &mpsc::Sender<Result<u32>>,
) {
    let mut message = MSG::default();
    // SAFETY: only makes the message queue of this thread, so that `WM_QUIT` can reach it.
    let _ = unsafe { PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE) };
    let _hooks = match Hooks::new(&EVENTS, Some(on_event), WINEVENT_SKIPOWNPROCESS) {
        Ok(hooks) => hooks,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    // SAFETY: no argument.
    let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
    let mut keeper = Keeper {
        left,
        shared: vec![None; slots.len()],
        drawn: vec![None; slots.len()],
        slots: slots.into_iter().map(|h| hwnd(WindowId(h))).collect(),
        known: HashMap::new(),
        draw,
    };
    let (mut last, mut due) = (Instant::now(), Instant::now());
    'running: loop {
        let wait = due.saturating_duration_since(Instant::now());
        // SAFETY: waits for the messages of this thread, then an ordinary message loop on local data.
        unsafe {
            MsgWaitForMultipleObjects(None, false, wait.as_millis() as u32, QS_ALLINPUT);
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    break 'running;
                }
                DispatchMessageW(&message);
            }
        }
        // At once, or the buttons would lag behind their window.
        for window in MOVED.take() {
            keeper.follow(window);
            due = due.min(Instant::now() + SETTLE);
        }
        if CHANGED.take() {
            due = due.min(last + APART);
        }
        if due <= Instant::now() {
            let next = keeper.refresh();
            last = Instant::now();
            due = last + next;
        }
    }
    keeper.slots.iter().for_each(|slot| hide(*slot));
}

unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    // The controls inside the windows, the pointer and the caret send the same events.
    // SAFETY: accepts any window.
    let inside = event != EVENT_OBJECT_DESTROY && unsafe { GetAncestor(window, GA_ROOT) } != window;
    if object != OBJID_WINDOW.0 || child != CHILDID_SELF as i32 || inside {
        return;
    }
    if event == EVENT_OBJECT_LOCATIONCHANGE {
        MOVED.with_borrow_mut(|moved| {
            if !moved.contains(&id(window)) {
                moved.push(id(window));
            }
        });
    } else {
        CHANGED.set(true);
    }
}

impl Keeper {
    /// Looks at all the windows. Gives the time until something else is to be done.
    fn refresh(&mut self) -> Duration {
        let windows = candidates();
        self.known.retain(|window, _| windows.contains(window));
        // SAFETY: no argument.
        let front = id(unsafe { GetForegroundWindow() });
        let now = Instant::now();
        let mut wanted = Vec::new();
        for window in windows {
            if self.know(window, now, window == front) && self.is_seen(window) {
                wanted.push(window);
            }
        }
        wanted.truncate(self.slots.len());
        share(&mut self.shared, &wanted);
        for i in 0..self.slots.len() {
            match self.shared[i] {
                Some(window) => self.follow(window),
                None => hide(self.slots[i]),
            }
        }
        let due = self
            .known
            .values()
            .flat_map(|k| [k.look, k.found.as_ref().map(|_| k.paint)]);
        let next = due
            .flatten()
            .min()
            .map_or(IDLE, |at| at.saturating_duration_since(now));
        next.clamp(Duration::from_millis(20), IDLE)
    }

    /// Learns what it can of a window. Whether its buttons can be drawn.
    fn know(&mut self, window: WindowId, now: Instant, active: bool) -> bool {
        let hwnd = hwnd(window);
        let (Some(frame), Some(scale)) = (frame(hwnd), scale(hwnd)) else {
            self.known.remove(&window);
            return false;
        };
        let size = (frame.right - frame.left, frame.bottom - frame.top);
        // SAFETY: accepts any window.
        let maximized = unsafe { IsZoomed(hwnd) }.as_bool();
        let known = self.known.entry(window).or_insert_with(|| Known {
            size,
            maximized,
            scale,
            found: None,
            tries: 0,
            look: Some(now),
            color: None,
            paint: now,
            active,
        });
        if (known.maximized, known.scale) != (maximized, scale) {
            known.found = None;
        }
        if (known.size, known.maximized, known.scale) != (size, maximized, scale) {
            (known.size, known.maximized, known.scale) = (size, maximized, scale);
            (known.tries, known.look) = (0, Some(now + SETTLE));
        }
        if known.active != active {
            known.active = active;
            // The title bar fades to its other color.
            known.paint = now + SETTLE;
        }
        // The app may have taken them away, for a video.
        let gone = known.look.is_none()
            && known.found.as_ref().is_some_and(|found| {
                let x = frame.right + found.area.right - (8.0 * scale) as i32;
                let y = frame.top + (found.area.top + found.area.bottom) / 2;
                hit(hwnd, x, y) != Some(Kind::Close)
            });
        if gone || known.look.is_some_and(|at| at <= now) {
            known.found = search(hwnd, frame, scale);
            known.tries += 1;
            let again = known.found.is_none() && known.tries < TRIES;
            known.look = again.then_some(now + AGAIN);
            known.paint = now;
        }
        let Some(found) = &known.found else { return false };
        if known.paint <= now {
            known.paint = now + COLOR;
            known.color = color(hwnd, found, frame, scale, self.left).or(known.color);
        }
        known.color.is_some()
    }

    /// Whether some of its buttons are not under another window.
    fn is_seen(&self, window: WindowId) -> bool {
        let (Some(frame), Some(known)) = (frame(hwnd(window)), self.known.get(&window)) else {
            return false;
        };
        let Some(found) = &known.found else {
            return false;
        };
        let area = match found.bar.filter(|_| self.left) {
            Some(bottom) => Area {
                left: frame.left - frame.right,
                top: 0,
                right: 0,
                bottom,
            },
            None => found.area,
        };
        let inset = (4.0 * known.scale) as i32;
        let across = [
            area.left + inset,
            (area.left + area.right) / 2,
            area.right - inset,
        ];
        across.into_iter().any(|x| {
            [area.top + inset, area.bottom - inset].into_iter().any(|y| {
                let there = at(frame.right + x, frame.top + y);
                there == hwnd(window) || self.slots.contains(&there)
            })
        })
    }

    /// Puts a window of AzOS just over the buttons, and just in front of their window.
    fn follow(&mut self, window: WindowId) {
        let Some(i) = self.shared.iter().position(|w| *w == Some(window)) else {
            return;
        };
        let (slot, target) = (self.slots[i], hwnd(window));
        // SAFETY: accepts any window.
        let (minimized, maximized) = unsafe { (IsIconic(target).as_bool(), IsZoomed(target).as_bool()) };
        let known = self
            .known
            .get(&window)
            .filter(|k| !minimized && k.maximized == maximized);
        let (Some(frame), Some(known)) = (frame(target), known) else {
            CHANGED.set(true);
            return hide(slot);
        };
        let (Some(found), Some(color)) = (&known.found, known.color) else {
            return hide(slot);
        };
        let points = |pixels: i32| pixels as f32 / known.scale;
        let (area, parts, title) = match found.bar.filter(|_| self.left) {
            Some(height) => (
                under_edges(frame, height, known.maximized, known.scale),
                found.on_left(),
                Some(title(target)),
            ),
            None => (
                Area {
                    left: frame.right + found.area.left,
                    top: frame.top + found.area.top,
                    right: frame.right + found.area.right,
                    bottom: frame.top + found.area.bottom,
                },
                found.parts.iter().map(|(kind, w)| (*kind, points(*w))).collect(),
                None,
            ),
        };
        let buttons = Buttons {
            window,
            title,
            parts,
            width: points(area.right - area.left),
            height: points(area.bottom - area.top),
            above: points(area.top - frame.top),
            maximized: known.maximized,
            active: known.active,
            color,
        };
        if self.drawn[i].as_ref() != Some(&buttons) {
            self.drawn[i] = Some(buttons.clone());
            (self.draw)(i, buttons);
        }
        put(slot, target, area);
    }
}

/// The windows of the other apps, the front one first.
fn candidates() -> Vec<WindowId> {
    unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector given to `EnumWindows` below, which outlives the call.
        unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(hwnd);
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: `collect` only uses the vector during the call.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut all as isize)) };
    let mut process = 0;
    all.into_iter()
        // SAFETY: accept any window; `process` is a local.
        .filter(|&h| unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() })
        .filter(|&h| traits(h).in_dock())
        .filter(|&h| {
            // SAFETY: as above.
            unsafe { GetWindowThreadProcessId(h, Some(&mut process)) };
            process != std::process::id()
        })
        .map(id)
        .collect()
}

/// What is seen of a window: without its shadow, nor what a maximized one leaves out of the screen.
fn frame(hwnd: HWND) -> Option<Area> {
    let mut frame = RECT::default();
    // SAFETY: accept any window; `frame` is a local of the size given.
    let screen = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut frame).cast(),
            size_of::<RECT>() as u32,
        )
        .ok()?;
        whole(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST))?
    };
    // SAFETY: accepts any window.
    let maximized = unsafe { IsZoomed(hwnd) }.as_bool();
    let (top, right) = match maximized {
        true => (frame.top.max(screen.top), frame.right.min(screen.right)),
        false => (frame.top, frame.right),
    };
    (right > frame.left && frame.bottom > top).then_some(Area {
        left: frame.left,
        top,
        right,
        bottom: frame.bottom,
    })
}

/// The scale of the screen of a window; `None` when Windows stretches the window, whose own pixels are others.
fn scale(hwnd: HWND) -> Option<f32> {
    let (mut dpi, mut down) = (0, 0);
    // SAFETY: accept any window; the numbers are locals.
    unsafe {
        let screen = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut down).ok()?;
        (GetDpiForWindow(hwnd) == dpi).then_some(dpi as f32 / 96.0)
    }
}

fn search(hwnd: HWND, frame: Area, scale: f32) -> Option<Found> {
    let found = find(frame, scale, |x, y| hit(hwnd, x, y))?;
    let found = match title_bar(hwnd, frame, &found) {
        Some(drawn) => found.drawn_at(drawn)?,
        None => found,
    };
    // SAFETY: accepts any window.
    let maximized = unsafe { IsZoomed(hwnd) }.as_bool();
    Some(if maximized { found.to_corner() } else { found })
}

/// Where Windows draws the buttons, from the top right corner; `None` when the app draws its own title bar.
fn title_bar(hwnd: HWND, frame: Area, found: &Found) -> Option<Area> {
    let (mut window, mut bounds, mut inside) = (RECT::default(), RECT::default(), POINT::default());
    // SAFETY: accept any window; the structures are locals of the size given.
    unsafe {
        ClientToScreen(hwnd, &mut inside).ok().ok()?;
        // The content of the app starts under the buttons.
        if inside.y < frame.top + found.area.bottom {
            return None;
        }
        GetWindowRect(hwnd, &mut window).ok()?;
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_BUTTON_BOUNDS,
            (&raw mut bounds).cast(),
            size_of::<RECT>() as u32,
        )
        .ok()?;
    }
    let (x, y) = (window.left - frame.right, window.top - frame.top);
    let area = Area {
        left: bounds.left + x,
        top: (bounds.top + y).max(0),
        right: (bounds.right + x).min(0),
        bottom: bounds.bottom + y,
    };
    (area.left < found.area.left + 2 && area.right > area.left && area.bottom > area.top).then_some(area)
}

/// The button of a window at this place of the screen, as the app says.
fn hit(window: HWND, x: i32, y: i32) -> Option<Kind> {
    let mut ask = window;
    // The buttons may be in a window inside the one of the app.
    for _ in 0..4 {
        let mut answer = 0usize;
        let place = place(POINT { x, y });
        // SAFETY: the message carries no pointer, and `answer` is a local. A frozen app is not waited for.
        let told = unsafe {
            let flags = SMTO_ABORTIFHUNG | SMTO_BLOCK;
            SendMessageTimeoutW(ask, WM_NCHITTEST, WPARAM(0), place, flags, 50, Some(&mut answer))
        };
        if told.0 == 0 {
            return None;
        }
        match answer as u32 {
            HTCLOSE => return Some(Kind::Close),
            HTMAXBUTTON => return Some(Kind::Zoom),
            HTMINBUTTON => return Some(Kind::Minimize),
            _ => {}
        }
        let mut inside = POINT { x, y };
        // SAFETY: accept any window; `inside` is a local.
        let child = unsafe {
            let _ = ScreenToClient(ask, &mut inside);
            ChildWindowFromPointEx(ask, inside, CWP_SKIPINVISIBLE | CWP_SKIPTRANSPARENT)
        };
        if child.is_invalid() || child == ask {
            return None;
        }
        ask = child;
    }
    None
}

/// What AzOS leaves of a title bar that it draws, in pixels: the color is read there.
const EDGE: i32 = 3;

/// The title bar of a window without its edges, where the pointer resizes the window.
fn under_edges(frame: Area, height: i32, maximized: bool, scale: f32) -> Area {
    let edge = if maximized {
        0
    } else {
        (EDGE as f32 * scale) as i32
    };
    Area {
        left: frame.left + edge.max(EDGE),
        top: frame.top + edge,
        right: frame.right - edge,
        bottom: frame.top + height,
    }
}

/// The color of the title bar, just on the left of the buttons; `None` when another window is there.
/// `left`: on the left of the title bar that AzOS draws.
fn color(hwnd: HWND, found: &Found, frame: Area, scale: f32, left: bool) -> Option<[u8; 3]> {
    let right = match found.bar.filter(|_| left) {
        // Not the line around the window.
        Some(_) => frame.left + EDGE,
        None => frame.right + found.area.left - 1,
    };
    let across = if left && found.bar.is_some() {
        EDGE - 1
    } else {
        (16.0 * scale) as i32
    };
    let area = Area {
        left: right - across,
        top: frame.top + found.area.top + (4.0 * scale) as i32,
        right,
        bottom: frame.top + found.area.bottom - (4.0 * scale) as i32,
    };
    let middle = (area.top + area.bottom) / 2;
    if at(area.left, middle) != hwnd || at(area.right - 1, middle) != hwnd {
        return None;
    }
    common_color(&behind::screen(area).ok()?.rgba)
}

/// The window at this place of the screen.
fn at(x: i32, y: i32) -> HWND {
    // SAFETY: accept any place and any window.
    unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) }
}

fn hide(slot: HWND) {
    let flags = SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    // SAFETY: accept any window. Not waited for: the thread of the window may be waiting for this one.
    unsafe {
        if IsWindowVisible(slot).as_bool() {
            let _ = SetWindowPos(slot, None, 0, 0, 0, 0, flags);
        }
    }
}

/// Puts a window of AzOS there, just in front of `target`.
fn put(slot: HWND, target: HWND, area: Area) {
    // SAFETY: accepts any window.
    let over = |h| unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
    let mut flags = SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS | SWP_SHOWWINDOW;
    // SAFETY: accept any window; `now` is a local. Not waited for, as above.
    unsafe {
        let mut now = RECT::default();
        let _ = GetWindowRect(slot, &mut now);
        let before = GetWindow(target, GW_HWNDPREV).ok().filter(|h| !h.is_invalid());
        let there =
            (now.left, now.top, now.right, now.bottom) == (area.left, area.top, area.right, area.bottom);
        if before == Some(slot) {
            if there && IsWindowVisible(slot).as_bool() {
                return;
            }
            flags |= SWP_NOZORDER;
        }
        let after = match before {
            Some(before) if over(before) == over(target) => before,
            _ if over(target) => HWND_TOPMOST,
            _ if over(slot) => HWND_NOTOPMOST,
            _ => HWND_TOP,
        };
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        let _ = SetWindowPos(slot, Some(after), area.left, area.top, w, h, flags);
    }
}
