//! The taskbar of Windows on the main screen, hidden while AzOS takes its place.
//!
//! No setting changes: Explorer shows it again when it restarts, and it keeps its edge of the screen meanwhile.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsWindowVisible, SW_HIDE, SW_SHOWNA, ShowWindowAsync,
};
use windows::core::w;

fn window() -> Option<HWND> {
    // SAFETY: constant texts.
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.ok()
}

pub fn is_shown() -> bool {
    // SAFETY: accepts any window.
    window().is_some_and(|w| unsafe { IsWindowVisible(w) }.as_bool())
}

/// Does nothing when there is none, or when it is already so.
pub fn show(shown: bool) {
    if let Some(window) = window()
        && is_shown() != shown
    {
        // Not `ShowWindow`, which waits for Explorer, even when it is stuck.
        // SAFETY: accepts any window.
        let _ = unsafe { ShowWindowAsync(window, if shown { SW_SHOWNA } else { SW_HIDE }) };
    }
}

#[cfg(test)]
mod tests {
    use std::thread::sleep;
    use std::time::Duration;

    use super::*;

    #[test]
    fn hides_then_comes_back() {
        if !is_shown() {
            // No Explorer here.
            return;
        }
        let becomes = |shown| {
            show(shown);
            (0..50).any(|_| {
                sleep(Duration::from_millis(100));
                is_shown() == shown
            })
        };
        let hidden = becomes(false);
        assert!(becomes(true), "it comes back");
        assert!(hidden, "it hides");
    }
}
