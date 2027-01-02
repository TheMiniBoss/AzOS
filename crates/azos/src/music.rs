//! The Music app: the songs of the Music folder. They go on with its window closed.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::SystemTime;

use azos_core::apps::{Icon, MUSIC};
use azos_core::files::{Entry, in_order};
use azos_core::media::Order;
use azos_core::music::{Album, Ask, Queue, Repeat, Song, Sort, Told, albums, is_song, sort, time};
use veka::foundation::{Key as Press, Modifiers};
use veka::prelude::*;
use veka::ui::run_on_main_thread;
use veka::ui::views::{ContentUnavailableView, KeyPressResult, stack};

use crate::desktop::Desktop;
use crate::files::round;
use crate::settings::{note, quiet, symbol};
use crate::views::fill;
use crate::{files, pictures, system, theme};

/// The name of its window.
pub const WINDOW: &str = "music";

const TINT: u32 = 0xE8467C;
/// How deep a folder of songs may go, and how many songs are read.
const DEEP: usize = 8;
const MOST: usize = 20_000;
/// Before this, "Previous" goes to the song before; after, to the start of this one.
const START: u64 = 3_000;

// What is kept.
const VOLUME: &str = "volume";
const SHUFFLE: &str = "shuffle";
const REPEAT: &str = "repeat";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Songs,
    Albums,
}

struct Music {
    page: Page,
    /// The album that is open.
    album: Option<Album>,
    /// Those of the folder; `None` until they are all read.
    songs: Option<Rc<Vec<Song>>>,
    albums: Rc<Vec<Album>>,
    typed: String,
    sort: (Sort, bool),
    queue: Queue,
    /// The number of the song that the player has: what it says of another one is old.
    number: u64,
    /// The songs that failed one after the other.
    failed: usize,
    refused: Option<String>,
    shuffle: bool,
    repeat: Repeat,
    volume: f64,
}

/// What moves as it plays, apart: the lists are not drawn again each time.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
struct Now {
    at: u64,
    length: u64,
    playing: bool,
}

thread_local! {
    static STATE: RefCell<Option<(Shared<Music>, Shared<Now>)>> = const { RefCell::new(None) };
    static KEPT: RefCell<Option<UserDefaults>> = const { RefCell::new(None) };
    /// From the first song on.
    static PLAYER: RefCell<Option<Sender<Ask>>> = const { RefCell::new(None) };
}

fn states() -> (Shared<Music>, Shared<Now>) {
    STATE.with_borrow_mut(|s| {
        s.get_or_insert_with(|| (Shared::new(Music::kept()), Shared::new(Now::default())))
            .clone()
    })
}

fn state() -> Shared<Music> {
    states().0
}

fn now() -> Shared<Now> {
    states().1
}

fn kept() -> UserDefaults {
    KEPT.with_borrow_mut(|k| {
        k.get_or_insert_with(|| match veka::ui::app_data_dir() {
            Some(folder) => UserDefaults::file(folder.join("music.json")),
            None => UserDefaults::in_memory(),
        })
        .clone()
    })
}

impl Music {
    fn kept() -> Music {
        let store = kept();
        Music {
            page: Page::Songs,
            album: None,
            songs: None,
            albums: Rc::default(),
            typed: String::new(),
            sort: (Sort::Artist, false),
            queue: Queue::default(),
            number: 0,
            failed: 0,
            refused: None,
            shuffle: store.get(SHUFFLE).unwrap_or(false),
            repeat: match store.get::<i64>(REPEAT) {
                Some(1) => Repeat::All,
                Some(2) => Repeat::One,
                _ => Repeat::Off,
            },
            volume: store.get::<f64>(VOLUME).unwrap_or(1.0).clamp(0.0, 1.0),
        }
    }

    /// The songs on screen, in their order.
    fn shown(&self) -> Vec<Song> {
        if let Some(album) = self.album.as_ref().filter(|_| self.page == Page::Albums) {
            let answers = album.songs.iter().filter(|s| s.answers(&self.typed));
            return answers.cloned().collect();
        }
        let songs = self.songs.iter().flat_map(|s| s.iter());
        let mut songs: Vec<Song> = songs.filter(|s| s.answers(&self.typed)).cloned().collect();
        sort(&mut songs, self.sort.0, self.sort.1);
        songs
    }
}

/// Declares its window, which opens when it is asked for.
pub fn declare(app: App) -> App {
    let window = Window::new("Music")
        .size(Size::new(980.0, 660.0))
        .min_size(Size::new(680.0, 420.0));
    app.window_group(WINDOW, window, || window_view(state()).on_appear(read))
}

/// Its icon in the Dock.
pub fn start(desktop: &Shared<Desktop>) {
    let drawn = ImageRenderer::new(symbol("music.note", TINT, 64.0))
        .is_opaque(false)
        .scale(2.0)
        .rgba();
    match drawn {
        Ok((width, height, rgba)) => desktop.update(|d| {
            d.add_icon(MUSIC.into(), Icon { width, height, rgba });
        }),
        Err(e) => eprintln!("AzOS: no icon for the music: {e}"),
    }
}

pub fn open() {
    open_window(WINDOW);
}

/// Plays this one, then those after it in its folder.
pub fn open_on(path: &Path) {
    let path = path.to_path_buf();
    thread::spawn(move || {
        let beside = path.parent().and_then(|folder| system::read_folder(folder).ok());
        let mut entries: Vec<Entry> = beside.unwrap_or_default();
        entries.retain(|e| is_song(e) && !e.hidden);
        entries.sort_by(in_order);
        let mut paths: Vec<PathBuf> = entries.into_iter().take(MOST).map(|e| e.path).collect();
        if !paths.contains(&path) {
            paths = vec![path.clone()];
        }
        // Only the names first: a large folder would make the song wait.
        let first = system::song(&path);
        let songs: Vec<Song> = paths
            .iter()
            .map(|p| if *p == path { first.clone() } else { Song::of(p) })
            .collect();
        run_on_main_thread(move || play(songs, &path));
        let songs: Vec<Song> = paths.iter().map(|p| system::song(p)).collect();
        run_on_main_thread(move || state().update(|m| m.queue.named(&songs)));
    });
    open_window(WINDOW);
}

/// Reads the songs of the user, on another thread.
fn read() {
    state().update(|m| m.typed.clear());
    thread::spawn(|| {
        let [_, _, _, _, _, music, ..] = system::places();
        let mut found = Vec::new();
        if let Some(folder) = music {
            gather(&folder, DEEP, MOST, is_song, &mut found);
        }
        let songs: Vec<Song> = found.iter().map(|e| system::song(&e.path)).collect();
        let albums = albums(&songs);
        run_on_main_thread(move || {
            state().update(|m| {
                m.songs = Some(Rc::new(songs));
                m.albums = Rc::new(albums);
            });
        });
    });
}

/// The files of a folder, and of those in it, that `wanted` takes.
pub fn gather(folder: &Path, deep: usize, most: usize, wanted: fn(&Entry) -> bool, found: &mut Vec<Entry>) {
    let Ok(entries) = system::read_folder(folder) else {
        return;
    };
    for entry in entries.into_iter().filter(|e| !e.hidden) {
        if found.len() >= most {
            return;
        }
        if wanted(&entry) {
            found.push(entry);
        } else if entry.folder && deep > 0 && !entry.path.is_symlink() {
            gather(&entry.path, deep - 1, most, wanted, found);
        }
    }
}

// What plays

fn ask(ask: Ask) {
    PLAYER.with_borrow_mut(|p| {
        if p.is_none() && !matches!(ask, Ask::Open(..)) {
            return;
        }
        let player = p.get_or_insert_with(|| {
            let player = system::player(|number, told| run_on_main_thread(move || hear(number, told)));
            let _ = player.send(Ask::Volume(state().with(|m| loudness(m.volume))));
            player
        });
        let _ = player.send(ask);
    });
}

/// Ears hear twice as loud for about ten times the strength.
pub fn loudness(volume: f64) -> f64 {
    volume * volume
}

/// What the player says.
fn hear(number: u64, told: Told) {
    let music = state();
    if music.with(|m| m.number != number) {
        return;
    }
    match told {
        Told::At { at, length, playing } => {
            let told = Now { at, length, playing };
            let now = now();
            if now.with(|n| *n != told) {
                now.update(|n| *n = told);
            }
            if at > 0 && music.with(|m| m.failed > 0) {
                music.update(|m| m.failed = 0);
            }
        }
        Told::Ended => {
            if advance(&music, |m| m.queue.ended(m.repeat)) {
                load(&music);
            }
        }
        Told::Failed(why) => {
            let goes = advance(&music, |m| {
                let name = m.queue.now().map_or(String::new(), |s| s.title.clone());
                // The first of those that fail in a row says the most.
                if m.failed == 0 {
                    m.refused = Some(format!("“{name}” does not play. {why}"));
                }
                m.failed += 1;
                m.failed < m.queue.len() && m.queue.step(true, m.repeat)
            });
            if goes {
                load(&music);
            } else {
                now().update(|n| n.playing = false);
            }
        }
        Told::NoSound => {
            music.update(|m| {
                m.refused =
                    Some("Nothing to hear it with: Windows finds no loudspeaker or headphones.".into());
            });
            now().update(|n| n.playing = false);
        }
        Told::Order(Order::Next) => step(true),
        Told::Order(Order::Previous) => step(false),
        Told::Order(Order::Toggle) => toggle(),
    }
}

fn advance(music: &Shared<Music>, by: impl FnOnce(&mut Music) -> bool) -> bool {
    let mut goes = false;
    music.update(|m| goes = by(m));
    goes
}

/// Gives the song of now to the player.
fn load(music: &Shared<Music>) {
    music.update(|m| m.number += 1);
    let (number, song) = music.with(|m| (m.number, m.queue.now().cloned()));
    if let Some(song) = song {
        now().update(|n| {
            *n = Now {
                at: 0,
                length: song.length,
                playing: true,
            };
        });
        ask(Ask::Open(number, song));
        around(music);
    }
}

fn around(music: &Shared<Music>) {
    let (before, after) = music.with(|m| (!m.queue.is_empty(), m.queue.can(true, m.repeat)));
    ask(Ask::Around(before, after));
}

fn seed() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

/// Plays these songs, from this one.
fn play(songs: Vec<Song>, from: &Path) {
    let music = state();
    let start = songs.iter().position(|s| s.path == from).unwrap_or(0);
    music.update(|m| {
        m.queue = Queue::new(songs, start, m.shuffle.then(seed));
        m.refused = None;
        m.failed = 0;
    });
    load(&music);
}

fn toggle() {
    let music = state();
    if music.with(|m| m.queue.is_empty()) {
        // Nothing yet: what is on screen.
        let songs = music.with(Music::shown);
        let drawn = if music.with(|m| m.shuffle) {
            seed() as usize % songs.len().max(1)
        } else {
            0
        };
        if let Some(first) = songs.get(drawn).map(|s| s.path.clone()) {
            play(songs, &first);
        }
        return;
    }
    let now = now().with(|n| *n);
    // It has ended: once more.
    if !now.playing && now.length > 0 && now.at >= now.length {
        return load(&music);
    }
    ask(Ask::Play(!now.playing));
}

fn step(next: bool) {
    let music = state();
    let late = now().with(|n| n.at > START);
    let repeat = music.with(|m| m.repeat);
    if !next && (late || music.with(|m| !m.queue.can(false, repeat))) {
        return seek(0);
    }
    if advance(&music, |m| {
        m.refused = None;
        m.queue.step(next, repeat)
    }) {
        load(&music);
    }
}

fn seek(to: u64) {
    now().update(|n| n.at = to);
    ask(Ask::Seek(to));
}

fn set_shuffle() {
    let music = state();
    music.update(|m| {
        m.shuffle = !m.shuffle;
        m.queue.shuffle(m.shuffle.then(seed));
        kept().set(SHUFFLE, &m.shuffle);
    });
    around(&music);
}

fn set_repeat() {
    let music = state();
    music.update(|m| {
        m.repeat = m.repeat.turned();
        kept().set(REPEAT, &(m.repeat as i64));
    });
    around(&music);
}

fn set_volume(volume: f64) {
    state().update(|m| m.volume = volume);
    kept().set(VOLUME, &volume);
    ask(Ask::Volume(loudness(volume)));
}

// The window

fn window_view(music: Shared<Music>) -> Element {
    component(move || {
        let (typed, page, album, refused) =
            music.with(|m| (m.typed.clone(), m.page, m.album.is_some(), m.refused.clone()));
        let (writes, turns, leaves) = (music.clone(), music.clone(), music.clone());
        let search = Bind::new(
            move || typed.clone(),
            move |typed| writes.update(|m| m.typed = typed),
        );
        let choice = Bind::new(
            move || page,
            move |page| {
                turns.update(|m| {
                    m.page = page;
                    m.album = None;
                });
            },
        );
        let pages = vec![(Page::Songs, "Songs"), (Page::Albums, "Albums")];
        let mut tools = Vec::new();
        if album {
            tools.push(ToolbarItem(
                ToolbarItemPlacement::Navigation,
                round("chevron.left", "All the albums", true, move || {
                    leaves.update(|m| m.album = None);
                }),
            ));
        }
        tools.push(ToolbarItem(
            ToolbarItemPlacement::Principal,
            Picker("", choice, pages).frame_width(200),
        ));
        let mut parts = Vec::new();
        parts.extend(refused.map(|why| note("exclamationmark.triangle", &why).padding(Spacing::Small)));
        parts.push(content(&music).frame_flex(fill(), fill()));
        parts.push(Divider());
        parts.push(bar(&music));
        stack(Axis::Vertical, 0, parts)
            .toolbar(tools)
            .searchable(search, SearchFieldPlacement::Toolbar, "Search")
            .focusable()
            .on_any_key_press(|press| {
                match (press.key, press.modifiers) {
                    (Press::Character(' '), Modifiers::NONE) => toggle(),
                    (Press::ArrowRight, Modifiers::CONTROL) => step(true),
                    (Press::ArrowLeft, Modifiers::CONTROL) => step(false),
                    _ => return KeyPressResult::Ignored,
                }
                KeyPressResult::Handled
            })
            .background(Token::WindowBackground)
            .theme(theme::theme())
    })
}

fn content(music: &Shared<Music>) -> Element {
    let (songs, page, album, typed) =
        music.with(|m| (m.songs.clone(), m.page, m.album.clone(), m.typed.clone()));
    match songs {
        None => return ProgressView().frame_flex(fill(), fill()),
        Some(songs) if songs.is_empty() => {
            return ContentUnavailableView::new("No songs here", "music.note")
                .description("Put some in the Music folder, or open one from Files.")
                .into_element();
        }
        Some(_) => {}
    }
    if page == Page::Albums && album.is_none() {
        return grid(music);
    }
    let shown = music.with(Music::shown);
    if shown.is_empty() {
        return ContentUnavailableView::search(typed).into_element();
    }
    match album {
        Some(album) => stack(
            Axis::Vertical,
            0,
            vec![head(&album), list(music, shown, false).frame_flex(fill(), fill())],
        ),
        None => list(music, shown, true),
    }
}

/// What the files show of a song: the cover that it holds.
fn cover(path: &Path, side: f32) -> Element {
    let path = path.to_path_buf();
    // Apart, to be drawn again when its picture comes.
    component(move || {
        let entry = Entry {
            name: path
                .file_name()
                .map_or(String::new(), |n| n.to_string_lossy().into_owned()),
            path: path.clone(),
            folder: false,
            size: None,
            changed: None,
            hidden: false,
        };
        pictures::view(&entry, side).corner_radius(side / 12.0).clipped()
    })
}

fn grid(music: &Shared<Music>) -> Element {
    let (albums, typed) = music.with(|m| (m.albums.clone(), m.typed.clone()));
    let shown: Vec<Album> = albums
        .iter()
        .filter(|a| a.songs.iter().any(|s| s.answers(&typed)))
        .cloned()
        .collect();
    if shown.is_empty() {
        return if typed.trim().is_empty() {
            ContentUnavailableView::new("No albums here", "music.note.list")
                .description("The songs do not say which album they are from.")
                .into_element()
        } else {
            ContentUnavailableView::search(typed).into_element()
        };
    }
    let music = music.clone();
    let cells = ForEach(shown, move |album: &Album| {
        let (opens, opened) = (music.clone(), album.clone());
        let view = VStack![alignment: Alignment::Leading, spacing: Spacing::Xs;
            cover(&album.songs[0].path, 148.0),
            Text(album.name.clone()).font_weight(Weight::Medium).foreground(Token::Foreground).line_limit(1),
            quiet(album.artist.clone()).line_limit(1),
        ]
        .frame_width(148);
        ButtonWith(view, move || {
            opens.update(|m| {
                m.album = Some(opened.clone());
                m.typed.clear();
            });
        })
        .button_style(ButtonStyle::Plain)
        .accessibility_label(format!("{}, {}", album.name, album.artist))
        .id(album.songs[0].path.display().to_string())
    });
    let cells = LazyVGrid(vec![GridItem::adaptive(160.0)], cells).spacing(Spacing::Large);
    ScrollView![cells.into_element().padding(Spacing::Large)]
}

/// The album, over its songs.
fn head(album: &Album) -> Element {
    let whole: u64 = album.songs.iter().map(|s| s.length).sum();
    let count = match album.songs.len() {
        1 => "1 song".to_string(),
        n => format!("{n} songs"),
    };
    let songs = album.songs.clone();
    let first = songs[0].path.clone();
    HStack![spacing: Spacing::Large;
        cover(&album.songs[0].path, 112.0),
        VStack![alignment: Alignment::Leading, spacing: Spacing::Small;
            Text(album.name.clone()).font(Font::Title2).font_weight(Weight::SemiBold).line_limit(2),
            quiet(album.artist.clone()).line_limit(1),
            quiet(format!("{count}, {}", time(whole))),
            ButtonWith(Label("Play", "play").label_style(LabelStyle::TitleAndIcon), move || {
                play(songs.clone(), &first);
            })
            .button_style(ButtonStyle::Prominent),
        ],
        Spacer(),
    ]
    .padding(Spacing::Large)
}

/// The songs, where a click plays one, then those under it.
fn list(music: &Shared<Music>, shown: Vec<Song>, headed: bool) -> Element {
    let playing = music.with(|m| m.queue.now().map(|s| s.path.clone()));
    let all = Rc::new(shown.clone());
    let rows = ForEach(shown, move |song: &Song| {
        row(song, playing.as_ref() == Some(&song.path), &all, headed)
    });
    let rows = ScrollView![LazyVStack![spacing: 0; rows].padding_hv(Spacing::Small, Spacing::Xs)];
    let mut parts = Vec::new();
    if headed {
        parts.push(headers(music));
    }
    parts.push(rows.frame_flex(fill(), fill()));
    stack(Axis::Vertical, 0, parts)
}

/// Four columns, the same for the names and for the songs. `more`: the room that a button takes around its name.
fn columns(
    more: f32,

    first: Element,
    title: Element,
    artist: Element,
    album: Option<Element>,
    last: Element,
) -> Element {
    let wide = |view: Element| {
        // From nothing: otherwise a long title moves what is beside it.
        view.frame_flex(fill().min(0).ideal(0), Flex::new())
            .frame_alignment(Alignment2D::LEADING)
    };
    let mut parts = vec![first.frame_width(32), wide(title), wide(artist)];
    parts.extend(album.map(wide));
    parts.push(
        last.frame_width(64.0 + 2.0 * more)
            .frame_alignment(Alignment2D::TRAILING),
    );
    stack(Axis::Horizontal, Spacing::Medium, parts).padding_hv(Spacing::Medium, 0)
}

fn headers(music: &Shared<Music>) -> Element {
    let (by, reverse) = music.with(|m| m.sort);
    let name = |name: &str, sort: Sort| {
        let music = music.clone();
        let mut parts = vec![quiet(name)];
        if by == sort {
            let arrow = if reverse { "chevron.down" } else { "chevron.up" };
            parts.push(
                SystemImage(arrow)
                    .font(Font::Caption)
                    .foreground(Token::Foreground.secondary())
                    .accessibility_hidden(true),
            );
        }
        ButtonWith(stack(Axis::Horizontal, Spacing::Xs, parts), move || {
            music.update(|m| m.sort = (sort, m.sort.0 == sort && !m.sort.1));
        })
        .button_style(ButtonStyle::Plain)
        .accessibility_label(format!("Sort by {}", name.to_lowercase()))
    };
    columns(
        12.0,
        Text(""),
        name("Title", Sort::Title),
        name("Artist", Sort::Artist),
        Some(name("Album", Sort::Album)),
        name("Time", Sort::Length),
    )
    .padding_hv(Spacing::Small, Spacing::Small)
}

fn row(song: &Song, on: bool, all: &Rc<Vec<Song>>, album: bool) -> Element {
    let first = if on {
        SystemImage("speaker.wave.2").foreground(Token::Tint)
    } else if album || song.track == 0 {
        SystemImage("music.note").foreground(Token::Foreground.secondary())
    } else {
        quiet(song.track.to_string())
    };
    let title = Text(song.title.clone())
        .line_limit(1)
        .foreground(Token::Foreground);
    let title = if on {
        title.font_weight(Weight::SemiBold)
    } else {
        title
    };
    let length = match song.length {
        0 => String::new(),
        ms => time(ms),
    };
    let view = columns(
        0.0,
        first.accessibility_hidden(true),
        title,
        quiet(song.artist.clone()).line_limit(1),
        album.then(|| quiet(song.album.clone()).line_limit(1)),
        quiet(length),
    )
    .frame_height(36);
    let (all, path) = (all.clone(), song.path.clone());
    let (next, shown) = (song.clone(), song.path.clone());
    ButtonWith(view, move || play(all.to_vec(), &path))
        .button_style(ButtonStyle::Plain)
        .accessibility_label(format!("{}, {}", song.title, song.artist))
        .context_menu(vec![
            Button("Play next", move || {
                let music = state();
                if music.with(|m| m.queue.is_empty()) {
                    return play(vec![next.clone()], &next.path);
                }
                music.update(|m| m.queue.insert(next.clone()));
                around(&music);
            }),
            Button("Show in Files", move || files::reveal(shown.clone())),
        ])
        .id(song.path.display().to_string())
}

/// What plays, under everything.
fn bar(music: &Shared<Music>) -> Element {
    let music = music.clone();
    let now = now();
    component(move || {
        let (song, shuffle, repeat, volume, after, any) = music.with(|m| {
            (
                m.queue.now().cloned(),
                m.shuffle,
                m.repeat,
                m.volume,
                m.queue.can(true, m.repeat),
                m.songs.as_ref().is_some_and(|s| !s.is_empty()),
            )
        });
        let Now { at, length, playing } = now.with(|n| *n);
        let has = song.is_some();
        let (picture, title, artist) = match song {
            Some(song) => (cover(&song.path, 48.0), song.title, song.artist),
            None => (
                SystemImage("music.note")
                    .foreground(Token::Foreground.secondary())
                    .frame(48, 48),
                "Nothing plays".into(),
                String::new(),
            ),
        };
        let about = HStack![spacing: Spacing::Medium;
            picture,
            VStack![alignment: Alignment::Leading, spacing: 2;
                Text(title).font_weight(Weight::Medium).line_limit(1),
                quiet(artist).line_limit(1),
            ],
            Spacer(),
        ]
        .frame_flex(fill().min(0).ideal(0), Flex::new());
        let lit = |view: Element, on: bool| {
            if on {
                view.button_style(ButtonStyle::Prominent)
            } else {
                view
            }
        };
        let (symbol, says) = match repeat {
            Repeat::Off => ("repeat", "Repeat"),
            Repeat::All => ("repeat", "Repeat: all"),
            Repeat::One => ("repeat.1", "Repeat: this song"),
        };
        let (play_symbol, play_says) = if playing {
            ("pause", "Pause")
        } else {
            ("play", "Play")
        };
        let place = Bind::new(move || at.min(length) as f64, move |to: f64| seek(to as u64));
        let controls = VStack![spacing: Spacing::Xs;
            HStack![spacing: Spacing::Small;
                lit(round("shuffle", if shuffle { "Shuffle: on" } else { "Shuffle" }, true, set_shuffle), shuffle),
                round("backward.end", "Previous", has, || step(false)),
                round(play_symbol, play_says, has || any, toggle).button_style(ButtonStyle::Prominent),
                round("forward.end", "Next", after, || step(true)),
                lit(round(symbol, says, true, set_repeat), repeat != Repeat::Off),
            ],
            HStack![spacing: Spacing::Small;
                quiet(time(at)).frame_width(48).frame_alignment(Alignment2D::TRAILING),
                Slider(place, 0.0..=length.max(1) as f64).disabled(length == 0).accessibility_label("Place in the song"),
                quiet(time(length)).frame_width(48).frame_alignment(Alignment2D::LEADING),
            ],
        ]
        .frame_width(360);
        let loud = Bind::new(move || volume * 100.0, |to: f64| set_volume(to / 100.0));
        let volume = HStack![spacing: Spacing::Small;
            Spacer(),
            SystemImage("speaker.wave.2").foreground(Token::Foreground.secondary()).accessibility_hidden(true),
            Slider(loud, 0.0..=100.0).accessibility_label("Volume of the music").frame_width(110),
        ]
        .frame_flex(fill().min(0).ideal(0), Flex::new());
        HStack![spacing: Spacing::Large; about, controls, volume].padding(Spacing::Medium)
    })
}
