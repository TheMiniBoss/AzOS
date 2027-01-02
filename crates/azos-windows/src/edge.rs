//! Keeps an edge of the screen free for a bar, as the taskbar does: a maximized window stops there.
//!
//! Windows forgets it when the window of the bar closes, even after a crash.

use std::ffi::c_void;

use azos_core::edge::{Area, Edge};
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, MonitorFromWindow,
};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowRect, IsWindowVisible, IsZoomed, SPI_SETWORKAREA, SWP_ASYNCWINDOWPOS,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetWindowPos,
    SystemParametersInfoW,
};
use windows::core::{BOOL, Error, Result};

/// A strip kept free until it is dropped.
pub struct Reserved {
    window: HWND,
    edge: Edge,
    given: Option<Area>,
}

impl Reserved {
    /// `window` is the `HWND` of the bar, on the calling thread.
    pub fn new(window: isize, edge: Edge) -> Result<Reserved> {
        let window = HWND(window as *mut c_void);
        // No message: Windows would send it to a window that does not expect it.
        let mut data = data(window);
        // SAFETY: `data` is a local that gives its own size.
        if unsafe { SHAppBarMessage(ABM_NEW, &mut data) } == 0 {
            return Err(Error::new(
                E_FAIL,
                "Windows refused to keep the edge of the screen",
            ));
        }
        Ok(Reserved {
            window,
            edge,
            given: None,
        })
    }

    /// The strip at the very edge of `screen`, over the place the hidden taskbar keeps there. Only the rest is asked
    /// for.
    pub fn place_over(&mut self, screen: Area, height: i32) -> Area {
        let whole = screen.strip(self.edge, height);
        let mut data = self.asked(whole);
        // SAFETY: `data` is a local that gives its own size.
        unsafe { SHAppBarMessage(ABM_QUERYPOS, &mut data) };
        let kept = match self.edge {
            Edge::Top => data.rc.top - screen.top,
            Edge::Bottom => screen.bottom - data.rc.bottom,
        };
        self.place(screen, (height - kept).max(1));
        whole
    }

    fn asked(&self, strip: Area) -> APPBARDATA {
        let mut data = data(self.window);
        data.uEdge = match self.edge {
            Edge::Top => ABE_TOP,
            Edge::Bottom => ABE_BOTTOM,
        };
        data.rc = rect(strip);
        data
    }

    /// Asks for `height` pixels at the edge of `screen`. Returns where they are: beside the taskbar when it
    /// has the same edge. To call again when the screens change.
    pub fn place(&mut self, screen: Area, height: i32) -> Area {
        let mut data = self.asked(screen.strip(self.edge, height));
        // SAFETY: `data` is a local that gives its own size.
        unsafe { SHAppBarMessage(ABM_QUERYPOS, &mut data) };
        // Windows only moves the side at the edge.
        let free = area(data.rc).strip(self.edge, height);
        // Each `ABM_SETPOS` tells every app that the screen changed, us included: only for a real change.
        if let Some(given) = self.given.filter(|g| *g == free) {
            return given;
        }
        data.rc = rect(free);
        // SAFETY: same.
        unsafe { SHAppBarMessage(ABM_SETPOS, &mut data) };
        let given = area(data.rc);
        self.given = Some(given);
        given
    }
}

impl Drop for Reserved {
    fn drop(&mut self) {
        // SAFETY: registered in `new`; does nothing if the window is gone.
        unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(self.window)) };
    }
}

/// What the maximized windows of a screen take.
fn free(screen: Area) -> Option<Area> {
    let mut about = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: reads a local and fills another, which gives its own size.
    unsafe {
        GetMonitorInfoW(
            MonitorFromRect(&rect(screen), MONITOR_DEFAULTTONEAREST),
            &mut about,
        )
    }
    .as_bool()
    .then(|| area(about.rcWork))
}

/// Gives the maximized windows of a screen its bottom too, which the hidden taskbar keeps, but for a line: without it,
/// they would pass for a video on the whole screen. Not a setting: Windows counts again each time the place of a bar
/// changes. To call now and then.
pub fn free_bottom(screen: Area) -> Result<()> {
    let bottom = screen.bottom - 1;
    let Some(now) = free(screen).filter(|now| now.bottom < bottom) else {
        return Ok(());
    };
    let mut wanted = rect(Area { bottom, ..now });
    // Explorer would take it back if it were told.
    let quiet = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    // SAFETY: reads a local during the call, as the callback does.
    unsafe {
        SystemParametersInfoW(SPI_SETWORKAREA, 0, Some((&raw mut wanted).cast()), quiet)?;
        let change = (screen, now.bottom);
        EnumWindows(Some(lengthen), LPARAM(&raw const change as isize))
    }
}

/// A window that is already maximized follows.
unsafe extern "system" fn lengthen(window: HWND, change: LPARAM) -> BOOL {
    let mut at = RECT::default();
    // SAFETY: `change` is the one of `free_bottom`, during its call; the others accept any window.
    unsafe {
        let (screen, before) = *(change.0 as *const (Area, i32));
        if IsWindowVisible(window).as_bool()
            && IsZoomed(window).as_bool()
            && GetWindowRect(window, &mut at).is_ok()
            && MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST)
                == MonitorFromRect(&rect(screen), MONITOR_DEFAULTTONEAREST)
            // Its frame goes past the edges, as much on each side.
            && at.bottom - (screen.left - at.left) == before
        {
            let (width, height) = (
                at.right - at.left,
                at.bottom - at.top + screen.bottom - 1 - before,
            );
            let how = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            let _ = SetWindowPos(window, None, 0, 0, width, height, how);
        }
    }
    true.into()
}

fn data(window: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: window,
        ..Default::default()
    }
}

fn rect(a: Area) -> RECT {
    RECT {
        left: a.left,
        top: a.top,
        right: a.right,
        bottom: a.bottom,
    }
}

fn area(r: RECT) -> Area {
    Area {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA,
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW, WINDOW_EX_STYLE, WS_POPUP,
    };
    use windows::core::w;

    use super::*;

    fn work_area() -> Area {
        let mut free = RECT::default();
        // SAFETY: fills the local `RECT`.
        unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&raw mut free).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        }
        .unwrap();
        area(free)
    }

    #[test]
    fn keeps_the_top_free_then_gives_it_back() {
        if !crate::desktop::is_shown() {
            // Explorer is the one that keeps the edges.
            return;
        }
        // SAFETY: an ordinary hidden window of a class of Windows, destroyed below.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("AzOS edge"),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        // SAFETY: no pointer.
        let (right, bottom) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let screen = Area {
            left: 0,
            top: 0,
            right,
            bottom,
        };
        let before = work_area();
        let mut reserved = Reserved::new(window.0 as isize, Edge::Top).unwrap();
        let given = reserved.place(screen, 40);
        assert_eq!(given.bottom - given.top, 40);
        assert_eq!(work_area().top, before.top + 40);
        assert_eq!(
            reserved.place(screen, 40),
            given,
            "the same place when nothing changed"
        );
        drop(reserved);
        assert_eq!(work_area(), before);

        // Over the taskbar, which keeps its place: together, they take the height asked for.
        let mut reserved = Reserved::new(window.0 as isize, Edge::Bottom).unwrap();
        let given = reserved.place_over(screen, 88);
        assert_eq!((given.top, given.bottom), (bottom - 88, bottom));
        assert_eq!(work_area().bottom, bottom - 88);
        drop(reserved);
        assert_eq!(work_area(), before);
        // SAFETY: ours.
        unsafe { DestroyWindow(window) }.unwrap();
    }
}
