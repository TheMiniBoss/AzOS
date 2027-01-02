//! Sample data where there is no Windows, to see and test the views.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use azos_core::apps::{App, Icon, with_ours};
use azos_core::buttons::{Buttons, Kind, SIDE};
use azos_core::clock::Clock;
use azos_core::dock::Click;
use azos_core::edge::{Area, Edge};
use azos_core::files::{Entry, Job, Moment};
use azos_core::media::{Can, Media, Order};
use azos_core::music::{Ask as ToPlayer, Song, Told};
use azos_core::notifications::{Ask, Note};
use azos_core::settings::{
    Change, Computer, Devices, Display, Drive, From, Idle, Keys, Mode, Pointer, Power as Idles, Program,
    Settings, Startup,
};
use azos_core::status::{Battery, Network, Sound, Status};
use azos_core::tasks::{Process, Reading};
use azos_core::windows::{Snapshot, Window, WindowId};
use veka::prelude::*;

use crate::desktop::{
    Behind, Desktop, Panel, image, keep, on_main, play, saved_pins, saved_taskbar, saved_win_key,
};
use crate::{hiding, notices, place, settings, tasks};

pub fn start(desktop: &Shared<Desktop>) {
    keep(desktop);
    let names = [
        "Camera",
        "Calendar",
        "Discord",
        "File Explorer",
        "Firefox",
        "Mail",
        "Notepad",
        "Sketch",
        "Spotify",
        "Steam",
        "Console",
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
        let apps = names.map(|name| App {
            id: name.into(),
            name: name.into(),
            program: Some(format!("C:\\{name}.exe")),
        });
        d.apps = with_ours(apps.into(), None);
        d.windows.update(Snapshot {
            windows: vec![
                window(1, "Firefox", "Veka"),
                window(2, "Notepad", "Notes"),
                window(3, "Firefox", "AzOS"),
                window(4, "Console", "cargo"),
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
            year: 2027,
            hour: 9,
            minute: 41,
        };
    });
    let media = Media {
        title: "A song with quite a long title".into(),
        artist: "Somebody".into(),
        cover: Some(icon(3)),
        playing: true,
        can: Can {
            previous: true,
            toggle: true,
            next: true,
        },
    };
    play(desktop, Some(media));
    notices::told(desktop, sample_notices());
}

/// As many as `AZOS_NOTICES` says; none when Windows does not allow it.
fn sample_notices() -> Option<Vec<Note>> {
    let count = std::env::var("AZOS_NOTICES").map_or(Some(0), |n| n.parse().ok())?;
    let at = Clock {
        weekday: 5,
        day: 1,
        month: 1,
        year: 2027,
        hour: 9,
        minute: 12,
    };
    let note = |id: u32| {
        let name = ["Mail", "Weather", "Spotify"][id as usize % 3];
        let (title, text) = [
            (
                "Somebody wrote to you",
                "Are we still on for lunch tomorrow? I found a place with quite a long name",
            ),
            ("Rain in an hour", ""),
            ("New this week", "Your mix is ready"),
        ][id as usize % 3];
        Note::new(
            id,
            (name.into(), name.into()),
            vec![title.into(), text.into()],
            at,
        )
    };
    Some((0..count).map(note).collect())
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

pub fn blurred(rank: usize) -> Option<Behind> {
    behind_panel(rank)
}

pub fn size(window: WindowId) -> Option<(f32, f32)> {
    [(1600.0, 1000.0), (700.0, 620.0), (1200.0, 700.0)]
        .get(window.0 as usize % 4)
        .copied()
}

pub fn show_live(_: &'static str, _: WindowId, _: usize, _: Rect) {}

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

pub fn press(window: WindowId) {
    println!("press: {window:?}");
}

pub fn drag(window: WindowId) {
    println!("drag: {window:?}");
}

pub fn let_go(window: WindowId) {
    println!("release: {window:?}");
}

pub fn menu(window: WindowId) {
    println!("menu: {window:?}");
}

pub fn zoom(window: WindowId) {
    println!("zoom: {window:?}");
}

pub fn close_outside(_: Option<Panel>) {}

/// A computer with a bit of everything.
pub fn read_settings() {
    let choices = |names: &[&str]| Devices {
        all: names.iter().map(|n| ((*n).into(), (*n).into())).collect(),
        used: names.first().map(|n| (*n).into()),
    };
    let mode = |width, height, rate| Mode { width, height, rate };
    let startup = |name: &str, on, from| Startup {
        name: name.into(),
        on,
        from,
    };
    let program = |name: &str, publisher: &str, megabytes: u64| Program {
        name: name.into(),
        publisher: publisher.into(),
        version: "4.2.0".into(),
        size: Some(megabytes << 20),
        uninstall: format!("{name}.exe /S"),
    };
    let idle = |screen, sleep| Idle { screen, sleep };
    let drive = |letter: &str, name: &str, size: u64, free: u64| Drive {
        letter: letter.into(),
        name: name.into(),
        size: size << 30,
        free: free << 30,
    };
    let now = Settings {
        dark: false,
        transparency: true,
        wallpaper: Some(r"C:\Pictures\Waves.jpg".into()),
        speakers: choices(&["Speakers (Realtek Audio)", "Headphones (Bluetooth)"]),
        microphones: choices(&["Microphone Array (Realtek Audio)"]),
        displays: vec![Display {
            id: "1".into(),
            name: "Display 1".into(),
            mode: mode(2560, 1440, 144),
            modes: vec![
                mode(2560, 1440, 144),
                mode(2560, 1440, 60),
                mode(1920, 1080, 144),
                mode(1280, 720, 60),
            ],
        }],
        pointer: Pointer {
            speed: 10,
            precise: true,
            left_handed: false,
            lines: 3,
        },
        keys: Keys { delay: 1, speed: 31 },
        power: Some(Idles {
            plugged: idle(10, 30),
            battery: idle(3, 10),
        }),
        drives: vec![drive("C:", "", 476, 121), drive("D:", "Games", 1863, 40)],
        startup: vec![
            startup("Discord", true, From::Registry),
            startup("Notes.lnk", false, From::Folder),
            startup("SecurityHealth", true, From::Everyone),
        ],
        programs: vec![
            program("Firefox", "Mozilla", 240),
            program("Steam", "Valve Corporation", 1300),
            program("Visual Studio Code", "Microsoft Corporation", 410),
        ],
        computer: Computer {
            name: "AZOS-PC".into(),
            processor: "AMD Ryzen 7 7800X3D 8-Core Processor".into(),
            memory: 32 << 30,
            windows: "Windows 11 (build 26200), 25H2".into(),
        },
    };
    on_main(move |desktop| {
        // The changes stay.
        if desktop.with(|d| d.settings.windows.is_none()) {
            settings::show(desktop, now);
        }
    });
}

pub fn change(change: Change) {
    println!("{change:?}");
}

pub fn open_page(page: &'static str) {
    println!("page: {page}");
}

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

pub fn along(screen: &Screen, name: &str, height: f32) -> Rect {
    reserve(screen, name, Edge::Bottom, height)
}

/// The rank of the screen whose edge has the pointer is in the file that `AZOS_EDGE` names.
pub fn watch_edge() {
    let Some(file) = std::env::var_os("AZOS_EDGE") else {
        return;
    };
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let near = std::fs::read_to_string(&file)
                .ok()
                .and_then(|n| n.trim().parse().ok());
            on_main(move |desktop| hiding::near(desktop, near));
        }
    });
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

pub fn ask_notices(ask: Ask) {
    println!("{ask:?}");
}

pub fn ask(order: Order) {
    println!("{order:?}");
}

pub fn click(click: Click) {
    println!("{click:?}");
}

pub fn close(windows: &[WindowId]) {
    println!("close: {windows:?}");
}

// The tasks: made up, and they end for real

#[derive(Default)]
pub struct Reader(u64);

static GONE: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

impl Reader {
    pub fn read(&mut self) -> Result<Reading, String> {
        const SECOND: u64 = 10_000_000;
        self.0 += 1;
        let turn = self.0;
        let wave = |i: u64| 20 + (turn * (i + 3) * 7) % 60;
        let gone = GONE.lock().unwrap();
        let processes = [
            "chrome", "chrome", "chrome", "notepad", "code", "music", "csrss", "svchost", "svchost",
        ];
        Ok(Reading {
            at: turn * SECOND,
            cores: 8,
            processes: (0..)
                .zip(processes)
                .filter(|(i, _)| !gone.contains(i))
                .map(|(i, name)| Process {
                    id: i,
                    started: 1,
                    name: format!("{name}.exe"),
                    program: (name != "csrss").then(|| format!("/apps/{name}.exe")),
                    busy: (1..=turn)
                        .map(|t| (t * u64::from(i + 1) * 13 % 40) * SECOND / 50)
                        .sum(),
                    memory: (u64::from(9 - i) * 90) << 20,
                })
                .collect(),
            idle: (1..=turn).map(|t| (30 + t * 17 % 60) * 8 * SECOND / 100).sum(),
            memory: 16 << 30,
            memory_free: (10 << 30) - wave(2) * (20 << 20),
            received: (1..=turn).map(|t| (t * 31 % 50) * 90_000).sum(),
            sent: (1..=turn).map(|t| (t * 17 % 50) * 30_000).sum(),
        })
    }
}

pub fn program_title(program: &str) -> Option<String> {
    program.contains("chrome").then(|| "Google Chrome".into())
}

pub fn end_processes(processes: Vec<(u32, i64)>) {
    println!("end: {processes:?}");
    // As Windows with a program of the system.
    if processes.iter().any(|(id, _)| *id >= 6) {
        return tasks::ended(Err("Access is denied.".into()));
    }
    GONE.lock().unwrap().extend(processes.iter().map(|(id, _)| id));
    tasks::ended(Ok(()));
}

// The files: the real ones of the folder in `HOME`

pub fn places() -> [Option<PathBuf>; 7] {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let within = |name: &str| Some(home.as_ref()?.join(name));
    let [desktop, documents, downloads, pictures, music, videos] =
        ["Desktop", "Documents", "Downloads", "Pictures", "Music", "Videos"].map(within);
    [
        home.clone(),
        desktop,
        documents,
        downloads,
        pictures,
        music,
        videos,
    ]
}

pub fn drives() -> Vec<Drive> {
    vec![Drive {
        letter: "/".into(),
        name: "System".into(),
        size: 1 << 40,
        free: 300 << 30,
    }]
}

pub fn why(error: &std::io::Error) -> String {
    error.to_string()
}

pub fn read_folder(path: &Path) -> Result<Vec<Entry>, String> {
    let entry = |entry: std::io::Result<std::fs::DirEntry>| {
        let entry = entry.ok()?;
        let (facts, name) = (
            entry.metadata().ok()?,
            entry.file_name().to_string_lossy().into_owned(),
        );
        Some(Entry {
            hidden: name.starts_with('.'),
            path: entry.path(),
            folder: facts.is_dir(),
            size: facts.is_file().then_some(facts.len()),
            changed: Some(Moment {
                year: 2027,
                month: 1,
                day: 1 + (facts.len() % 28) as u16,
                hour: 9,
                minute: 41,
            }),
            name,
        })
    };
    let entries = std::fs::read_dir(path).map_err(|e| e.to_string())?;
    Ok(entries.filter_map(entry).collect())
}

pub fn file_picture(path: &Path) -> Option<Icon> {
    path.extension()
        .map(|e| icon(e.len() + usize::from(e.as_encoded_bytes()[0])))
}

pub fn read_picture(path: &Path) -> Result<(Icon, (u32, u32)), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let read = ImageData::decode(&bytes)?;
    let icon = Icon {
        width: read.width,
        height: read.height,
        rgba: read.pixels.to_vec(),
    };
    Ok((icon, (read.width, read.height)))
}

/// The time of the computer, but not its date.
pub fn clock() -> Clock {
    let passed = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
    let minutes = passed.as_secs() / 60;
    Clock {
        // The first day was a Thursday.
        weekday: ((minutes / 1440 + 4) % 7) as u16,
        hour: (minutes / 60 % 24) as u16,
        minute: (minutes % 60) as u16,
        ..Clock::default()
    }
}

pub fn ring(on: bool) {
    println!("ring: {on}");
}

pub fn pointed() -> usize {
    0
}

/// The colors of the sample, with two windows.
pub fn still(screen: &Screen) -> Option<(Icon, Vec<Area>)> {
    let side = |points: f32| (points * screen.scale).round() as i32;
    let (width, height) = (side(screen.frame.width()), side(screen.frame.height()));
    let window = |left, top, right, bottom| Area {
        left: width * left / 10,
        top: height * top / 10,
        right: width * right / 10,
        bottom: height * bottom / 10,
    };
    let windows = vec![window(1, 2, 5, 7), window(4, 1, 9, 6)];
    let all = windows.clone();
    let drawn = picture(width, height, move |x, y| {
        let inside = |w: &Area| (w.left..w.right).contains(&x) && (w.top..w.bottom).contains(&y);
        match all.iter().position(inside) {
            Some(i) => [250 - 60 * i as u8, 250, (x / 8 % 250) as u8, 255],
            None => [40, (y / 8 % 250) as u8, 190, 255],
        }
    });
    Some((drawn, windows))
}

pub fn owner(_: &str) -> Option<isize> {
    None
}

/// Not a real PNG: only to see where it goes.
pub fn keep_still(picture: &Icon, _: Option<isize>) -> Result<PathBuf, String> {
    let [_, _, _, _, pictures, ..] = places();
    let folder = pictures.ok_or("no Pictures folder")?.join("Screenshots");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let name = azos_core::capture::name(&Clock::default());
    let path = folder.join(format!("{name}.png"));
    std::fs::write(&path, format!("{} x {}", picture.width, picture.height)).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn open_file(path: PathBuf) {
    println!("open: {}", path.display());
}

pub fn open_file_with(path: PathBuf) {
    println!("open with: {}", path.display());
}

pub fn reveal(path: PathBuf) {
    println!("reveal: {}", path.display());
}

pub fn work(job: Job, _: &str, done_with: fn(Result<(), String>)) {
    println!("{job:?}");
    let named = |file: &Path, to: &Path| to.join(file.file_name().unwrap_or_default());
    let done = match job {
        Job::Copy(files, to) => files
            .iter()
            .try_for_each(|f| std::fs::copy(f, named(f, &to)).map(|_| ())),
        Job::Move(files, to) => files.iter().try_for_each(|f| std::fs::rename(f, named(f, &to))),
        Job::Recycle(files) => {
            let bin = std::env::temp_dir().join("azos-bin");
            let _ = std::fs::create_dir_all(&bin);
            files.iter().try_for_each(|f| std::fs::rename(f, named(f, &bin)))
        }
        Job::Rename(file, name) => std::fs::rename(&file, file.with_file_name(name)),
        Job::NewFolder(within, name) => std::fs::create_dir(within.join(name)),
    };
    done_with(done.map_err(|e| e.to_string()));
}

thread_local! {
    static COPIED: RefCell<Option<(Vec<PathBuf>, bool)>> = const { RefCell::new(None) };
}

pub fn copy_files(paths: &[PathBuf], cut: bool, _: &str) {
    COPIED.set(Some((paths.to_vec(), cut)));
}

pub fn copied_files() -> Option<(Vec<PathBuf>, bool)> {
    COPIED.with_borrow(Clone::clone)
}

pub fn forget_files() {
    COPIED.set(None);
}

/// Named by its file, `Artist - Title.mp3`, and its folder.
pub fn song(path: &Path) -> Song {
    let mut song = Song::of(path);
    if let Some((artist, title)) = song.title.clone().split_once(" - ") {
        (song.artist, song.title) = (artist.into(), title.into());
        song.album = path
            .parent()
            .and_then(Path::file_name)
            .map_or(String::new(), |name| name.to_string_lossy().into_owned());
        song.length = 20_000 + 7_000 * song.title.len() as u64;
    }
    song
}

/// Plays without a sound. A file called "broken" does not play.
pub fn player(tell: impl Fn(u64, Told) + Send + 'static) -> mpsc::Sender<ToPlayer> {
    const STEP: u64 = 250;
    let (ask, asked) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut number, mut at, mut length, mut playing) = (0, 0, 0, false);
        loop {
            match asked.recv_timeout(std::time::Duration::from_millis(STEP)) {
                Ok(ToPlayer::Open(to, song)) => {
                    (number, at, length, playing) = (to, 0, song.length.max(60_000), true);
                    if song.title.contains("broken") {
                        playing = false;
                        tell(
                            number,
                            Told::Failed("Windows cannot play this kind of file.".into()),
                        );
                    }
                }
                Ok(ToPlayer::Play(on)) => playing = on,
                Ok(ToPlayer::Seek(to)) => at = to.min(length),
                Ok(ask) => println!("player: {ask:?}"),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) if playing => {
                    at += STEP;
                    if at >= length {
                        (at, playing) = (length, false);
                        tell(number, Told::Ended);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
            }
            tell(number, Told::At { at, length, playing });
        }
    });
    ask
}

/// A picture that stays still.
pub struct Film {
    image: ImageData,
    pub size: (u32, u32),
}

impl Film {
    pub fn image(&self) -> ImageData {
        self.image.clone()
    }

    pub fn error(&self) -> Option<String> {
        None
    }
}

pub fn fill_screen(_: bool) {}

pub fn video_player(
    _: &str,
    show: impl Fn(Result<Film, String>) + Send + 'static,
    tell: impl Fn(u64, Told) + Send + 'static,
) -> mpsc::Sender<ToPlayer> {
    const SIZE: (u32, u32) = (640, 272);
    let part = |n: u32, of: u32| (n * 255 / of) as u8;
    let pixel = |n: u32| [part(n % SIZE.0, SIZE.0), 90, part(n / SIZE.0, SIZE.1), 255];
    let rgba: Vec<u8> = (0..SIZE.0 * SIZE.1).flat_map(pixel).collect();
    let image = ImageData::from_rgba(SIZE.0, SIZE.1, rgba);
    let (asks, asked) = mpsc::channel();
    let player = player(tell);
    std::thread::spawn(move || {
        for ask in asked {
            if let (ToPlayer::Open(..), Ok(image)) = (&ask, &image) {
                show(Ok(Film {
                    image: image.clone(),
                    size: SIZE,
                }));
            }
            let _ = player.send(ask);
        }
    });
    asks
}

/// A PNG whose pixels are not packed.
pub fn png(picture: &Icon) -> Result<Vec<u8>, String> {
    let sum = |bytes: &[u8]| {
        !bytes.iter().fold(!0u32, |crc, b| {
            (0..8).fold(crc ^ u32::from(*b), |c, _| {
                (c >> 1) ^ if c & 1 == 1 { 0xEDB8_8320 } else { 0 }
            })
        })
    };
    let mut rows = Vec::new();
    for row in picture.rgba.chunks(picture.width as usize * 4) {
        rows.push(0);
        rows.extend(row);
    }
    let mut packed = vec![0x78, 1];
    let parts = rows.chunks(0xFFFF).count();
    for (i, part) in rows.chunks(0xFFFF).enumerate() {
        let size = part.len() as u16;
        packed.push(u8::from(i + 1 == parts));
        packed.extend(size.to_le_bytes());
        packed.extend((!size).to_le_bytes());
        packed.extend(part);
    }
    let (a, b) = rows.iter().fold((1u32, 0u32), |(a, b), v| {
        let a = (a + u32::from(*v)) % 65521;
        (a, (b + a) % 65521)
    });
    packed.extend((b << 16 | a).to_be_bytes());
    let mut head = Vec::new();
    head.extend(picture.width.to_be_bytes());
    head.extend(picture.height.to_be_bytes());
    head.extend([8, 6, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, data) in [(b"IHDR", head), (b"IDAT", packed), (b"IEND", Vec::new())] {
        let named = [name.as_slice(), &data].concat();
        png.extend((data.len() as u32).to_be_bytes());
        png.extend(&named);
        png.extend(sum(&named).to_be_bytes());
    }
    Ok(png)
}

pub fn copy_picture(picture: &Icon, _: Option<isize>) -> Result<(), String> {
    println!("copy: {} x {}", picture.width, picture.height);
    Ok(())
}

pub struct Shell {
    pub name: &'static str,
    pub program: String,
    pub arguments: Vec<String>,
    pub variables: Vec<(String, String)>,
}

/// The first one is that of a new tab.
pub fn shells() -> Vec<Shell> {
    ["bash", "sh"]
        .map(|name| Shell {
            name,
            program: format!("/bin/{name}"),
            arguments: Vec::new(),
            variables: vec![("TERM".into(), "xterm-256color".into())],
        })
        .into()
}
