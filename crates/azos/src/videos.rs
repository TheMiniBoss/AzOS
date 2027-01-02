//! The Videos app: the videos of the Videos folder, and one of them that plays.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use azos_core::apps::{Icon, VIDEOS};
use azos_core::files::{Entry, in_order, name_of};
use azos_core::media::Order;
use azos_core::music::{Ask, Song, Told, time};
use azos_core::videos::{Left, fitted, is_video};
use veka::foundation::{Key as Press, Modifiers};
use veka::prelude::*;
use veka::ui::run_on_main_thread;
use veka::ui::views::{
    ContentUnavailableView, GeometryReader, HoverPhase, KeyPressResult, SpatialTapGesture, stack,
};

use crate::desktop::Desktop;
use crate::files::round;
use crate::music::{gather, loudness};
use crate::settings::symbol;
use crate::system::{self, Film};
use crate::views::fill;
use crate::{files, pictures, theme};

/// The name of its window.
pub const WINDOW: &str = "videos";

const TINT: u32 = 0x7A5AF0;
/// How deep a folder of videos may go, and how many are shown.
const DEEP: usize = 6;
const MOST: usize = 5_000;
/// The buttons go this long after the pointer stops.
const STILL: Duration = Duration::from_millis(2_500);
/// What an arrow skips, in milliseconds.
const SKIP: i64 = 10_000;
/// How often the place is kept, in milliseconds.
const KEEP: u64 = 5_000;

// What is kept.
const VOLUME: &str = "volume";
const LEFT: &str = "left";

struct Videos {
    /// Those of the folder; `None` until it is read.
    all: Option<Rc<Vec<Entry>>>,
    /// The one that plays, or else all of them.
    open: Option<PathBuf>,
    /// Those beside it, in their order.
    beside: Vec<PathBuf>,
    film: Option<Film>,
    /// The number of the video that the player has: what it says of another one is old.
    number: u64,
    /// The window is there: the player draws on its graphics card.
    there: bool,
    full: bool,
    refused: Option<String>,
    volume: f64,
    left: Left,
}

/// What moves as it plays, apart.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
struct Now {
    at: u64,
    length: u64,
    playing: bool,
    /// The buttons are there.
    shown: bool,
}

thread_local! {
    static STATE: RefCell<Option<(Shared<Videos>, Shared<Now>)>> = const { RefCell::new(None) };
    static KEPT: RefCell<Option<UserDefaults>> = const { RefCell::new(None) };
    /// While the window is open.
    static PLAYER: RefCell<Option<Sender<Ask>>> = const { RefCell::new(None) };
    /// The moves of the pointer so far: after the last one, the buttons go.
    static MOVES: Cell<u64> = const { Cell::new(0) };
    /// Where to go once its length is known.
    static RESUME: Cell<Option<u64>> = const { Cell::new(None) };
    /// The place that was kept last.
    static LAST: Cell<u64> = const { Cell::new(0) };
}

fn states() -> (Shared<Videos>, Shared<Now>) {
    STATE.with_borrow_mut(|s| {
        s.get_or_insert_with(|| (Shared::new(Videos::kept()), Shared::new(Now::default())))
            .clone()
    })
}

fn state() -> Shared<Videos> {
    states().0
}

fn now() -> Shared<Now> {
    states().1
}

fn kept() -> UserDefaults {
    KEPT.with_borrow_mut(|k| {
        k.get_or_insert_with(|| match veka::ui::app_data_dir() {
            Some(folder) => UserDefaults::file(folder.join("videos.json")),
            None => UserDefaults::in_memory(),
        })
        .clone()
    })
}

impl Videos {
    fn kept() -> Videos {
        let store = kept();
        let left = store.get::<Vec<Vec<String>>>(LEFT).unwrap_or_default();
        let left = left.iter().filter_map(|one| match one.as_slice() {
            [path, at] => Some((path.into(), at.parse().ok()?)),
            _ => None,
        });
        Videos {
            all: None,
            open: None,
            beside: Vec::new(),
            film: None,
            number: 0,
            there: false,
            full: false,
            refused: None,
            volume: store.get::<f64>(VOLUME).unwrap_or(1.0).clamp(0.0, 1.0),
            left: Left(left.collect()),
        }
    }

    fn step(&self, by: isize) -> Option<PathBuf> {
        let open = self.open.as_ref()?;
        let at = self.beside.iter().position(|p| p == open)?;
        self.beside.get(at.checked_add_signed(by)?).cloned()
    }
}

/// Declares its window, which opens when it is asked for.
pub fn declare(app: App) -> App {
    let window = Window::new("Videos")
        .size(Size::new(1000.0, 660.0))
        .min_size(Size::new(560.0, 380.0));
    app.window_group(WINDOW, window, || {
        window_view(state()).on_appear(appeared).on_close_request(|| {
            stop();
            // Without it, the player ends.
            PLAYER.take();
            state().update(|v| {
                v.there = false;
                v.full = false;
            });
            dismiss_window();
        })
    })
}

/// Its icon in the Dock.
pub fn start(desktop: &Shared<Desktop>) {
    let drawn = ImageRenderer::new(symbol("film", TINT, 64.0))
        .is_opaque(false)
        .scale(2.0)
        .rgba();
    match drawn {
        Ok((width, height, rgba)) => desktop.update(|d| {
            d.add_icon(VIDEOS.into(), Icon { width, height, rgba });
        }),
        Err(e) => eprintln!("AzOS: no icon for the videos: {e}"),
    }
}

pub fn open() {
    open_window(WINDOW);
}

/// Plays this one, among those of its folder.
pub fn open_on(path: &Path) {
    let path = path.to_path_buf();
    play(path.clone(), vec![path.clone()]);
    open_window(WINDOW);
    thread::spawn(move || {
        let all = path.parent().and_then(|folder| system::read_folder(folder).ok());
        let mut all: Vec<Entry> = all.unwrap_or_default();
        all.retain(|e| is_video(e) && !e.hidden);
        all.sort_by(in_order);
        let all: Vec<PathBuf> = all.into_iter().map(|e| e.path).collect();
        run_on_main_thread(move || {
            state().update(|v| {
                if v.open.as_ref() == Some(&path) && all.contains(&path) {
                    v.beside = all;
                }
            });
        });
    });
}

fn appeared() {
    state().update(|v| v.there = true);
    load();
    thread::spawn(|| {
        let [.., folder] = system::places();
        let mut found = Vec::new();
        if let Some(folder) = folder {
            gather(&folder, DEEP, MOST, is_video, &mut found);
        }
        found.sort_by(in_order);
        run_on_main_thread(move || state().update(|v| v.all = Some(Rc::new(found))));
    });
}

// What plays

fn ask(ask: Ask) {
    PLAYER.with_borrow_mut(|p| {
        if p.is_none() && !matches!(ask, Ask::Open(..)) {
            return;
        }
        let player = p.get_or_insert_with(|| {
            let player = system::video_player(
                WINDOW,
                |film| {
                    run_on_main_thread(move || {
                        let videos = state();
                        // The window may have closed since.
                        if videos.with(|v| v.open.is_some()) {
                            videos.update(|v| match film {
                                Ok(film) => v.film = Some(film),
                                Err(why) => v.refused = Some(format!("Its pictures do not show. {why}")),
                            });
                        }
                    });
                },
                |number, told| run_on_main_thread(move || hear(number, told)),
            );
            let _ = player.send(Ask::Volume(loudness(state().with(|v| v.volume))));
            player
        });
        let _ = player.send(ask);
    });
}

fn hear(number: u64, told: Told) {
    let videos = state();
    if videos.with(|v| v.number != number || v.open.is_none()) {
        return;
    }
    match told {
        Told::At { at, length, playing } => {
            if length > 0
                && let Some(to) = RESUME.take()
            {
                return seek(to);
            }
            let unseen = videos.with(|v| v.film.as_ref().filter(|_| v.refused.is_none())?.error());
            if let Some(why) = unseen {
                videos.update(|v| v.refused = Some(format!("Its pictures do not show. {why}")));
                wake();
            }
            let now = now();
            let was = now.with(|n| *n);
            let told = Now {
                at,
                length,
                playing,
                ..was
            };
            if was != told {
                now.update(|n| *n = told);
            }
            if was.playing && !playing {
                wake();
            }
            if at.abs_diff(LAST.get()) >= KEEP && RESUME.get().is_none() {
                leave();
            }
        }
        Told::Ended => {
            now().update(|n| {
                n.playing = false;
                n.at = n.length;
            });
            leave();
            wake();
        }
        Told::Failed(why) => refuse(why),
        Told::NoSound => refuse("Windows finds no loudspeaker or headphones for its sound.".into()),
        Told::Order(Order::Toggle) => toggle(),
        Told::Order(Order::Next) => step(1),
        Told::Order(Order::Previous) => step(-1),
    }
}

fn refuse(why: String) {
    state().update(|v| {
        let name = v.open.as_deref().map(name_of).unwrap_or_default();
        v.refused = Some(format!("“{name}” does not play. {why}"));
    });
    now().update(|n| n.playing = false);
    wake();
}

/// Keeps the place of the one that plays.
fn leave() {
    let now = now().with(|n| *n);
    LAST.set(now.at);
    if now.length == 0 {
        return;
    }
    let videos = state();
    let before = videos.with(|v| v.left.clone());
    let Some(path) = videos.with(|v| v.open.clone()) else {
        return;
    };
    let mut left = before.clone();
    left.leave(&path, now.at, now.length);
    if left != before {
        let words = |(path, at): &(PathBuf, u64)| vec![path.display().to_string(), at.to_string()];
        kept().set(LEFT, &left.0.iter().map(words).collect::<Vec<_>>());
        videos.update(|v| v.left = left);
    }
}

/// Plays this one, from where it was left.
fn play(path: PathBuf, beside: Vec<PathBuf>) {
    leave();
    state().update(|v| {
        v.open = Some(path);
        v.beside = beside;
        v.refused = None;
        v.film = None;
    });
    load();
}

/// Gives the open one to the player.
fn load() {
    let videos = state();
    let Some(path) = videos.with(|v| v.open.clone().filter(|_| v.there)) else {
        return;
    };
    videos.update(|v| v.number += 1);
    now().update(|n| {
        *n = Now {
            playing: true,
            ..Now::default()
        };
    });
    LAST.set(0);
    RESUME.set(videos.with(|v| v.left.of(&path)));
    let number = videos.with(|v| v.number);
    let song = Song {
        title: name_of(&path),
        ..Song::of(&path)
    };
    ask(Ask::Open(number, song));
    let (before, after) = videos.with(|v| (v.step(-1).is_some(), v.step(1).is_some()));
    ask(Ask::Around(before, after));
    wake();
}

/// Back to all of them.
fn stop() {
    leave();
    ask(Ask::Play(false));
    RESUME.set(None);
    let full = state().update(|v| {
        v.open = None;
        v.film = None;
        v.refused = None;
        v.number += 1;
        std::mem::take(&mut v.full)
    });
    if full {
        system::fill_screen(false);
        WindowAction::ToggleFullscreen.perform();
    }
    now().update(|n| *n = Now::default());
}

fn toggle() {
    let now = now().with(|n| *n);
    wake();
    // It has ended: once more.
    if !now.playing && now.length > 0 && now.at >= now.length {
        return load();
    }
    ask(Ask::Play(!now.playing));
}

fn step(by: isize) {
    let videos = state();
    if let Some(path) = videos.with(|v| v.step(by)) {
        play(path, videos.with(|v| v.beside.clone()));
    }
}

fn seek(to: u64) {
    now().update(|n| n.at = to);
    LAST.set(to);
    ask(Ask::Seek(to));
}

fn skip(by: i64) {
    let now = now().with(|n| *n);
    if now.length > 0 {
        seek(now.at.saturating_add_signed(by).min(now.length));
    }
    wake();
}

fn set_volume(volume: f64) {
    let volume = volume.clamp(0.0, 1.0);
    state().update(|v| v.volume = volume);
    kept().set(VOLUME, &volume);
    ask(Ask::Volume(loudness(volume)));
    wake();
}

fn toggle_full() {
    let full = state().update(|v| {
        v.full = !v.full;
        v.full
    });
    system::fill_screen(full);
    WindowAction::ToggleFullscreen.perform();
    wake();
}

/// Shows the buttons, until the pointer stays still while the video plays.
fn wake() {
    let mine = MOVES.get() + 1;
    MOVES.set(mine);
    let now = now();
    if now.with(|n| !n.shown) {
        now.update(|n| n.shown = true);
    }
    thread::spawn(move || {
        thread::sleep(STILL);
        run_on_main_thread(move || {
            let now = self::now();
            if MOVES.get() == mine && now.with(|n| n.playing) {
                now.update(|n| n.shown = false);
            }
        });
    });
}

// The window

fn window_view(videos: Shared<Videos>) -> Element {
    component(move || {
        let open = videos.with(|v| v.open.is_some());
        let videos = videos.clone();
        // Each has states of its own.
        let view = if open {
            component(move || one(&videos)).id("one")
        } else {
            component(move || all(&videos)).id("all")
        };
        view.background(Token::WindowBackground).theme(theme::theme())
    })
}

fn all(videos: &Shared<Videos>) -> Element {
    let content = match videos.with(|v| v.all.clone()) {
        None => ProgressView().frame_flex(fill(), fill()),
        Some(all) if all.is_empty() => ContentUnavailableView::new("No videos here", "film")
            .description("Those of the Videos folder come here. Files opens the others.")
            .into_element(),
        Some(all) => {
            let paths: Rc<Vec<PathBuf>> = Rc::new(all.iter().map(|e| e.path.clone()).collect());
            let cells = ForEach(all.to_vec(), move |entry: &Entry| cell(entry, &paths));
            let cells = LazyVGrid(vec![GridItem::adaptive(190.0)], cells).spacing(Spacing::Medium);
            ScrollView![cells.into_element().padding(Spacing::Medium)]
        }
    };
    content
        .frame_flex(fill(), fill())
        .toolbar(vec![round("folder", "Show in Files", true, || {
            if let [.., Some(folder)] = system::places() {
                files::open_on(folder);
            }
        })])
}

fn cell(entry: &Entry, all: &Rc<Vec<PathBuf>>) -> Element {
    let (path, all, shown) = (entry.path.clone(), all.clone(), entry.path.clone());
    let pictured = entry.clone();
    let view = VStack![spacing: Spacing::Xs;
        component(move || pictures::view(&pictured, 170.0)).frame_height(120).clipped(),
        Text(entry.name.clone()).font(Font::Callout).foreground(Token::Foreground).line_limit(1),
    ]
    .padding(Spacing::Small)
    .frame_width(186);
    ButtonWith(view, move || play(path.clone(), all.to_vec()))
        .button_style(ButtonStyle::Plain)
        .accessibility_label(entry.name.clone())
        .help(entry.name.clone())
        .context_menu(vec![Button("Show in Files", move || {
            files::reveal(shown.clone())
        })])
        .id(entry.path.display().to_string())
}

fn one(videos: &Shared<Videos>) -> Element {
    let drawn = videos.clone();
    let film = GeometryReader(move |proxy| {
        let room = proxy.size();
        let film = drawn.with(|v| v.film.as_ref().map(|f| (f.image(), f.size)));
        let picture = film.map_or_else(Spacer, |(image, size)| {
            let (w, h) = fitted(size, (room.width, room.height));
            Image(image).resizable().frame(w, h)
        });
        picture
            .frame(room.width, room.height)
            .background(Color::Black)
            .content_shape(Shape::Rectangle)
            .gesture(SpatialTapGesture::new().on_ended(|_| toggle()))
            .simultaneous_gesture(SpatialTapGesture::new().count(2).on_ended(|_| toggle_full()))
    })
    .frame_flex(fill(), fill());
    let over = videos.clone();
    let over = component(move || {
        if now().with(|n| n.shown) {
            controls(&over)
        } else {
            Spacer().allows_hit_testing(false)
        }
    });
    ZStack![film, over]
        .frame_flex(fill(), fill())
        .on_continuous_hover(|phase| {
            if matches!(phase, HoverPhase::Active(_)) {
                wake();
            }
        })
        .on_scroll_wheel(|turned| {
            set_volume(state().with(|v| v.volume) - f64::from(turned.delta.y) / 1_200.0);
        })
        .focusable()
        .focused(State::new(true))
        .on_any_key_press(|press| key(press.key, press.modifiers))
}

fn key(key: Press, held: Modifiers) -> KeyPressResult {
    let louder = |by: f64| set_volume(state().with(|v| v.volume) + by);
    match (key, held) {
        (Press::ArrowRight, Modifiers::CONTROL) => step(1),
        (Press::ArrowLeft, Modifiers::CONTROL) => step(-1),
        (_, held) if held != Modifiers::NONE => return KeyPressResult::Ignored,
        (Press::Character(' ' | 'k'), _) => toggle(),
        (Press::ArrowRight, _) => skip(SKIP),
        (Press::ArrowLeft, _) => skip(-SKIP),
        (Press::ArrowUp, _) => louder(0.05),
        (Press::ArrowDown, _) => louder(-0.05),
        (Press::Character('f') | Press::F(11), _) => toggle_full(),
        (Press::Escape, _) if state().with(|v| v.full) => toggle_full(),
        (Press::Escape, _) => stop(),
        _ => return KeyPressResult::Ignored,
    }
    KeyPressResult::Handled
}

/// The buttons, over the video.
fn controls(videos: &Shared<Videos>) -> Element {
    let (name, refused, full, volume) = videos.with(|v| {
        (
            v.open.as_deref().map(name_of).unwrap_or_default(),
            v.refused.clone(),
            v.full,
            v.volume,
        )
    });
    let (before, after) = videos.with(|v| (v.step(-1).is_some(), v.step(1).is_some()));
    let Now {
        at, length, playing, ..
    } = now().with(|n| *n);
    let panel = |view: Element| {
        view.padding(Spacing::Medium).background_shape(
            Color::hex(0x1B1C21).opacity(0.86),
            Shape::RoundedRectangle(CornerRadii::all(18.0)),
        )
    };
    let quiet = |words: String| {
        Text(words)
            .font(Font::Footnote)
            .foreground(Token::Foreground.secondary())
    };
    let (play_symbol, play_says) = if playing {
        ("pause", "Pause")
    } else {
        ("play", "Play")
    };
    let (full_symbol, full_says) = if full {
        ("arrow.down.right.and.arrow.up.left", "Leave the full screen")
    } else {
        ("arrow.up.left.and.arrow.down.right", "Full screen")
    };
    let place = Bind::new(
        move || at.min(length) as f64,
        |to: f64| {
            seek(to as u64);
            wake();
        },
    );
    let loud = Bind::new(move || volume * 100.0, |to: f64| set_volume(to / 100.0));
    let head = HStack![spacing: Spacing::Medium;
        round("chevron.left", "All the videos", true, stop),
        Text(name).font_weight(Weight::SemiBold).line_limit(1),
    ];
    let bar = VStack![spacing: Spacing::Small;
        HStack![spacing: Spacing::Small;
            quiet(time(at)).frame_width(56).frame_alignment(Alignment2D::TRAILING),
            Slider(place, 0.0..=length.max(1) as f64).disabled(length == 0).accessibility_label("Place in the video"),
            quiet(time(length)).frame_width(56).frame_alignment(Alignment2D::LEADING),
        ],
        HStack![spacing: Spacing::Small;
            round("backward.end", "Previous", before, || step(-1)),
            round(play_symbol, play_says, true, toggle).button_style(ButtonStyle::Prominent),
            round("forward.end", "Next", after, || step(1)),
            Spacer(),
            SystemImage("speaker.wave.2").foreground(Token::Foreground.secondary()).accessibility_hidden(true),
            Slider(loud, 0.0..=100.0).accessibility_label("Volume of the video").frame_width(110),
            round(full_symbol, full_says, true, toggle_full),
        ],
    ];
    let mut parts = vec![HStack![panel(head), Spacer()]];
    parts.extend(refused.map(|why| {
        panel(HStack![spacing: Spacing::Small;
            SystemImage("exclamationmark.triangle").foreground(Token::Warning).accessibility_hidden(true),
            Text(why),
        ])
    }));
    parts.push(Spacer());
    parts.push(panel(bar).frame_flex(Flex::new().max(760.0), Flex::new()));
    stack(Axis::Vertical, Spacing::Medium, parts)
        .padding(Spacing::Medium)
        .frame_flex(fill(), fill())
        .color_scheme(ColorScheme::Dark)
}
