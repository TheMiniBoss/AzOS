//! Shortcuts that work in every app.

use std::sync::mpsc;

use azos_core::shortcuts::Shortcut;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
    UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, WM_HOTKEY};
use windows::core::Result;

use crate::thread::Loop;

/// Holds shortcuts until it is dropped.
pub struct Shortcuts {
    _thread: Loop,
}

impl Shortcuts {
    /// `on_press` is called on a thread of its own with the index of the shortcut in `shortcuts`. Also
    /// returns, for each one, whether Windows gave it: another app may already have it.
    pub fn new(
        shortcuts: Vec<Shortcut>,
        on_press: impl FnMut(usize) + Send + 'static,
    ) -> Result<(Shortcuts, Vec<Result<()>>)> {
        let (send, given) = mpsc::channel();
        let thread = Loop::start("AzOS shortcuts", move |ready| {
            listen(&shortcuts, on_press, &send, ready);
        })?;
        // All sent before `start` returned; the thread keeps its sender, so `iter` would wait for ever.
        Ok((Shortcuts { _thread: thread }, given.try_iter().collect()))
    }
}

fn listen(
    shortcuts: &[Shortcut],
    mut on_press: impl FnMut(usize),
    given: &mpsc::Sender<Result<()>>,
    ready: &mpsc::Sender<Result<u32>>,
) {
    let mut message = MSG::default();
    // SAFETY: only makes the message queue of this thread.
    let _ = unsafe { PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE) };
    for (id, shortcut) in (0..).zip(shortcuts) {
        // SAFETY: no window: the presses come to this thread.
        let result = unsafe { RegisterHotKey(None, id, modifiers(shortcut), shortcut.key.into()) };
        let _ = given.send(result);
    }
    // SAFETY: no argument.
    let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
    // SAFETY: an ordinary message loop on local data. 0 is `WM_QUIT`, -1 an error.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        if message.message == WM_HOTKEY && message.wParam.0 < shortcuts.len() {
            on_press(message.wParam.0);
        }
    }
    for (id, _) in (0..).zip(shortcuts) {
        // SAFETY: fails without harm for one that Windows refused.
        let _ = unsafe { UnregisterHotKey(None, id) };
    }
}

fn modifiers(shortcut: &Shortcut) -> HOT_KEY_MODIFIERS {
    [
        (shortcut.ctrl, MOD_CONTROL),
        (shortcut.alt, MOD_ALT),
        (shortcut.shift, MOD_SHIFT),
        (shortcut.win, MOD_WIN),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .fold(MOD_NOREPEAT, |all, (_, one)| all | one)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
        VIRTUAL_KEY,
    };

    use super::*;

    /// For one test at a time: they all type on the same one.
    pub(crate) static KEYBOARD: Mutex<()> = Mutex::new(());

    pub(crate) fn press(keys: &[u16]) {
        let input = |key: u16, flags: KEYBD_EVENT_FLAGS| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(key),
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        let down = keys.iter().map(|&k| input(k, KEYBD_EVENT_FLAGS(0)));
        let up = keys.iter().rev().map(|&k| input(k, KEYEVENTF_KEYUP));
        let all: Vec<INPUT> = down.chain(up).collect();
        // SAFETY: keyboard inputs, with their size.
        let sent = unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
        assert_eq!(sent as usize, all.len());
    }

    #[test]
    fn hears_a_shortcut_and_gives_it_back() {
        let _keyboard = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
        let shortcut: Shortcut = "Ctrl+Alt+F23".parse().unwrap();
        let (send, pressed) = mpsc::channel();
        let (held, given) = Shortcuts::new(vec![shortcut], move |i| send.send(i).unwrap()).unwrap();
        assert!(given[0].is_ok(), "{given:?}");

        let (_, again) = Shortcuts::new(vec![shortcut], |_| {}).unwrap();
        assert!(again[0].is_err(), "two owners for one shortcut");

        press(&[0x11, 0x12, shortcut.key]);
        assert_eq!(pressed.recv_timeout(Duration::from_secs(5)), Ok(0));

        drop(held);
        let (_, free) = Shortcuts::new(vec![shortcut], |_| {}).unwrap();
        assert!(free[0].is_ok(), "{free:?}");
    }
}
