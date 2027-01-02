//! Sample data where there is no Windows, to see and test the views.

use azos_core::apps::{App, Icon};
use azos_core::buttons::{Buttons, Kind, SIDE};
use azos_core::clock::Clock;
use azos_core::dock::Click;
use azos_core::edge::Edge;
use azos_core::status::{Battery, Network, Sound, Status};
use azos_core::windows::{Snapshot, Window, WindowId};
use veka::prelude::*;

use crate::desktop::{Behind, Desktop, image, keep, on_main, saved_pins, saved_taskbar, saved_win_key};
use crate::place;

pub fn start(desktop: &Shared<Desktop>) {
    keep(desktop);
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
        d.pins = saved_pins().or(Some(vec![
            "File Explorer".into(),
            "Mail".into(),
            "Spotify".into(),
        ]));
        d.update = std::env::var_os("AZOS_UPDATE").is_some();
        d.win_key = saved_win_key();
        d.taskbar = Some(saved_taskbar());
        d.clock = Clock {
            weekday: 5,
            day: 1,
            month: 1,
            hour: 9,
            minute: 41,
        };
    });
}

/// A round square with a simple drawing.
fn icon(i: usize) -> Icon {
    const SIDE: i32 = 128;
    let (top, bottom) = [
        ([90, 200, 255], [10, 100, 240]),
        ([255, 190, 80], [250, 100, 30]),
        ([200, 130, 255], [110, 50, 220]),
        ([110, 230, 170], [10, 150, 100]),
        ([255, 130, 140], [225, 40, 80]),
    ][i % 5];
    let pixel = |x: i32, y: i32| {
        let past = |v: i32| (v - SIDE / 2).abs() - (SIDE / 2 - 32);
        let (dx, dy) = (past(x).max(0), past(y).max(0));
        let inside = dx * dx + dy * dy <= 30 * 30;
        let (cx, cy) = (x - SIDE / 2, y - SIDE / 2);
        let far = cx * cx + cy * cy;
        let drawn = match i % 4 {
            0 => far < 30 * 30 && far > 18 * 18,
            1 => cx.abs() < 30 && cy.abs() < 30 && (cy + 30) % 22 < 12,
            2 => cx > -18 && cx < 30 && cy.abs() * 3 < (30 - cx) * 2,
            _ => cx.abs() < 32 && cy.abs() < 22,
        };
        let c = |n: usize| (top[n] * (SIDE - y) + bottom[n] * y) / SIDE;
        let c = |n: usize| if drawn { 245 } else { c(n) as u8 };
        [c(0), c(1), c(2), if inside { 255 } else { 0 }]
    };
    picture(SIDE, SIDE, pixel)
}

fn picture(width: i32, height: i32, pixel: impl Fn(i32, i32) -> [u8; 4]) -> Icon {
    Icon {
        width: width as u32,
        height: height as u32,
        rgba: (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| pixel(x, y))
            .collect(),
    }
}

/// The picture named by `AZOS_WALLPAPER`, or plain colors.
pub fn behind_panel(rank: usize) -> Option<Behind> {
    let named = std::env::var_os("AZOS_WALLPAPER").and_then(|path| std::fs::read(path).ok());
    let plain = || {
        image(picture(64, 40, |x, y| {
            [(40 + 2 * x) as u8, (70 + 3 * y) as u8, 190, 255]
        }))
    };
    let picture = named
        .and_then(|bytes| ImageData::decode(&bytes).ok())
        .or_else(plain)?;
    Some((picture, place::of(rank)?.screen.frame))
}

pub fn show_live(_: WindowId, _: usize, _: Rect) {}

pub fn keep_live(_: &[WindowId]) {}

/// Veka captures nothing here.
pub fn is_live(_: &Screen) -> bool {
    false
}

pub fn cover_buttons(_: &[String], left: bool) {
    let drawn = move |slot: usize, color, active| Buttons {
        window: WindowId(slot as isize + 1),
        title: (left && slot != 1).then(|| "Untitled - Notepad".into()),
        width: if left && slot != 1 { 480.0 } else { 138.0 },
        parts: if left && slot != 1 {
            [Kind::Close, Kind::Minimize, Kind::Zoom]
                .map(|kind| (kind, SIDE))
                .into()
        } else {
            [Kind::Minimize, Kind::Zoom, Kind::Close]
                .map(|kind| (kind, 46.0))
                .into()
        },
        height: 30.0,
        above: 0.0,
        maximized: slot == 2,
        active,
        color,
    };
    on_main(move |desktop| {
        desktop.update(|d| {
            d.buttons[0] = Some(drawn(0, [32, 32, 32], true));
            d.buttons[1] = Some(drawn(1, [243, 243, 243], false));
            d.buttons[2] = Some(drawn(2, [200, 222, 255], true));
        })
    });
}

pub fn uncover_buttons() {}

pub fn minimize(window: WindowId) {
    println!("minimize: {window:?}");
}

pub fn grab(window: WindowId) {
    println!("grab: {window:?}");
}

pub fn menu(window: WindowId) {
    println!("menu: {window:?}");
}

pub fn zoom(window: WindowId) {
    println!("zoom: {window:?}");
}

pub fn close_outside() {}

pub fn use_win_key(on: bool) {
    println!("Windows key: {on}");
}

pub fn replace_taskbar(on: bool) {
    println!("taskbar: {}", !on);
}

/// The strip along the edge of a screen.
pub fn reserve(screen: &Screen, _: &str, edge: Edge, height: f32) -> Rect {
    let f = screen.frame;
    let y = match edge {
        Edge::Top => f.y(),
        Edge::Bottom => f.max_y() - height,
    };
    on_main(|desktop| {
        desktop.update(|d| {
            for (rank, place) in place::all().into_iter().enumerate() {
                d.wallpapers
                    .extend(behind_panel(rank).map(|b| (place.screen.id, b)));
            }
        })
    });
    Rect::new(f.x(), y, f.width(), height)
}

pub fn release(_: &str) {}

pub fn uncover() {}

pub enum Power {
    Lock,
    Restart,
    Off,
}

pub fn power(action: Power) {
    let name = match action {
        Power::Lock => "lock",
        Power::Restart => "restart",
        Power::Off => "off",
    };
    println!("power: {name}");
}

pub fn user() -> String {
    "TheMiniBoss".into()
}

pub fn set_volume(volume: u8) {
    println!("volume: {volume}");
}

pub fn stop() {}

pub fn update() {
    println!("update");
}

pub fn code() -> i32 {
    0
}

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
