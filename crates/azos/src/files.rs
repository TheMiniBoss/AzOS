//! The Files app: the folders of the user, and what can be done in them.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime};

use azos_core::apps::{FILES, Icon};
use azos_core::files::{
    Entry, Job, Way, by_name, can_take, free_name, in_order, name_of, refusal, same_drive, size, steps,
    summary,
};
use veka::foundation::{DropOperation, Key as Press, Modifiers};
use veka::graphics::CornerRadii;
use veka::prelude::*;
use veka::ui::run_on_main_thread;
use veka::ui::views::{
    ContentUnavailableView, FILE_KIND, KeyPressResult, Payload, SpatialTapGesture, TableSort, drop_operation,
    stack,
};

use crate::desktop::{Desktop, image};
use crate::settings::{note, quiet, symbol};
use crate::views::fill;
use crate::{system, theme};

/// The name of its window.
pub const WINDOW: &str = "files";

/// A folder of the sidebar.
#[derive(Clone, PartialEq)]
struct Place {
    name: String,
    symbol: &'static str,
    path: PathBuf,
}

/// A name that the user writes.
#[derive(Clone, PartialEq)]
enum Naming {
    Rename(PathBuf),
    NewFolder(PathBuf),
}

#[derive(Default)]
struct Files {
    way: Way,
    places: Vec<Place>,
    drives: Vec<Place>,
    /// Of the folder on screen; `None` until it is read.
    entries: Option<Result<Rc<Vec<Entry>>, String>>,
    /// By the name of the entry.
    chosen: HashSet<Key>,
    /// To choose once it is there: what has just been named.
    awaited: Option<String>,
    typed: String,
    sort: Option<TableSort>,
    /// The pictures are the first view: a double click and a drag work there.
    list: bool,
    hidden: bool,
    naming: Option<Naming>,
    draft: String,
    refused: Option<String>,
    pictures: HashMap<String, ImageData>,
}

thread_local! {
    static STATE: RefCell<Option<Shared<Files>>> = const { RefCell::new(None) };
    /// The pictures already asked for.
    static ASKED: RefCell<HashSet<String>> = RefCell::default();
}

/// The folder on screen, for the thread that follows it. `None` once the window is closed.
static FOLLOWED: Mutex<Option<PathBuf>> = Mutex::new(None);

fn state() -> Shared<Files> {
    STATE.with_borrow_mut(|s| s.get_or_insert_with(|| Shared::new(Files::default())).clone())
}

/// Declares its window, which opens when it is asked for.
pub fn declare(app: App) -> App {
    let window = Window::new("Files")
        .size(Size::new(980.0, 640.0))
        .min_size(Size::new(640.0, 400.0));
    app.window_group(WINDOW, window, || window_view(state()).on_appear(appeared))
}

/// Its icon in the Dock.
pub fn start(desktop: &Shared<Desktop>) {
    let drawn = ImageRenderer::new(symbol("folder.fill", 0x2F8BFF, 64.0))
        .is_opaque(false)
        .scale(2.0)
        .rgba();
    match drawn {
        Ok((width, height, rgba)) => desktop.update(|d| {
            d.add_icon(FILES.into(), Icon { width, height, rgba });
        }),
        Err(e) => eprintln!("AzOS: no icon for the files: {e}"),
    }
}

pub fn open() {
    open_window(WINDOW);
}

/// Opens on the folder of a file, with the file chosen.
pub fn reveal(file: PathBuf) {
    if let Some(folder) = file.parent() {
        let files = state();
        go(&files, folder.to_path_buf());
        files.update(|f| f.awaited = Some(name_of(&file)));
        read(&files);
    }
    open();
}

fn appeared() {
    let files = state();
    read_places(&files);
    if files.with(|f| f.way.now().is_none()) {
        let home = files.with(|f| f.places.first().map(|p| p.path.clone()));
        if let Some(home) = home {
            go(&files, home);
        }
    } else {
        read(&files);
    }
    follow();
}

fn read_places(files: &Shared<Files>) {
    const NAMES: [(&str, &str); 7] = [
        ("Home", "house"),
        ("Desktop", "desktopcomputer"),
        ("Documents", "doc.text"),
        ("Downloads", "arrow.down.circle"),
        ("Pictures", "photo"),
        ("Music", "music.note"),
        ("Videos", "film"),
    ];
    let places = NAMES.into_iter().zip(system::places());
    let places = places.filter_map(|((name, symbol), path)| {
        Some(Place {
            name: name.into(),
            symbol,
            path: path.filter(|p| p.is_dir())?,
        })
    });
    let drives = system::drives().into_iter().map(|d| Place {
        name: match d.name.as_str() {
            "" => format!("Disk ({})", d.letter),
            name => format!("{name} ({})", d.letter),
        },
        symbol: "internaldrive",
        // `C:` alone is the folder in use on the drive, not its root.
        path: PathBuf::from(d.letter).join(std::path::MAIN_SEPARATOR_STR),
    });
    let (places, drives) = (places.collect(), drives.collect());
    files.update(|f| (f.places, f.drives) = (places, drives));
}

// From folder to folder

fn go(files: &Shared<Files>, to: PathBuf) {
    walk(files, |way| {
        way.go(to);
    });
}

fn up(files: &Shared<Files>) {
    let above = files.with(|f| f.way.now().and_then(Path::parent).map(Path::to_path_buf));
    if let Some(above) = above {
        let from = files.with(|f| f.way.now().map(name_of));
        go(files, above);
        files.update(|f| f.awaited = from);
    }
}

fn walk(files: &Shared<Files>, step: impl FnOnce(&mut Way)) {
    let before = files.with(|f| f.way.clone());
    let mut way = before.clone();
    step(&mut way);
    if way.now() == before.now() {
        return;
    }
    files.update(|f| {
        f.way = way;
        f.entries = None;
        f.chosen.clear();
        f.awaited = None;
        f.typed.clear();
        f.refused = None;
        // Those of the kinds stay: they serve in every folder.
        f.pictures.retain(|of, _| of.starts_with('.'));
    });
    ASKED.with_borrow_mut(|a| a.retain(|of| of.starts_with('.')));
    read(files);
}

/// Reads the folder on screen, on another thread: a disk may take seconds to wake up.
fn read(files: &Shared<Files>) {
    let Some(path) = files.with(|f| f.way.now().map(Path::to_path_buf)) else {
        return;
    };
    *FOLLOWED.lock().unwrap() = Some(path.clone());
    thread::spawn(move || read_now(path));
}

fn read_now(path: PathBuf) {
    let entries = system::read_folder(&path).map(|mut all| {
        all.sort_by(in_order);
        all
    });
    run_on_main_thread(move || {
        let files = state();
        // The user may be elsewhere by now.
        if files.with(|f| f.way.now() == Some(&path)) {
            show(&files, entries);
        }
    });
}

fn show(files: &Shared<Files>, now: Result<Vec<Entry>, String>) {
    let same = files.with(|f| match (&f.entries, &now) {
        (Some(Ok(before)), Ok(now)) => **before == *now,
        (Some(Err(before)), Err(now)) => before == now,
        _ => false,
    });
    if same && files.with(|f| f.awaited.is_none()) {
        return;
    }
    files.update(|f| {
        let there = |name: &str| now.as_ref().is_ok_and(|all| all.iter().any(|e| e.name == name));
        f.chosen
            .retain(|key| matches!(key, Key::Str(name) if there(name)));
        if let Some(name) = f.awaited.take_if(|name| there(name)) {
            f.chosen = HashSet::from([Key::from(name)]);
        }
        f.entries = Some(now.map(Rc::new));
    });
}

/// Reads the folder again when it changes, for as long as the window is open.
fn follow() {
    static RUNS: Mutex<bool> = Mutex::new(false);
    if std::mem::replace(&mut *RUNS.lock().unwrap(), true) {
        return;
    }
    thread::spawn(|| {
        let mut seen: Option<(PathBuf, Option<SystemTime>)> = None;
        loop {
            thread::sleep(Duration::from_secs(1));
            run_on_main_thread(|| {
                if veka::window_handle(WINDOW).is_none() {
                    *FOLLOWED.lock().unwrap() = None;
                }
            });
            let Some(path) = FOLLOWED.lock().unwrap().clone() else {
                break;
            };
            let changed = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            let now = Some((path.clone(), changed));
            if seen != now {
                // The first time too: it may have changed since it was read.
                seen = now;
                read_now(path);
            }
        }
        *RUNS.lock().unwrap() = false;
    });
}

// What is done to the files

/// What `system` says at the end of a job.
pub fn done(result: Result<(), String>) {
    let files = state();
    let refused = result.err();
    if files.with(|f| f.refused != refused) {
        files.update(|f| f.refused = refused);
    }
    read(&files);
}

impl Files {
    /// The entries to show, in order.
    fn shown(&self) -> Vec<Entry> {
        let typed = self.typed.trim().to_lowercase();
        let Some(Ok(entries)) = &self.entries else {
            return Vec::new();
        };
        let wanted = |e: &&Entry| (self.hidden || !e.hidden) && e.name.to_lowercase().contains(&typed);
        entries.iter().filter(wanted).cloned().collect()
    }

    fn chosen(&self) -> Vec<Entry> {
        let mut shown = self.shown();
        shown.retain(|e| self.chosen.contains(&key(e)));
        shown
    }
}

fn key(entry: &Entry) -> Key {
    Key::from(entry.name.as_str())
}

fn paths(entries: &[Entry]) -> Vec<PathBuf> {
    entries.iter().map(|e| e.path.clone()).collect()
}

fn open_entry(files: &Shared<Files>, entry: &Entry) {
    if entry.folder {
        go(files, entry.path.clone());
    } else {
        system::open_file(entry.path.clone());
    }
}

fn open_chosen(files: &Shared<Files>) {
    let chosen = files.with(Files::chosen);
    match chosen.as_slice() {
        [one] => open_entry(files, one),
        // One window shows one folder.
        many => many
            .iter()
            .filter(|e| !e.folder)
            .for_each(|e| open_entry(files, e)),
    }
}

fn copy_chosen(files: &Shared<Files>, cut: bool) {
    let chosen = paths(&files.with(Files::chosen));
    if !chosen.is_empty() {
        system::copy_files(&chosen, cut);
    }
}

fn paste(files: &Shared<Files>) {
    let here = files.with(|f| f.way.now().map(Path::to_path_buf));
    let (Some(here), Some((copied, cut))) = (here, system::copied_files()) else {
        return;
    };
    if !cut {
        system::work(Job::Copy(copied, here));
    } else if can_take(&here, &copied) {
        system::work(Job::Move(copied, here));
        system::forget_files();
    }
}

fn recycle_chosen(files: &Shared<Files>) {
    let chosen = paths(&files.with(Files::chosen));
    if !chosen.is_empty() {
        system::work(Job::Recycle(chosen));
    }
}

fn ask_name(files: &Shared<Files>) {
    if let [one] = files.with(Files::chosen).as_slice() {
        files.update(|f| {
            f.draft = one.name.clone();
            f.naming = Some(Naming::Rename(one.path.clone()));
        });
    }
}

fn ask_folder(files: &Shared<Files>) {
    files.update(|f| {
        if let (Some(here), Some(Ok(entries))) = (f.way.now(), &f.entries) {
            f.draft = free_name("New folder", entries);
            f.naming = Some(Naming::NewFolder(here.to_path_buf()));
        }
    });
}

fn end_naming(files: &Shared<Files>) {
    let (naming, name) = files.with(|f| (f.naming.clone(), f.draft.trim().to_string()));
    let Some(naming) = naming.filter(|_| refusal(&name).is_none()) else {
        return;
    };
    files.update(|f| {
        f.naming = None;
        f.awaited = Some(name.clone());
    });
    match naming {
        Naming::Rename(path) if name_of(&path) == name => {}
        Naming::Rename(path) => system::work(Job::Rename(path, name)),
        Naming::NewFolder(here) => system::work(Job::NewFolder(here, name)),
    }
}

// The pictures

/// What the picture of an entry is kept under: its path when it has its own, or else its kind.
fn picture_of(entry: &Entry) -> String {
    if entry.has_own_picture() {
        entry.path.display().to_string()
    } else if entry.folder {
        "./".into()
    } else {
        format!(".{}", entry.extension().unwrap_or_default())
    }
}

/// Asks for it once, on a thread that reads them one at a time. Only the rows on screen come here.
fn ask_picture(of: &str, entry: &Entry) {
    static ASK: OnceLock<mpsc::Sender<(String, PathBuf)>> = OnceLock::new();
    if !ASKED.with_borrow_mut(|a| a.insert(of.into())) {
        return;
    }
    let ask = ASK.get_or_init(|| {
        let (ask, asked) = mpsc::channel::<(String, PathBuf)>();
        thread::spawn(move || {
            for (of, path) in asked {
                let Some(picture) = system::file_picture(&path) else {
                    continue;
                };
                run_on_main_thread(move || {
                    // The user may have left its folder.
                    if ASKED.with_borrow(|a| a.contains(&of))
                        && let Some(picture) = image(picture)
                    {
                        state().update(|f| f.pictures.insert(of, picture));
                    }
                });
            }
        });
        ask
    });
    let _ = ask.send((of.into(), entry.path.clone()));
}

fn picture(files: &Shared<Files>, entry: &Entry, side: f32) -> Element {
    let of = picture_of(entry);
    let faded = if entry.hidden { 0.5 } else { 1.0 };
    match files.with(|f| f.pictures.get(&of).cloned()) {
        Some(picture) => Image(picture).resizable().scaled_to_fit().frame(side, side),
        None => {
            ask_picture(&of, entry);
            SystemImage(if entry.folder { "folder" } else { "doc" })
                .font(Font::System {
                    size: side * 0.7,
                    weight: Weight::Regular,
                })
                .frame(side, side)
        }
    }
    .opacity(faded)
    .accessibility_hidden(true)
}

// The window

fn window_view(files: Shared<Files>) -> Element {
    component(move || {
        let title = files.with(|f| f.way.now().map(name_of)).unwrap_or_default();
        let named = files.with(|f| f.naming.is_some());
        let closing = files.clone();
        let naming = Bind::new(
            move || named,
            move |on: bool| {
                if !on {
                    closing.update(|f| f.naming = None);
                }
            },
        );
        NavigationSplitView(
            sidebar(&files).navigation_split_view_column_width(190.0, 214.0, 260.0),
            folder_view(&files),
        )
        .sidebar_toggle(false)
        .into_element()
        .accessibility_label(title)
        .sheet(naming, naming_view(&files))
        .background(Token::WindowBackground)
        .theme(theme::theme())
    })
}

fn sidebar(files: &Shared<Files>) -> Element {
    let (places, drives, now) = files.with(|f| {
        (
            f.places.clone(),
            f.drives.clone(),
            f.way.now().map(Path::to_path_buf),
        )
    });
    let name = |path: &Path| Key::from(path.display().to_string());
    let all: Vec<Place> = places.iter().chain(&drives).cloned().collect();
    let here = all
        .iter()
        .find(|p| Some(&p.path) == now.as_ref())
        .map(|p| name(&p.path));
    let chosen = files.clone();
    let selection = ListSelection::Single {
        get: Rc::new(move || here.clone()),
        set: Rc::new(move |key| {
            if let Some(place) = all.iter().find(|p| Some(name(&p.path)) == key) {
                go(&chosen, place.path.clone());
            }
        }),
    };
    let row = |place: &Place| {
        let words = HStack![spacing: Spacing::Small;
            SystemImage(place.symbol).frame_width(20),
            Text(place.name.clone()).line_limit(1),
            Spacer(),
        ];
        takes_files(words.into_element(), place.path.clone()).id(place.path.display().to_string())
    };
    List![selection: selection;
        Section("Places", vec![ForEach(places, row)]),
        Section("Drives", vec![ForEach(drives, row)]),
    ]
}

fn round(symbol: &str, name: &str, on: bool, action: impl FnMut() + 'static) -> Element {
    ButtonWith(Label(name, symbol).label_style(LabelStyle::IconOnly), action)
        .disabled(!on)
        .accessibility_label(name)
        .help(name)
}

fn folder_view(files: &Shared<Files>) -> Element {
    let files = files.clone();
    component(move || {
        let (way, list, refused) = files.with(|f| (f.way.clone(), f.list, f.refused.clone()));
        let act = |action: fn(&Shared<Files>)| {
            let files = files.clone();
            move || action(&files)
        };
        let has_above = way.now().is_some_and(|p| p.parent().is_some());
        let (other, other_name) = if list {
            ("square.grid.2x2", "Show as pictures")
        } else {
            ("list.bullet", "Show as a list")
        };
        let typed = files.clone();
        let text = files.with(|f| f.typed.clone());
        let search = Bind::new(move || text.clone(), move |text| typed.update(|f| f.typed = text));
        let mut parts = vec![path_view(&files, way.now())];
        parts.extend(refused.map(|why| {
            note("exclamationmark.triangle", &format!("This was not done. {why}")).padding(Spacing::Small)
        }));
        parts.push(content(&files).frame_flex(fill(), fill()));
        parts.push(footer(&files));
        stack(Axis::Vertical, 0, parts)
            .toolbar(vec![
                ToolbarItem(
                    ToolbarItemPlacement::Navigation,
                    round(
                        "chevron.left",
                        "Back",
                        way.can_go_back(),
                        act(|f| walk(f, Way::back)),
                    ),
                ),
                ToolbarItem(
                    ToolbarItemPlacement::Navigation,
                    round(
                        "chevron.right",
                        "Forward",
                        way.can_go_forward(),
                        act(|f| walk(f, Way::forward)),
                    ),
                ),
                ToolbarItem(
                    ToolbarItemPlacement::Navigation,
                    round("arrow.up", "Up", has_above, act(up)),
                ),
                round("folder.badge.plus", "New folder", true, act(ask_folder)),
                round(other, other_name, true, act(|f| f.update(|f| f.list = !f.list))),
            ])
            .searchable(search, SearchFieldPlacement::Toolbar, "Search this folder")
    })
}

/// The way from the drive, where each folder opens.
fn path_view(files: &Shared<Files>, now: Option<&Path>) -> Element {
    /// The first ones of a long path give way to the last ones.
    const MOST: usize = 5;
    let mut steps = now.map(steps).unwrap_or_default();
    let cut = steps.len().saturating_sub(MOST);
    steps.drain(..cut);
    let last = steps.len().saturating_sub(1);
    let mut parts = Vec::new();
    for (i, (name, path)) in steps.into_iter().enumerate() {
        if i > 0 {
            parts.push(
                SystemImage("chevron.right")
                    .font(Font::Caption)
                    .foreground(Token::Foreground.secondary())
                    .accessibility_hidden(true),
            );
        }
        let (go_to, to) = (files.clone(), path.clone());
        let name = Text(name).line_limit(1);
        let step = if i == last {
            name.font_weight(Weight::SemiBold)
        } else {
            ButtonWith(name, move || go(&go_to, to.clone())).button_style(ButtonStyle::Borderless)
        };
        parts.push(takes_files(step, path));
    }
    parts.push(Spacer());
    stack(Axis::Horizontal, Spacing::Small, parts)
        .padding_hv(Spacing::Large, Spacing::Small)
        .frame_flex(fill(), Flex::new())
}

fn footer(files: &Shared<Files>) -> Element {
    let words = files.with(|f| {
        let chosen = f.chosen();
        summary(f.shown().len(), &chosen.iter().collect::<Vec<_>>())
    });
    HStack![quiet(words), Spacer()]
        .padding_hv(Spacing::Large, Spacing::Small)
        .frame_flex(fill(), Flex::new())
}

fn content(files: &Shared<Files>) -> Element {
    let (entries, typed, here) = files.with(|f| {
        (
            f.entries.clone(),
            f.typed.clone(),
            f.way.now().map(Path::to_path_buf),
        )
    });
    let Some(here) = here else {
        return Spacer();
    };
    match entries {
        None => return ProgressView().frame_flex(fill(), fill()),
        Some(Err(why)) => {
            return ContentUnavailableView::new("This folder does not open", "lock")
                .description(why)
                .into_element();
        }
        Some(Ok(_)) => {}
    }
    let shown = files.with(Files::shown);
    let view = if !shown.is_empty() {
        if files.with(|f| f.list) {
            table(files, shown)
        } else {
            grid(files, shown)
        }
    } else if typed.trim().is_empty() {
        ContentUnavailableView::new("This folder is empty", "folder").into_element()
    } else {
        ContentUnavailableView::search(typed).into_element()
    };
    let view = view
        .frame_flex(fill(), fill())
        .content_shape(Shape::Rectangle)
        .context_menu(menu(files));
    keys(files, takes_files(view, here))
}

fn table(files: &Shared<Files>, shown: Vec<Entry>) -> Element {
    let sort = files.with(|f| f.sort);
    let (chosen, sorted) = (files.clone(), files.clone());
    let now = files.with(|f| f.chosen.clone());
    let selection = ListSelection::Multi {
        get: Rc::new(move || now.clone()),
        set: Rc::new(move |keys| chosen.update(|f| f.chosen = keys)),
    };
    let sort = Bind::new(move || sort, move |sort| sorted.update(|f| f.sort = sort));
    // No gesture here: the row would no longer take its click (VEKA_MANQUES.md, 14).
    let cell = |files: &Shared<Files>, build: fn(&Shared<Files>, &Entry) -> Element| {
        let files = files.clone();
        move |entry: &Entry| {
            let view = build(&files, entry)
                .frame_flex(fill(), Flex::new())
                .frame_alignment(Alignment2D::LEADING);
            if entry.folder {
                takes_files(view, entry.path.clone())
            } else {
                view
            }
        }
    };
    Table(
        shown,
        key,
        vec![
            TableColumn(
                "Name",
                cell(files, |files, entry| {
                    HStack![spacing: Spacing::Small;
                        picture(files, entry, 22.0),
                        Text(entry.name.clone()).line_limit(1),
                    ]
                    .into_element()
                }),
            )
            .width_range(160.0, 320.0, 1000.0)
            .weight(3.0)
            .sort_by(in_order),
            TableColumn(
                "Changed",
                cell(files, |_, entry| {
                    Text(entry.changed.map_or(String::new(), |m| m.to_string())).line_limit(1)
                }),
            )
            .width_range(80.0, 150.0, 260.0)
            .sort_by(|a, b| a.changed.cmp(&b.changed)),
            TableColumn("Kind", cell(files, |_, entry| Text(entry.kind()).line_limit(1)))
                .width_range(60.0, 100.0, 220.0)
                .sort_by(|a, b| a.kind().cmp(&b.kind()).then_with(|| by_name(&a.name, &b.name))),
            TableColumn(
                "Size",
                cell(files, |_, entry| {
                    Text(entry.size.map_or(String::new(), size)).line_limit(1)
                }),
            )
            .width_range(50.0, 80.0, 160.0)
            .sort_by(|a, b| a.size.cmp(&b.size)),
        ],
    )
    .selection(selection)
    .sort_order(sort)
    .alternating_rows(false)
    .into_element()
}

fn grid(files: &Shared<Files>, shown: Vec<Entry>) -> Element {
    let files = files.clone();
    let cells = ForEach(shown, move |entry: &Entry| {
        let on = files.with(|f| f.chosen.contains(&key(entry)));
        let shade = if on {
            Token::Tint.opacity(0.28)
        } else {
            Color::hex(0).opacity(0.0).into()
        };
        let view = VStack![spacing: Spacing::Small;
            picture(&files, entry, 72.0),
            Text(entry.name.clone()).font(Font::Footnote).line_limit(2).multiline_text_alignment(TextAlignment::Center),
        ]
        .padding(Spacing::Small)
        .frame_flex(fill(), Flex::new())
        .background_shape(shade, Shape::RoundedRectangle(CornerRadii::all(10.0)))
;
        let (choosing, of) = (files.clone(), key(entry));
        let (right, pointed) = (files.clone(), key(entry));
        let view = view
            .on_right_click(move |_| {
                if !right.with(|f| f.chosen.contains(&pointed)) {
                    right.update(|f| f.chosen = HashSet::from([pointed.clone()]));
                }
            })
            .simultaneous_gesture(SpatialTapGesture::new().on_ended(move |tap| {
                choosing.update(|f| {
                    if !tap.modifiers.contains(Modifiers::COMMAND) {
                        f.chosen = HashSet::from([of.clone()]);
                    } else if !f.chosen.remove(&of) {
                        f.chosen.insert(of.clone());
                    }
                });
            }));
        handled(&files, view, entry).id(entry.name.clone())
    });
    let cells = LazyVGrid(vec![GridItem::adaptive(112.0)], cells).spacing(Spacing::Small);
    ScrollView![cells.into_element().padding(Spacing::Medium)].focusable()
}

/// A double click opens it, and it goes where it is dragged, with the others that are chosen.
fn handled(files: &Shared<Files>, view: Element, entry: &Entry) -> Element {
    let chosen = files.with(Files::chosen);
    let moved = if chosen.iter().any(|e| e.name == entry.name) {
        paths(&chosen)
    } else {
        vec![entry.path.clone()]
    };
    let view = view
        .draggable(Payload::files(moved.iter().map(|p| p.display().to_string())))
        .drag_operations(&[DropOperation::Move, DropOperation::Copy]);
    let view = if entry.folder {
        takes_files(view, entry.path.clone())
    } else {
        view
    };
    let (files, of) = (files.clone(), entry.clone());
    view.simultaneous_gesture(
        SpatialTapGesture::new()
            .count(2)
            .on_ended(move |_| open_entry(&files, &of)),
    )
}

/// The files dropped on a view go in its folder: moved within a drive, copied from another one, or what the keys ask.
fn takes_files(view: Element, folder: PathBuf) -> Element {
    let dropped = |items: &[veka::ui::views::DragItem]| -> Vec<PathBuf> {
        items
            .iter()
            .filter_map(|i| i.as_text())
            .map(PathBuf::from)
            .collect()
    };
    let (to, within) = (folder.clone(), folder.clone());
    view.drop_destination(&[FILE_KIND], move |items, _| {
        let (paths, to) = (dropped(&items), to.clone());
        system::work(match drop_operation() {
            DropOperation::Move => Job::Move(paths, to),
            _ => Job::Copy(paths, to),
        });
    })
    .drop_accepts(move |items, _| can_take(&within, &dropped(items)))
    .drop_operation(move |proposal| {
        let near = dropped(proposal.items).iter().all(|f| same_drive(f, &folder));
        let usual = if near {
            DropOperation::Move
        } else {
            DropOperation::Copy
        };
        let fits = |o: &DropOperation| *o != DropOperation::Link && proposal.offer.allowed.contains(*o);
        [proposal.offer.requested, Some(usual), Some(DropOperation::Copy)]
            .into_iter()
            .flatten()
            .find(fits)
    })
}

fn menu(files: &Shared<Files>) -> Vec<Element> {
    let (chosen, hidden) = files.with(|f| (f.chosen(), f.hidden));
    let act = |action: fn(&Shared<Files>)| {
        let files = files.clone();
        move || action(&files)
    };
    let mut items = Vec::new();
    if !chosen.is_empty() {
        items.push(Button("Open", act(open_chosen)));
        if let [one] = chosen.as_slice() {
            let (with, shown) = (one.path.clone(), one.path.clone());
            if !one.folder {
                items.push(Button("Open with…", move || {
                    system::open_file_with(with.clone())
                }));
            }
            items.push(Button("Show in Windows Explorer", move || {
                system::reveal(shown.clone())
            }));
        }
        items.push(Divider());
        items.push(Button("Cut", act(|f| copy_chosen(f, true))));
        items.push(Button("Copy", act(|f| copy_chosen(f, false))));
    }
    items.push(Button("Paste", act(paste)));
    if !chosen.is_empty() {
        let list: Vec<_> = chosen.iter().map(|e| e.path.display().to_string()).collect();
        items.push(Button("Copy path", move || {
            veka::ui::set_clipboard_text(&list.join("\n"));
        }));
        items.push(Divider());
        if chosen.len() == 1 {
            items.push(Button("Rename…", act(ask_name)));
        }
        items.push(Button("Move to Recycle Bin", act(recycle_chosen)).role(ButtonRole::Destructive));
    }
    items.push(Divider());
    items.push(Button("New folder…", act(ask_folder)));
    items.push(Button("Refresh", act(read)));
    let shows = files.clone();
    items.push(Toggle(
        "Show hidden files",
        Bind::new(move || hidden, move |on| shows.update(|f| f.hidden = on)),
    ));
    items
}

/// The keys of the Explorer. Around the files alone: in the search field, Delete takes a letter away.
fn keys(files: &Shared<Files>, view: Element) -> Element {
    let files = files.clone();
    view.on_any_key_press(move |press| {
        let command = press.modifiers == Modifiers::COMMAND;
        let action: fn(&Shared<Files>) = match press.key {
            Press::Enter => open_chosen,
            Press::Escape => |f| f.update(|f| f.chosen.clear()),
            Press::Delete => recycle_chosen,
            Press::Backspace => |f| walk(f, Way::back),
            Press::F(2) => ask_name,
            Press::F(5) => read,
            Press::ArrowUp if press.modifiers == Modifiers::ALT => up,
            Press::ArrowLeft if press.modifiers == Modifiers::ALT => |f| walk(f, Way::back),
            Press::ArrowRight if press.modifiers == Modifiers::ALT => |f| walk(f, Way::forward),
            Press::Character('c') if command => |f| copy_chosen(f, false),
            Press::Character('x') if command => |f| copy_chosen(f, true),
            Press::Character('v') if command => paste,
            Press::Character('a') if command => |f| {
                let all = f.with(Files::shown).iter().map(key).collect();
                f.update(|f| f.chosen = all);
            },
            _ => return KeyPressResult::Ignored,
        };
        action(&files);
        KeyPressResult::Handled
    })
}

fn naming_view(files: &Shared<Files>) -> Element {
    let files = files.clone();
    component(move || {
        let focused = State::new(true);
        let (naming, draft) = files.with(|f| (f.naming.clone(), f.draft.clone()));
        let open = naming.is_some();
        let (title, done) = match naming {
            Some(Naming::NewFolder(_)) => ("New folder", "Create"),
            _ => ("Rename", "Rename"),
        };
        let why = refusal(draft.trim());
        let (typed, enter, click, cancel) = (files.clone(), files.clone(), files.clone(), files.clone());
        let text = Bind::new(
            move || draft.clone(),
            move |text| typed.update(|f| f.draft = text),
        );
        VStack![alignment: Alignment::Leading, spacing: Spacing::Medium;
            Text(title).font(Font::Title3).font_weight(Weight::SemiBold),
            TextField("Name", text)
                .accessibility_label("Name")
                .focused(focused)
                .on_submit(move || end_naming(&enter)),
            quiet(why.unwrap_or(" ")),
            ActionRow(vec![
                Button("Cancel", move || cancel.update(|f| f.naming = None)).role(ButtonRole::Cancel),
                Button(done, move || end_naming(&click))
                    .role(ButtonRole::Primary)
                    .disabled(why.is_some()),
            ]),
        ]
        .padding(Spacing::Large)
        .frame_width(380)
        .on_change(open, move || focused.set(open))
    })
}
