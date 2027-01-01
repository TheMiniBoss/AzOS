//! A window shown small in one of ours, live, by the part of Windows that lays the windows on the screen.
//!
//! Nothing is asked of the app, as for the previews of the taskbar: a browser that is asked to draw itself elsewhere
//! can show old pictures on the screen.

use azos_core::edge::Area;
use azos_core::windows::WindowId;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE, DwmQueryThumbnailSourceSize,
    DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
};
use windows::core::Result;

/// It stays until it is dropped.
pub struct Preview(isize);

impl Preview {
    /// `on` is the `HWND` of the window that shows it.
    pub fn new(of: WindowId, on: isize) -> Result<Preview> {
        // SAFETY: accepts any window, and refuses one that is closed.
        unsafe { DwmRegisterThumbnail(HWND(on as *mut _), HWND(of.0 as *mut _)) }.map(Preview)
    }

    /// Puts it in the middle of `room`, in pixels of the window that shows it. It keeps its shape, and is never larger
    /// than the window.
    pub fn place(&self, room: Area) -> Result<()> {
        // SAFETY: registered in `new`; the structures are locals.
        unsafe {
            let size = DwmQueryThumbnailSourceSize(self.0)?;
            let to = inside((size.cx, size.cy), room);
            let properties = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE,
                rcDestination: RECT {
                    left: to.left,
                    top: to.top,
                    right: to.right,
                    bottom: to.bottom,
                },
                fVisible: true.into(),
                ..Default::default()
            };
            DwmUpdateThumbnailProperties(self.0, &properties)
        }
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        // SAFETY: registered in `new`; refused if one of the windows is gone.
        let _ = unsafe { DwmUnregisterThumbnail(self.0) };
    }
}

fn inside((w, h): (i32, i32), room: Area) -> Area {
    let (w, h) = (f64::from(w.max(1)), f64::from(h.max(1)));
    let (across, down) = (room.right - room.left, room.bottom - room.top);
    let scale = (f64::from(across) / w).min(f64::from(down) / h).min(1.0);
    let (w, h) = ((w * scale).round() as i32, (h * scale).round() as i32);
    let (left, top) = (room.left + (across - w) / 2, room.top + (down - h) / 2);
    Area {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_keeps_its_shape() {
        let area = |left, top, right, bottom| Area {
            left,
            top,
            right,
            bottom,
        };
        let room = area(10, 20, 210, 120);
        assert_eq!(inside((800, 200), room), area(10, 45, 210, 95));
        assert_eq!(inside((500, 1000), room), area(85, 20, 135, 120));
        assert_eq!(inside((40, 20), room), area(90, 60, 130, 80));
    }

    #[test]
    fn refuses_a_closed_window() {
        assert!(Preview::new(WindowId(1), 1).is_err());
    }
}
