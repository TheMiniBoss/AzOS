//! The open windows: read them, follow them, act on them.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use azos_core::edge::Area;
use azos_core::windows::{Snapshot, Window, WindowChange, WindowId, WindowList, WindowTraits};
use windows::Win32::Foundation::{CloseHandle, E_ABORT, HWND, LPARAM, POINT, PROPERTYKEY, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent, WINEVENTPROC};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetDoubleClickTime, ReleaseCapture, VIRTUAL_KEY, VK_LBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, DispatchMessageW, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE,
    EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
    EVENT_SYSTEM_MINIMIZESTART, EnumWindows, GA_ROOTOWNER, GUI_INMOVESIZE, GUITHREADINFO, GW_OWNER,
    GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetClassNameW, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo,
    GetMessageW, GetSystemMetrics, GetWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId,
    HTCAPTION, InternalGetWindowText, IsIconic, IsWindow, IsWindowVisible, IsZoomed, KillTimer, MSG,
    OBJID_WINDOW, PM_NOREMOVE, PeekMessageW, PostMessageW, SC_MAXIMIZE, SC_MOVE, SC_RESTORE, SM_CXDRAG,
    SM_CYDRAG, SW_MINIMIZE, SW_RESTORE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    SetForegroundWindow, SetTimer, SetWindowPos, ShowWindowAsync, WINEVENT_OUTOFCONTEXT, WM_CLOSE,
    WM_LBUTTONUP, WM_SYSCOMMAND, WM_TIMER, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_MAXIMIZEBOX,
};
use windows::core::{BOOL, Error, GUID, HRESULT, PWSTR, Result};

use crate::com::Com;
use crate::thread::Loop;

/// `PKEY_AppUserModel_ID`.
const APP_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};

/// Changes come in bursts (an app opening sends dozens of events): they are read together after this time.
const SETTLE_MS: u32 = 40;

pub(crate) fn hwnd(id: WindowId) -> HWND {
    HWND(id.0 as *mut c_void)
}

pub(crate) fn id(hwnd: HWND) -> WindowId {
    WindowId(hwnd.0 as isize)
}

/// The windows a dock shows, the front one first.
pub fn snapshot() -> Result<Snapshot> {
    let _com = Com::new();
    read()
}

fn read() -> Result<Snapshot> {
    unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector given to `EnumWindows` below, which outlives the call.
        unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(hwnd);
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: `collect` only uses the vector during the call.
    unsafe { EnumWindows(Some(collect), LPARAM(&raw mut all as isize)) }?;
    let windows: Vec<Window> = all
        .into_iter()
        .filter(|&h| traits(h).in_dock())
        .filter_map(describe)
        .collect();
    // A dialog in front counts for the window it belongs to.
    // SAFETY: both accept any window, even a closed one.
    let active = id(unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) });
    // SAFETY: no argument.
    let front = id(unsafe { GetForegroundWindow() });
    let active = [front, active]
        .into_iter()
        .find(|id| windows.iter().any(|w| w.id == *id));
    Ok(Snapshot { windows, active })
}

pub(crate) fn traits(hwnd: HWND) -> WindowTraits {
    // SAFETY: these functions accept any window, even one that has just closed (they answer 0), and
    // `cloaked` is a local of the size given.
    unsafe {
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        WindowTraits {
            visible: IsWindowVisible(hwnd).as_bool(),
            cloaked: cloaked != 0,
            owned: GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid()),
            tool: ex_style & WS_EX_TOOLWINDOW.0 != 0,
            no_activate: ex_style & WS_EX_NOACTIVATE.0 != 0,
            app_window: ex_style & WS_EX_APPWINDOW.0 != 0,
        }
    }
}

/// `None`: the window has just closed, or has no title (the taskbar shows none of those either).
fn describe(hwnd: HWND) -> Option<Window> {
    let title = title(hwnd);
    let mut process = 0;
    // SAFETY: accepts any window; `process` is a local.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)) };
    if title.is_empty() || process == 0 {
        return None;
    }
    Some(Window {
        id: id(hwnd),
        title,
        process,
        program: program(process),
        app_id: app_id(hwnd),
        // SAFETY: accepts any window.
        minimized: unsafe { IsIconic(hwnd) }.as_bool(),
    })
}

pub(crate) fn title(hwnd: HWND) -> String {
    // Far more than a dock can show.
    let mut text = [0u16; 512];
    // Not `GetWindowTextW`: for a window of AzOS itself, that one waits for the thread of the window, which
    // may be waiting for ours.
    // SAFETY: accepts any window; the text is cut to the buffer.
    let copied = unsafe { InternalGetWindowText(hwnd, &mut text) }.max(0) as usize;
    String::from_utf16_lossy(&text[..copied])
}

pub(crate) fn program(process: u32) -> Option<String> {
    let mut path = vec![0u16; 32768];
    let mut length = path.len() as u32;
    // SAFETY: the handle is closed here, and `length` is the size of `path`.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let result =
            QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(handle);
        result.ok()?;
    }
    Some(String::from_utf16_lossy(&path[..length as usize]))
}

fn app_id(hwnd: HWND) -> Option<String> {
    // SAFETY: accepts any window; COM is started on this thread by the callers of `read`.
    let value = unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        store.GetValue(&APP_ID).ok()?
    };
    if value.is_empty() {
        return None;
    }
    Some(value.to_string()).filter(|id| !id.is_empty())
}

/// The screen that the window in use covers whole: a video, a game, a slide show. A bar hides then, as the taskbar
/// does. A maximized window stops at the taskbar, so it is not one.
pub fn fullscreen() -> Option<Area> {
    // SAFETY: these functions accept any window, and the structures are locals.
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut class = [0u16; 16];
        let length = GetClassNameW(hwnd, &mut class).max(0) as usize;
        // The desktop also covers the screen.
        if hwnd.is_invalid()
            || ["Progman", "WorkerW"].contains(&String::from_utf16_lossy(&class[..length]).as_str())
        {
            return None;
        }
        let mut window = RECT::default();
        GetWindowRect(hwnd, &mut window).ok()?;
        let screen = whole(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST))?;
        let covers = window.left <= screen.left
            && window.top <= screen.top
            && window.right >= screen.right
            && window.bottom >= screen.bottom;
        // The frame of a maximized window goes past the edges.
        let maximized = IsZoomed(hwnd).as_bool() && window.left < screen.left;
        (covers && !maximized).then_some(screen)
    }
}

/// The size of a window, in pixels; `None` when it is minimized or closed.
pub fn size(window: WindowId) -> Option<(i32, i32)> {
    let mut place = RECT::default();
    // SAFETY: accept any window; `place` is a local.
    unsafe {
        if IsIconic(hwnd(window)).as_bool() {
            return None;
        }
        GetWindowRect(hwnd(window), &mut place).ok()?;
    }
    Some((place.right - place.left, place.bottom - place.top))
}

/// The screen the pointer is on.
pub fn pointed() -> Option<Area> {
    let mut at = POINT::default();
    // SAFETY: fills a local.
    unsafe {
        GetCursorPos(&mut at).ok()?;
        whole(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST))
    }
}

pub(crate) fn whole(screen: HMONITOR) -> Option<Area> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: accepts any screen; `info` is a local that gives its size.
    let known = unsafe { GetMonitorInfoW(screen, &mut info) }.as_bool();
    let RECT {
        left,
        top,
        right,
        bottom,
    } = info.rcMonitor;
    known.then_some(Area {
        left,
        top,
        right,
        bottom,
    })
}

/// Whether a window of AzOS has the keyboard, other than these.
pub fn ours_in_front(except: &[WindowId]) -> bool {
    let mut process = 0;
    // SAFETY: accept any window; `process` is a local.
    let front = unsafe {
        let front = GetForegroundWindow();
        GetWindowThreadProcessId(front, Some(&mut process));
        front
    };
    process == std::process::id() && !except.contains(&id(front))
}

/// Brings a window in front, out of the dock if it was minimized. Windows refuses when AzOS itself is
/// not the app in use.
pub fn activate(window: WindowId) -> Result<()> {
    let hwnd = existing(window)?;
    // SAFETY: accept any window.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            ShowWindowAsync(hwnd, SW_RESTORE).ok()?;
        }
        // It does not set an error code when it refuses.
        SetForegroundWindow(hwnd)
            .as_bool()
            .then_some(())
            .ok_or_else(|| Error::new(E_ABORT, "Windows refused to bring the window in front"))
    }
}

pub fn minimize(window: WindowId) -> Result<()> {
    let hwnd = existing(window)?;
    // SAFETY: accepts any window.
    unsafe { ShowWindowAsync(hwnd, SW_MINIMIZE) }.ok()
}

/// Maximizes a window, or puts it back, as its own button.
pub fn zoom(window: WindowId) -> Result<()> {
    let hwnd = existing(window)?;
    // SAFETY: accepts any window, and the message carries no pointer.
    unsafe {
        let command = if IsZoomed(hwnd).as_bool() {
            SC_RESTORE
        } else {
            SC_MAXIMIZE
        };
        PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(command as usize), LPARAM(0))
    }
}

thread_local! {
    /// The last press on a title bar, for a double click.
    static LAST: Cell<Option<(Instant, WindowId, POINT)>> = const { Cell::new(None) };
    /// The press that is held, and whether its window follows the pointer by itself since.
    static HELD: Cell<Option<(WindowId, POINT, bool)>> = const { Cell::new(None) };
}

/// A press on what AzOS draws in the place of the title bar of a window: brings it in front, and a second one maximizes
/// it. Here only, a click never reaches the window: one that is slow to take it would wait for its release, and then
/// stick to the pointer. Then come [`drag`] and [`let_go`], from the same thread.
pub fn press(window: WindowId) -> Result<()> {
    let hwnd = existing(window)?;
    let (now, at) = (Instant::now(), pointer()?);
    // SAFETY: accept any window.
    unsafe {
        let _ = SetForegroundWindow(hwnd);
        let wait = Duration::from_millis(u64::from(GetDoubleClickTime()));
        let twice = LAST.take().is_some_and(|(before, of, place)| {
            let near = (at.x - place.x).abs() < 5 && (at.y - place.y).abs() < 5;
            of == window && near && now - before < wait
        });
        if twice {
            HELD.set(None);
            let can = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_MAXIMIZEBOX.0 != 0;
            return if can { zoom(window) } else { Ok(()) };
        }
    }
    LAST.set(Some((now, window, at)));
    HELD.set(Some((window, at, false)));
    Ok(())
}

/// The pointer moves since [`press`]: once it is far enough, the window follows it by itself, with the snaps of Windows.
pub fn drag(window: WindowId) -> Result<()> {
    let Some((_, from, false)) = HELD.get().filter(|(of, ..)| *of == window) else {
        return Ok(());
    };
    let (hwnd, at) = (existing(window)?, pointer()?);
    // SAFETY: plain reads, then a message that carries no pointer.
    unsafe {
        let far = (at.x - from.x).abs() > GetSystemMetrics(SM_CXDRAG)
            || (at.y - from.y).abs() > GetSystemMetrics(SM_CYDRAG);
        let up = [VK_LBUTTON, VK_RBUTTON]
            .iter()
            .all(|key| GetAsyncKeyState(key.0.into()) >= 0);
        if !far || up {
            return Ok(());
        }
        HELD.set(Some((window, from, true)));
        let _ = ReleaseCapture();
        // By its title bar, and not by the keyboard as the menu does.
        let moves = SC_MOVE | HTCAPTION;
        PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(moves as usize), place(from))?;
    }
    // Not on the main thread, which others wait for.
    std::thread::spawn(move || {
        if let Err(e) = carry(window, from) {
            eprintln!("AzOS: the window does not move: {e}");
        }
    });
    Ok(())
}

/// Whether Windows moves a window of this thread with the pointer.
fn moves_alone(thread: u32) -> bool {
    let mut about = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: fills a local.
    unsafe { GetGUIThreadInfo(thread, &mut about) }.is_ok() && about.flags.contains(GUI_INMOVESIZE)
}

/// Moves a window with the pointer until the button is up, unless it does it by itself: on some computers, it drops the
/// move at once.
fn carry(window: WindowId, from: POINT) -> Result<()> {
    /// The time it has to begin.
    const BEGIN: Duration = Duration::from_millis(60);
    const TICK: Duration = Duration::from_millis(8);
    let hwnd = existing(window)?;
    // SAFETY: accept any window, and fill locals.
    unsafe {
        let thread = GetWindowThreadProcessId(hwnd, None);
        let start = Instant::now();
        let held = || GetAsyncKeyState(VK_LBUTTON.0.into()) < 0 || GetAsyncKeyState(VK_RBUTTON.0.into()) < 0;
        while start.elapsed() < BEGIN {
            if moves_alone(thread) {
                return Ok(());
            }
            std::thread::sleep(TICK);
        }
        let mut frame = RECT::default();
        GetWindowRect(hwnd, &mut frame)?;
        let (mut x, y) = (from.x - frame.left, from.y - frame.top);
        if IsZoomed(hwnd).as_bool() && held() {
            // Under the same part of its bar once it is small again.
            let across = f64::from(x) / f64::from((frame.right - frame.left).max(1));
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            while IsZoomed(hwnd).as_bool() && start.elapsed() < Duration::from_secs(1) {
                std::thread::sleep(TICK);
            }
            GetWindowRect(hwnd, &mut frame)?;
            x = (f64::from(frame.right - frame.left) * across) as i32;
        }
        let mut last = None;
        while !moves_alone(thread) {
            // Once more at the end, for a drag shorter than the wait.
            let (up, at) = (!held(), pointer()?);
            if last != Some(at) {
                last = Some(at);
                let how = SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER;
                SetWindowPos(hwnd, None, at.x - x, at.y - y, 0, 0, how)?;
            }
            if up {
                break;
            }
            std::thread::sleep(TICK);
        }
    }
    Ok(())
}

/// The end of the press. The window that follows the pointer takes it instead of us, unless it came before it was ready:
/// it must know, or it would stick to the pointer.
pub fn let_go(window: WindowId) -> Result<()> {
    if let Some((of, _, true)) = HELD.take()
        && of == window
    {
        // SAFETY: the message carries no pointer.
        unsafe {
            PostMessageW(
                Some(existing(window)?),
                WM_LBUTTONUP,
                WPARAM(0),
                place(pointer()?),
            )
        }?;
    }
    Ok(())
}

/// Opens the menu of a window under the pointer, as a right click on its title bar.
pub fn menu(window: WindowId) -> Result<()> {
    /// The taskbar sends it for the same menu. Windows does not document it.
    const WM_POPUPSYSTEMMENU: u32 = 0x313;
    let hwnd = existing(window)?;
    let at = pointer()?;
    // SAFETY: accept any window, and the message carries no pointer.
    unsafe {
        let _ = SetForegroundWindow(hwnd);
        PostMessageW(Some(hwnd), WM_POPUPSYSTEMMENU, WPARAM(0), place(at))
    }
}

/// Where the pointer is, and whether a button of the mouse is down.
pub fn mouse() -> Option<((i32, i32), bool)> {
    let at = pointer().ok()?;
    // SAFETY: a plain read.
    let down = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0.into()) } < 0;
    Some(((at.x, at.y), down(VK_LBUTTON) || down(VK_RBUTTON)))
}

fn pointer() -> Result<POINT> {
    let mut at = POINT::default();
    // SAFETY: fills a local.
    unsafe { GetCursorPos(&mut at) }.map(|()| at)
}

/// A place of the screen, as the messages carry it.
pub(crate) fn place(at: POINT) -> LPARAM {
    LPARAM(((at.y as u32 & 0xffff) << 16 | (at.x as u32 & 0xffff)) as isize)
}

/// Asks a window to close, as its close button: the app may ask to save first, or refuse.
pub fn close(window: WindowId) -> Result<()> {
    let hwnd = existing(window)?;
    // SAFETY: the message carries no pointer.
    unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }
}

fn existing(window: WindowId) -> Result<HWND> {
    /// `ERROR_INVALID_WINDOW_HANDLE`.
    const NO_WINDOW: HRESULT = HRESULT::from_win32(1400);
    let hwnd = hwnd(window);
    // SAFETY: accepts any value.
    if unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        Ok(hwnd)
    } else {
        Err(NO_WINDOW.into())
    }
}

/// Follows the windows from a thread of its own, until it is dropped.
pub struct Watcher {
    _thread: Loop,
}

/// What the thread of a [`Watcher`] keeps.
struct Watch {
    list: WindowList,
    send: Box<dyn FnMut(WindowChange)>,
}

thread_local! {
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
    /// The timer that waits for a burst to end; 0: none.
    static TIMER: Cell<usize> = const { Cell::new(0) };
}

impl Watcher {
    /// `on_change` is called on the thread of the watcher: first with the windows already open, then at
    /// each change.
    pub fn new(on_change: impl FnMut(WindowChange) + Send + 'static) -> Result<Watcher> {
        let thread = Loop::start("AzOS windows", move |ready| follow(Box::new(on_change), ready))?;
        Ok(Watcher { _thread: thread })
    }
}

/// The hooks, removed when dropped.
pub(crate) struct Hooks(Vec<HWINEVENTHOOK>);

// Narrow ranges: Windows sends some of the events in between all the time (moves, the caret…).
const CHANGES: [(u32, u32); 5] = [
    (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
    (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
    (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
    (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
    (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
];

impl Hooks {
    /// `flags` are added to `WINEVENT_OUTOFCONTEXT`.
    pub(crate) fn new(events: &[(u32, u32)], on_event: WINEVENTPROC, flags: u32) -> Result<Hooks> {
        let mut hooks = Hooks(Vec::new());
        for &(first, last) in events {
            let flags = WINEVENT_OUTOFCONTEXT | flags;
            // SAFETY: out of context, the callback runs on this thread: nothing enters the other apps.
            let hook = unsafe { SetWinEventHook(first, last, None, on_event, 0, 0, flags) };
            if hook.is_invalid() {
                return Err(Error::from_thread());
            }
            hooks.0.push(hook);
        }
        Ok(hooks)
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        for hook in self.0.drain(..) {
            // SAFETY: made by this thread, removed once.
            let _ = unsafe { UnhookWinEvent(hook) };
        }
    }
}

fn follow(send: Box<dyn FnMut(WindowChange)>, ready: &mpsc::Sender<Result<u32>>) {
    let _com = Com::new();
    let mut message = MSG::default();
    // SAFETY: only makes the message queue of this thread, so that `WM_QUIT` can reach it.
    let _ = unsafe { PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE) };
    let _hooks = match Hooks::new(&CHANGES, Some(on_event), 0) {
        Ok(hooks) => hooks,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    WATCH.set(Some(Watch {
        list: WindowList::default(),
        send,
    }));
    // SAFETY: no argument.
    let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
    // After the hooks: a window that opens in between is seen by one or the other.
    refresh();
    // SAFETY: an ordinary message loop on local data. 0 is `WM_QUIT`, -1 an error.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if message.message == WM_TIMER && message.wParam.0 == TIMER.get() {
                let _ = KillTimer(None, TIMER.replace(0));
                refresh();
            } else {
                DispatchMessageW(&message);
            }
        }
    }
    WATCH.set(None);
}

unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    // The controls inside the windows send the same events.
    if object != OBJID_WINDOW.0 || child != CHILDID_SELF as i32 {
        return;
    }
    // Not restarted by the events that follow, or an app that never rests would hide the others.
    if TIMER.get() == 0 {
        // SAFETY: a timer of this thread, without a callback: it comes as `WM_TIMER`.
        TIMER.set(unsafe { SetTimer(None, 0, SETTLE_MS, None) });
    }
}

fn refresh() {
    let Ok(now) = read() else { return };
    WATCH.with_borrow_mut(|watch| {
        if let Some(watch) = watch {
            for change in watch.list.update(now) {
                (watch.send)(change);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};
    use windows::Win32::Foundation::LRESULT;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetWindowTextW, TranslateMessage,
        WINDOW_EX_STYLE, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };
    use windows::core::{HSTRING, w};

    use super::*;

    /// Runs the messages of the test's own window until `wanted` comes.
    fn wait(changes: &Receiver<WindowChange>, wanted: impl Fn(&WindowChange) -> bool) -> WindowChange {
        let end = Instant::now() + Duration::from_secs(10);
        let mut seen = Vec::new();
        while Instant::now() < end {
            let mut message = MSG::default();
            // SAFETY: an ordinary message loop on local data.
            unsafe {
                use windows::Win32::UI::WindowsAndMessaging::PM_REMOVE;
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            if let Ok(change) = changes.recv_timeout(Duration::from_millis(20)) {
                if wanted(&change) {
                    return change;
                }
                seen.push(change);
            }
        }
        panic!("the change did not come; seen: {seen:#?}");
    }

    #[test]
    fn follows_a_window_from_opening_to_closing() {
        let (send, changes) = channel();
        let watcher = Watcher::new(move |change| {
            let _ = send.send(change);
        })
        .expect("the watcher starts");
        let name = format!("AzOS test {}", std::process::id());
        // An app window, and not a control of Windows such as STATIC: controls keep their text their own way.
        unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            // SAFETY: the arguments Windows gave.
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: w!("AzOSTest"),
            ..Default::default()
        };
        // SAFETY: the class and its procedure live as long as the program; the window is destroyed below.
        let window = unsafe {
            RegisterClassW(&class);
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("AzOSTest"),
                &HSTRING::from(&name),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                50,
                50,
                300,
                200,
                None,
                None,
                None,
                None,
            )
        }
        .expect("the window opens");

        let opened = wait(
            &changes,
            |c| matches!(c, WindowChange::Opened(w) if w.title == name),
        );
        let WindowChange::Opened(opened) = opened else {
            unreachable!()
        };
        assert_eq!(opened.id, id(window));
        assert_eq!(opened.process, std::process::id());
        let program = opened.program.expect("a program has a path").to_lowercase();
        let own = std::env::current_exe().unwrap().to_string_lossy().to_lowercase();
        assert_eq!(program, own);
        assert!(snapshot().unwrap().windows.iter().any(|w| w.id == opened.id));

        // SAFETY: the window above.
        unsafe { SetWindowTextW(window, w!("AzOS renamed")) }.unwrap();
        wait(
            &changes,
            |c| matches!(c, WindowChange::Changed(w) if w.title == "AzOS renamed"),
        );

        minimize(opened.id).unwrap();
        wait(
            &changes,
            |c| matches!(c, WindowChange::Changed(w) if w.id == opened.id && w.minimized),
        );

        // SAFETY: the window above, destroyed once.
        unsafe { DestroyWindow(window) }.unwrap();
        wait(&changes, |c| *c == WindowChange::Closed(opened.id));
        assert!(close(opened.id).is_err());
        drop(watcher);
    }
}
