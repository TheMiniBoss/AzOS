//! The picture of a window, small, even under other windows.

use azos_core::apps::Icon;
use azos_core::windows::WindowId;
use windows::Win32::Foundation::{E_FAIL, HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{HALFTONE, SRCCOPY, SetStretchBltMode, StretchBlt};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsHungAppWindow, IsIconic};
use windows::core::{Error, Result};

use crate::canvas::Canvas;

/// Also what the graphics card draws, as in browsers. Without it, they come out black.
const RENDERED: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);

/// The window as it is now, in `most` pixels. An error for one that is minimized or no longer answers. Waits for the
/// app: not on the thread of the interface.
pub fn picture(window: WindowId, most: (u32, u32)) -> Result<Icon> {
    let hwnd = HWND(window.0 as *mut _);
    // SAFETY: accept any window; the rectangles are locals of the size given.
    let (whole, seen) = unsafe {
        if IsIconic(hwnd).as_bool() || IsHungAppWindow(hwnd).as_bool() {
            return Err(Error::new(E_FAIL, "the window has no picture now"));
        }
        let mut whole = RECT::default();
        GetWindowRect(hwnd, &mut whole)?;
        // Without the invisible edges that serve to resize it.
        let mut seen = whole;
        let bounds = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut seen).cast(),
            size_of::<RECT>() as u32,
        );
        (whole, if bounds.is_ok() { seen } else { whole })
    };
    let large = Canvas::new(whole.right - whole.left, whole.bottom - whole.top)?;
    let (w, h) = ((seen.right - seen.left).max(1), (seen.bottom - seen.top).max(1));
    let scale = (f64::from(most.0) / f64::from(w))
        .min(f64::from(most.1) / f64::from(h))
        .min(1.0);
    let small = |side: i32| ((f64::from(side) * scale).round() as i32).max(1);
    let little = Canvas::new(small(w), small(h))?;
    // SAFETY: both canvases live until the end.
    let drawn = unsafe {
        SetStretchBltMode(little.dc, HALFTONE);
        PrintWindow(hwnd, large.dc, RENDERED).as_bool()
            && StretchBlt(
                little.dc,
                0,
                0,
                small(w),
                small(h),
                Some(large.dc),
                seen.left - whole.left,
                seen.top - whole.top,
                w,
                h,
                SRCCOPY,
            )
            .as_bool()
    };
    if drawn {
        Ok(little.picture())
    } else {
        Err(Error::new(E_FAIL, "the window cannot be read"))
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP, WS_VISIBLE,
    };
    use windows::core::w;

    use super::*;

    #[test]
    fn gives_a_small_picture_of_a_window() {
        // SAFETY: an ordinary window of a class of Windows, destroyed below.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("AzOS preview"),
                WS_POPUP | WS_VISIBLE,
                10,
                10,
                400,
                200,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let picture = picture(WindowId(window.0 as isize), (100, 100)).unwrap();
        assert_eq!((picture.width, picture.height), (100, 50));
        // The plain background of this class.
        assert!(picture.rgba.chunks_exact(4).any(|p| p[..3] != [0, 0, 0]));
        // SAFETY: ours.
        unsafe { DestroyWindow(window) }.unwrap();
        assert!(super::picture(WindowId(window.0 as isize), (100, 100)).is_err());
    }
}
