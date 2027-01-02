//! The Windows key, pressed alone, as a shortcut of AzOS instead of the one of the Start menu, and PrintScreen instead
//! of the one of the Snipping Tool.
//!
//! Windows forgets it as soon as AzOS ends, even after a crash. An app run as administrator hides the keyboard from
//! AzOS: over it, these keys do as usual.

use std::cell::{Cell, RefCell};
use std::sync::mpsc;

use azos_core::shortcuts::Shortcut;
use azos_core::winkey;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_UP, MSG, PM_NOREMOVE, PeekMessageW,
    SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
};
use windows::core::Result;

use crate::thread::Loop;

/// A key that no keyboard has and that Windows leaves unused.
const NO_KEY: u16 = 0xE8;
/// Marks what this module types, which it must not hear.
const OURS: usize = 0x417A_4F53;

/// What the Windows key alone becomes, to give to [`crate::shortcuts::Shortcuts`]. Through a shortcut, Windows lets
/// AzOS take the keyboard, and does not open its Start menu.
pub const ALONE: Shortcut = Shortcut {
    ctrl: false,
    alt: false,
    shift: false,
    win: true,
    key: NO_KEY,
};

/// What PrintScreen alone becomes: Windows opens its Snipping Tool even for an app that has this shortcut.
pub const PRINT: Shortcut = Shortcut { win: false, ..ALONE };
const PRINT_KEY: u16 = 0x2C;

/// Turns PrintScreen alone into [`PRINT`], until it is dropped.
pub struct PrintKey {
    _thread: Loop,
}

impl PrintKey {
    pub fn new() -> Result<PrintKey> {
        let thread = Loop::start("AzOS PrintScreen", |ready| listen(ready, on_print))?;
        Ok(PrintKey { _thread: thread })
    }
}

/// Turns the Windows key alone into [`ALONE`], until it is dropped.
pub struct WinKey {
    _thread: Loop,
}

thread_local! {
    static KEY: RefCell<winkey::WinKey> = RefCell::default();
}

impl WinKey {
    pub fn new() -> Result<WinKey> {
        // A thread that only does this: Windows waits for it at each key.
        let thread = Loop::start("AzOS Windows key", |ready| listen(ready, on_key))?;
        Ok(WinKey { _thread: thread })
    }
}

type Hook = unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;

fn listen(ready: &mpsc::Sender<Result<u32>>, on_key: Hook) {
    let mut message = MSG::default();
    // SAFETY: only makes the message queue of this thread.
    let _ = unsafe { PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE) };
    // SAFETY: the callback is in this program, and runs on this thread.
    let hook = unsafe {
        GetModuleHandleW(None)
            .and_then(|module| SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), Some(module.into()), 0))
    };
    let hook = match hook {
        Ok(hook) => hook,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    // SAFETY: no argument.
    let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
    // SAFETY: an ordinary message loop on local data, where the callback is called; then the hook of this thread is
    // removed once.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
        let _ = UnhookWindowsHookEx(hook);
    }
}

unsafe extern "system" fn on_key(code: i32, what: WPARAM, about: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for this code, Windows gives this structure for the time of the call.
        let key = unsafe { &*(about.0 as *const KBDLLHOOKSTRUCT) };
        let down = !key.flags.contains(LLKHF_UP);
        let code = key.vkCode as u16;
        if key.dwExtraInfo != OURS && KEY.with_borrow_mut(|k| k.key(code, down, key.time)) && release(code) {
            // `release` has typed it instead.
            return LRESULT(1);
        }
    }
    // SAFETY: passes on what was received.
    unsafe { CallNextHookEx(None, code, what, about) }
}

unsafe extern "system" fn on_print(code: i32, what: WPARAM, about: LPARAM) -> LRESULT {
    thread_local!(static HELD: Cell<bool> = const { Cell::new(false) });
    if code == HC_ACTION as i32 {
        // SAFETY: for this code, Windows gives this structure for the time of the call.
        let key = unsafe { &*(about.0 as *const KBDLLHOOKSTRUCT) };
        if key.vkCode as u16 == PRINT_KEY {
            let before = HELD.replace(!key.flags.contains(LLKHF_UP));
            // With another key it is for Windows: Alt takes a window, Win makes a file.
            // SAFETY: accepts any key.
            let with = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
                .iter()
                .any(|k| unsafe { GetAsyncKeyState(k.0.into()) } < 0);
            if !with {
                // Once, even when it is held.
                if HELD.get() && !before {
                    send(&[
                        input(NO_KEY, KEYBD_EVENT_FLAGS(0)),
                        input(NO_KEY, KEYEVENTF_KEYUP),
                    ]);
                }
                return LRESULT(1);
            }
        }
    }
    // SAFETY: passes on what was received.
    unsafe { CallNextHookEx(None, code, what, about) }
}

/// Types the missing key before the Windows key goes up. False when Windows refuses.
fn release(win: u16) -> bool {
    send(&[
        input(NO_KEY, KEYBD_EVENT_FLAGS(0)),
        input(NO_KEY, KEYEVENTF_KEYUP),
        input(win, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY),
    ])
}

fn input(key: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(key),
                dwFlags: flags,
                dwExtraInfo: OURS,
                ..Default::default()
            },
        },
    }
}

fn send(keys: &[INPUT]) -> bool {
    // SAFETY: keyboard inputs, with their size.
    let sent = unsafe { SendInput(keys, size_of::<INPUT>() as i32) };
    sent as usize == keys.len()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::shortcuts::Shortcuts;
    use crate::shortcuts::tests::{KEYBOARD, press};

    #[test]
    fn hears_the_key_alone_and_leaves_the_others() {
        let _keyboard = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
        // Windows has Win+F22 and others for itself.
        let with_win: Shortcut = "Alt+Win+F18".parse().unwrap();
        let (send, pressed) = mpsc::channel();
        let (_held, given) = Shortcuts::new(vec![ALONE, with_win], move |i| send.send(i).unwrap()).unwrap();
        assert!(given.iter().all(Result::is_ok), "{given:?}");
        let next = |time| pressed.recv_timeout(Duration::from_millis(time));

        let key = WinKey::new().unwrap();
        press(&[winkey::WIN[0]]);
        assert_eq!(next(5000), Ok(0));
        // As Win+E: the shortcut works, and is not the key alone.
        press(&[winkey::WIN[0], 0x12, with_win.key]);
        assert_eq!(next(5000), Ok(1));
        assert!(next(500).is_err());

        drop(key);
        // With Ctrl, so that the Start menu stays closed.
        press(&[0x11, winkey::WIN[0]]);
        assert!(next(500).is_err(), "Windows has its key again");
    }

    #[test]
    fn hears_print_screen_alone() {
        let _keyboard = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
        let (send, pressed) = mpsc::channel();
        let (_held, given) = Shortcuts::new(vec![PRINT], move |i| send.send(i).unwrap()).unwrap();
        assert!(given[0].is_ok(), "{given:?}");
        let _key = PrintKey::new().unwrap();
        press(&[PRINT_KEY]);
        assert_eq!(pressed.recv_timeout(Duration::from_secs(5)), Ok(0));
        // Alt+PrintScreen copies a window.
        press(&[0x12, PRINT_KEY]);
        assert!(pressed.recv_timeout(Duration::from_millis(500)).is_err());
    }
}
