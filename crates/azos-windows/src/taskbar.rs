//! The taskbars of Windows, hidden while AzOS takes their place.
//!
//! No setting changes: Explorer shows them again when it restarts, and they keep their edge of the screen meanwhile.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, IsWindowVisible, SW_HIDE, SW_SHOWNA, ShowWindowAsync,
};
use windows::core::w;

/// One on each screen, or only on the main one: the choice of the user in the settings of Windows.
fn windows() -> Vec<HWND> {
    let mut found = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut last = None;
        // SAFETY: constant texts; a window that has just closed only ends the search.
        while let Ok(window) = unsafe { FindWindowExW(None, last, class, None) } {
            found.push(window);
            last = Some(window);
        }
    }
    found
}

fn visible(window: HWND) -> bool {
    // SAFETY: accepts any window.
    unsafe { IsWindowVisible(window) }.as_bool()
}

/// Whether there is one on screen.
pub fn is_shown() -> bool {
    windows().into_iter().any(visible)
}

/// Does nothing for those that are already so.
pub fn show(shown: bool) {
    for window in windows().into_iter().filter(|w| visible(*w) != shown) {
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
