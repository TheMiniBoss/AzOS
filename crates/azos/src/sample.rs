//! Sample data where there is no Windows, to see and test the views.

use azos_core::apps::{App, Icon};
use azos_core::clock::Clock;
use azos_core::dock::Click;
use azos_core::status::{Battery, Network, Sound, Status};
use azos_core::windows::{Snapshot, Window, WindowId};
use veka::prelude::*;

use crate::desktop::Desktop;
use crate::theme;

pub fn start(desktop: &Shared<Desktop>) {
    let names = [
        "Calculator",
        "Calendar",
        "Discord",
        "File Explorer",
        "Firefox",
        "Mail",
        "Notepad",
        "Paint",
        "Photos",
        "Settings",
        "Spotify",
        "Steam",
        "Terminal",
        "Visual Studio Code",
        "Weather",
    ];
    let window = |id: isize, program: &str, title: &str| Window {
        id: WindowId(id),
        title: title.into(),
        process: 1,
        program: Some(format!("C:\\{program}.exe")),
        app_id: None,
        minimized: false,
    };
    desktop.update(|d| {
        for (i, name) in names.iter().enumerate() {
            d.add_icon((*name).into(), icon(i));
        }
        d.apps = names
            .map(|name| App {
                id: name.into(),
                name: name.into(),
                program: Some(format!("C:\\{name}.exe")),
            })
            .into();
        d.windows.update(Snapshot {
            windows: vec![
                window(1, "Firefox", "Veka"),
                window(2, "Notepad", "Notes"),
                window(3, "Firefox", "AzOS"),
                window(4, "Terminal", "cargo"),
            ],
            active: Some(WindowId(1)),
        });
        d.status = Some(Status {
            sound: Some(Sound {
                volume: 42,
                muted: false,
            }),
            network: Network::Internet,
            battery: Battery::from_raw(0, 0, 80, 7200),
        });
        d.clock = Clock {
            weekday: 5,
            day: 1,
            month: 1,
            hour: 9,
            minute: 41,
        };
    });
}

/// A round square of one color.
fn icon(i: usize) -> Icon {
    const SIDE: i32 = 96;
    let color = [
        [10, 120, 255],
        [255, 122, 26],
        [155, 59, 240],
        [18, 180, 120],
        [240, 70, 90],
    ][i % 5];
    let pixel = |x: i32, y: i32| {
        let past = |v: i32| (v - SIDE / 2).abs() - (SIDE / 2 - 24);
        let (dx, dy) = (past(x).max(0), past(y).max(0));
        let inside = dx * dx + dy * dy <= 22 * 22;
        [color[0], color[1], color[2], if inside { 255 } else { 0 }]
    };
    Icon {
        width: SIDE as u32,
        height: SIDE as u32,
        rgba: (0..SIDE)
            .flat_map(|y| (0..SIDE).flat_map(move |x| pixel(x, y)))
            .collect(),
    }
}

pub fn place(screens: &[Screen]) {
    if let Some(s) = screens.iter().find(|s| s.primary) {
        let (f, w) = (s.frame, s.work_area);
        set_window_frame_on("launcher", s, theme::launcher_frame(w));
        set_window_frame_on("bar", s, Rect::new(f.x(), f.y(), f.width(), theme::BAR));
        set_window_frame_on(
            "dock",
            s,
            Rect::new(f.x(), w.max_y() - theme::DOCK, f.width(), theme::DOCK),
        );
    }
}

pub fn stop() {}

pub fn quit() {
    veka::ui::views::quit_app();
}

pub fn set_muted(muted: bool) {
    println!("mute: {muted}");
}

pub fn click(click: Click) {
    println!("{click:?}");
}

pub fn close(windows: &[WindowId]) {
    println!("close: {windows:?}");
}

pub fn launch(app: &str) {
    println!("launch: {app}");
}
