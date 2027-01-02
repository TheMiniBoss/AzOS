//! The Notes app: texts in tabs. What is not saved stays from one day to the next.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use azos_core::apps::{Icon, NOTES};
use azos_core::files::{Entry, name_of};
use azos_core::notes::{self, Coding, Format, MOST};
use veka::foundation::{Key as Press, Modifiers};
use veka::prelude::*;
use veka::ui::views::{AlertAction, FILE_KIND, KeyPressResult, stack};
use veka::ui::{ContentType, UndoManager, run_on_main_thread};

use crate::desktop::Desktop;
use crate::files::{dropped, round};
use crate::settings::{note, quiet, symbol};
use crate::views::fill;
use crate::{files, system, theme};

/// The name of its window.
pub const WINDOW: &str = "notes";

/// The sizes of the letters.
const SIZES: std::ops::RangeInclusive<u32> = 9..=40;
const SIZE: u32 = 14;

#[derive(Clone)]
struct Note {
    id: u64,
    path: Option<PathBuf>,
    text: String,
    /// What the file holds; empty without a file.
    saved: String,
    format: Format,
    /// When the file was written, as far as Notes knows.
    written: Option<SystemTime>,
    /// Its file is being read: nothing to show, to change or to save yet.
    reading: bool,
    selected: Option<Range<usize>>,
    /// Its own, or Undo would change a note that is not on screen.
    history: UndoManager,
}

impl Note {
    fn new(text: String) -> Note {
        thread_local!(static LAST: Cell<u64> = const { Cell::new(0) });
        LAST.set(LAST.get() + 1);
        Note {
            id: LAST.get(),
            path: None,
            text,
            saved: String::new(),
            format: Format::default(),
            written: None,
            reading: false,
            selected: None,
            history: UndoManager::new(),
        }
    }

    fn is_changed(&self) -> bool {
        self.text != self.saved
    }

    /// The line and the column of the cursor, from 1.
    fn place(&self) -> (usize, usize) {
        let at = self.selected.as_ref().map_or(0, |s| s.end);
        let before = self.text.get(..at).unwrap_or(&self.text);
        let line = before.rsplit('\n').next().unwrap_or_default();
        (before.matches('\n').count() + 1, line.chars().count() + 1)
    }

    fn name(&self) -> String {
        match &self.path {
            Some(path) => name_of(path),
            None => notes::title(&self.text).unwrap_or_else(|| "Untitled".into()),
        }
    }
}

/// What to do once the note is saved.
#[derive(Clone, Copy, PartialEq)]
enum Then {
    Stay,
    Close,
}

#[derive(Clone, PartialEq)]
enum Question {
    /// Closing a note that is not saved.
    Close(u64),
    /// Another program has written its file.
    Over(u64, Then),
}

#[derive(Default)]
struct Notes {
    all: Vec<Note>,
    /// The id of the one on screen.
    now: u64,
    size: u32,
    question: Option<Question>,
    opening: bool,
    /// The note whose file is being chosen.
    naming: Option<(u64, Then)>,
    refused: Option<String>,
}

impl Notes {
    fn note(&self, id: u64) -> Option<&Note> {
        self.all.iter().find(|n| n.id == id)
    }

    fn note_mut(&mut self, id: u64) -> Option<&mut Note> {
        self.all.iter_mut().find(|n| n.id == id)
    }

    fn add(&mut self, note: Note) {
        self.now = note.id;
        // An empty one without a file gives its place.
        self.all.retain(|n| n.path.is_some() || !n.text.is_empty());
        self.all.push(note);
    }

    fn close(&mut self, id: u64) {
        let Some(at) = self.all.iter().position(|n| n.id == id) else {
            return;
        };
        self.all.remove(at);
        if self.all.is_empty() {
            self.all.push(Note::new(String::new()));
        }
        if self.now == id {
            self.now = self.all[at.min(self.all.len() - 1)].id;
        }
    }
}

thread_local! {
    static STATE: RefCell<Option<Shared<Notes>>> = const { RefCell::new(None) };
    static KEPT: RefCell<Option<UserDefaults>> = const { RefCell::new(None) };
    /// The changes so far: the last one of a run is kept.
    static CHANGES: Cell<u64> = const { Cell::new(0) };
}

fn state() -> Shared<Notes> {
    STATE.with_borrow_mut(|s| s.get_or_insert_with(|| Shared::new(kept_notes())).clone())
}

/// Declares its window, which opens when it is asked for.
pub fn declare(app: App) -> App {
    let window = Window::new("Notes")
        .size(Size::new(820.0, 620.0))
        .min_size(Size::new(480.0, 320.0));
    app.window_group(WINDOW, window, || {
        window_view(state()).on_close_request(|| {
            keep();
            dismiss_window();
        })
    })
}

/// Its icon in the Dock.
pub fn start(desktop: &Shared<Desktop>) {
    let drawn = ImageRenderer::new(symbol("note.text", 0xE0A400, 64.0))
        .is_opaque(false)
        .scale(2.0)
        .rgba();
    match drawn {
        Ok((width, height, rgba)) => desktop.update(|d| {
            d.add_icon(NOTES.into(), Icon { width, height, rgba });
        }),
        Err(e) => eprintln!("AzOS: no icon for the notes: {e}"),
    }
}

pub fn open() {
    open_window(WINDOW);
}

/// Files opens these in Notes.
pub fn is_note(entry: &Entry) -> bool {
    const KINDS: [&str; 7] = ["txt", "text", "log", "md", "markdown", "ini", "nfo"];
    !entry.folder
        && entry.size.is_some_and(|size| size <= MOST)
        && entry.extension().is_some_and(|e| KINDS.contains(&e.as_str()))
}

/// On these files, each in its tab.
pub fn open_on(paths: Vec<PathBuf>) {
    open_window(WINDOW);
    let notes = state();
    notes.update(|n| n.refused = None);
    for path in paths {
        let there = notes.with(|n| {
            n.all
                .iter()
                .find(|n| n.path.as_ref() == Some(&path))
                .map(|n| n.id)
        });
        if let Some(id) = there {
            notes.update(|n| n.now = id);
            continue;
        }
        thread::spawn(move || {
            let read = read(&path);
            run_on_main_thread(move || {
                state().update(|n| match read {
                    Ok(_) if n.all.iter().any(|n| n.path.as_ref() == Some(&path)) => {}
                    Ok((text, format, written)) => n.add(Note {
                        path: Some(path),
                        saved: text.clone(),
                        format,
                        written,
                        ..Note::new(text)
                    }),
                    Err(why) => n.refused = Some(format!("“{}” does not open. {why}", name_of(&path))),
                });
                changed();
            });
        });
    }
}

type Read = (String, Format, Option<SystemTime>);

fn read(path: &Path) -> Result<Read, String> {
    let facts = std::fs::metadata(path).map_err(|e| system::why(&e))?;
    if facts.len() > MOST {
        return Err("It is too large for Notes.".into());
    }
    let bytes = std::fs::read(path).map_err(|e| system::why(&e))?;
    let (text, format) = notes::read(&bytes).ok_or("It is not a text.")?;
    Ok((text, format, facts.modified().ok()))
}

// From one day to the next

const TABS: &str = "tabs";
const NOW: &str = "now";
const LETTERS: &str = "size";

/// Where the notes stay, apart from the settings: they may be long.
fn kept() -> UserDefaults {
    KEPT.with_borrow_mut(|k| {
        k.get_or_insert_with(|| match veka::ui::app_data_dir() {
            Some(folder) => UserDefaults::file(folder.join("notes.json")),
            None => UserDefaults::in_memory(),
        })
        .clone()
    })
}

/// A moment as words, and back.
fn moment(time: Option<SystemTime>) -> String {
    time.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(String::new(), |d| d.as_nanos().to_string())
}

fn kept_notes() -> Notes {
    let store = kept();
    let mut notes = Notes {
        size: store.get(LETTERS).filter(|s| SIZES.contains(s)).unwrap_or(SIZE),
        ..Notes::default()
    };
    for tab in store.get::<Vec<Vec<String>>>(TABS).unwrap_or_default() {
        let [path, format, written, changed, text] = tab.as_slice() else {
            continue;
        };
        let path = (!path.is_empty()).then(|| PathBuf::from(path));
        let note = Note {
            format: Format::from_name(format).unwrap_or_default(),
            written: written
                .parse()
                .ok()
                .map(|n| SystemTime::UNIX_EPOCH + Duration::from_nanos(n)),
            reading: changed.is_empty() && path.is_some(),
            ..Note::new(text.clone())
        };
        if let Some(path) = path.clone().filter(|_| note.reading) {
            read_again(note.id, path);
        }
        notes.all.push(Note { path, ..note });
    }
    if notes.all.is_empty() {
        notes.all.push(Note::new(String::new()));
    }
    let now = store.get::<usize>(NOW).unwrap_or(0).min(notes.all.len() - 1);
    notes.now = notes.all[now].id;
    notes
}

/// Reads the file of a note that had no change. Not while the window waits: its drive may be gone.
fn read_again(id: u64, path: PathBuf) {
    thread::spawn(move || {
        let read = read(&path);
        run_on_main_thread(move || {
            state().update(|n| match read {
                Ok((text, format, written)) => {
                    if let Some(note) = n.note_mut(id) {
                        note.saved = text.clone();
                        (note.text, note.format, note.written) = (text, format, written);
                        note.reading = false;
                    }
                }
                Err(why) => {
                    n.close(id);
                    n.refused = Some(format!("“{}” does not open. {why}", name_of(&path)));
                }
            });
        });
    });
}

fn keep() {
    let (tabs, now, size) = state().with(|n| {
        let tabs: Vec<Vec<String>> = n
            .all
            .iter()
            .map(|note| {
                let changed = note.is_changed();
                vec![
                    note.path
                        .as_ref()
                        .map_or(String::new(), |p| p.display().to_string()),
                    note.format.name(),
                    moment(note.written),
                    if changed { "changed".into() } else { String::new() },
                    if changed { note.text.clone() } else { String::new() },
                ]
            })
            .collect();
        let now = n.all.iter().position(|note| note.id == n.now).unwrap_or(0);
        (tabs, now, n.size)
    });
    let store = kept();
    store.set(TABS, &tabs);
    store.set(NOW, &now);
    store.set(LETTERS, &size);
}

/// Keeps the notes once the user pauses.
fn changed() {
    let mine = CHANGES.get() + 1;
    CHANGES.set(mine);
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(700));
        run_on_main_thread(move || {
            if CHANGES.get() == mine {
                keep();
            }
        });
    });
}

// What the user does

fn now(notes: &Shared<Notes>) -> u64 {
    notes.with(|n| n.now)
}

fn show(notes: &Shared<Notes>, id: u64) {
    notes.update(|n| {
        n.now = id;
        n.refused = None;
    });
    changed();
}

fn new(notes: &Shared<Notes>) {
    notes.update(|n| n.add(Note::new(String::new())));
    changed();
}

fn beside(notes: &Shared<Notes>, step: isize) {
    let to = notes.with(|n| {
        let at = n.all.iter().position(|note| note.id == n.now)? as isize;
        n.all
            .get((at + step).rem_euclid(n.all.len() as isize) as usize)
            .map(|n| n.id)
    });
    if let Some(to) = to {
        show(notes, to);
    }
}

fn close(notes: &Shared<Notes>, id: u64) {
    notes.update(|n| {
        if n.note(id).is_some_and(Note::is_changed) {
            n.now = id;
            n.question = Some(Question::Close(id));
        } else {
            n.close(id);
        }
    });
    changed();
}

fn save(notes: &Shared<Notes>, id: u64, then: Then) {
    save_over(notes, id, then, false);
}

/// Writes it in its file, or asks for one. `over`: whatever another program wrote there.
fn save_over(notes: &Shared<Notes>, id: u64, then: Then, over: bool) {
    let Some(note) = notes.with(|n| n.note(id).filter(|n| !n.reading).cloned()) else {
        return;
    };
    let Some(path) = note.path.clone() else {
        notes.update(|n| n.naming = Some((id, then)));
        return;
    };
    notes.update(|n| n.refused = None);
    let (text, format, known) = (note.text, note.format, note.written);
    thread::spawn(move || {
        let there = std::fs::metadata(&path).and_then(|f| f.modified()).ok();
        // A file that is gone is written again.
        let changed = !over && there.is_some() && there != known;
        let (bytes, format) = bytes(&text, format);
        let result = (!changed).then(|| {
            std::fs::write(&path, bytes).map_err(|e| system::why(&e))?;
            Ok(std::fs::metadata(&path).and_then(|f| f.modified()).ok())
        });
        run_on_main_thread(move || match result {
            None => state().update(|n| n.question = Some(Question::Over(id, then))),
            Some(result) => written(id, path, text, format, result, then),
        });
    });
}

/// In its format, or in UTF-8 when that one lacks a letter.
fn bytes(text: &str, format: Format) -> (Vec<u8>, Format) {
    let all = Format {
        coding: Coding::Utf8,
        ..format
    };
    match notes::write(text, format) {
        Some(bytes) => (bytes, format),
        None => (notes::write(text, all).unwrap_or_default(), all),
    }
}

/// The file holds `text` now, or Windows says why not.
fn written(
    id: u64,
    path: PathBuf,
    text: String,
    format: Format,
    result: Result<Option<SystemTime>, String>,
    then: Then,
) {
    state().update(|n| match result {
        Err(why) => n.refused = Some(format!("“{}” was not saved. {why}", name_of(&path))),
        Ok(written) => {
            if let Some(note) = n.note_mut(id) {
                note.path = Some(path);
                note.saved = text;
                note.format = format;
                note.written = written;
                // The user may have gone on writing.
                if then == Then::Close && !note.is_changed() {
                    n.close(id);
                }
            }
        }
    });
    changed();
}

fn resize(notes: &Shared<Notes>, size: impl Fn(u32) -> u32) {
    notes.update(|n| n.size = size(n.size).clamp(*SIZES.start(), *SIZES.end()));
    changed();
}

// The window

fn window_view(notes: Shared<Notes>) -> Element {
    component(move || {
        let (refused, now) = notes.with(|n| (n.refused.clone(), n.now));
        let act = |action: fn(&Shared<Notes>)| {
            let notes = notes.clone();
            move || action(&notes)
        };
        let mut parts = vec![tabs(&notes)];
        parts.extend(refused.map(|why| note("exclamationmark.triangle", &why).padding(Spacing::Small)));
        parts.push(editor(&notes, now));
        parts.push(footer(&notes));
        let view = stack(Axis::Vertical, 0, parts).toolbar(vec![
            round("plus", "New", true, act(new)),
            round("folder", "Open", true, act(|n| n.update(|n| n.opening = true))),
            round(
                "square.and.arrow.down",
                "Save",
                true,
                act(|n| save(n, self::now(n), Then::Stay)),
            ),
        ]);
        let keys = notes.clone();
        let view = view
            .on_any_key_press(move |press| shortcut(&keys, press.key, press.modifiers))
            .drop_destination(&[FILE_KIND], |items, _| open_on(dropped(&items)));
        questions(&notes, dialogs(&notes, view))
            .background(Token::WindowBackground)
            .theme(theme::theme())
    })
}

fn shortcut(notes: &Shared<Notes>, key: Press, held: Modifiers) -> KeyPressResult {
    let shift = held.contains(Modifiers::SHIFT);
    match key {
        _ if !held.contains(Modifiers::COMMAND) => return KeyPressResult::Ignored,
        Press::Tab => beside(notes, if shift { -1 } else { 1 }),
        Press::Character('n' | 't') => new(notes),
        Press::Character('o') => notes.update(|n| n.opening = true),
        Press::Character('s') if shift => {
            notes.update(|n| {
                n.naming = n.note(n.now).filter(|n| !n.reading).map(|n| (n.id, Then::Stay));
            });
        }
        Press::Character('s') => save(notes, now(notes), Then::Stay),
        Press::Character('w') => close(notes, now(notes)),
        Press::Character('+' | '=') => resize(notes, |s| s + 1),
        Press::Character('-') => resize(notes, |s| s - 1),
        Press::Character('0') => resize(notes, |_| SIZE),
        _ => return KeyPressResult::Ignored,
    }
    KeyPressResult::Handled
}

fn tabs(notes: &Shared<Notes>) -> Element {
    let notes = notes.clone();
    component(move || {
        let (all, now) = notes.with(|n| {
            let all: Vec<_> = n
                .all
                .iter()
                .map(|n| (n.id, n.name(), n.is_changed(), n.path.clone()))
                .collect();
            (all, n.now)
        });
        let tabs = all.into_iter().map(|(id, name, is_changed, path)| {
            let (shows, closes) = (notes.clone(), notes.clone());
            let words = if is_changed {
                format!("{name} •")
            } else {
                name.clone()
            };
            let title = ButtonWith(
                Text(words)
                    .line_limit(1)
                    .foreground(Token::Foreground)
                    .font_weight(if id == now {
                        Weight::SemiBold
                    } else {
                        Weight::Regular
                    }),
                move || show(&shows, id),
            )
            .button_style(ButtonStyle::Plain)
            .help(path.as_ref().map_or(name.clone(), |p| p.display().to_string()));
            let close = ButtonWith(
                SystemImage("xmark")
                    .font(Font::Caption2)
                    .foreground(Token::Foreground.secondary())
                    .frame(20.0, 20.0),
                move || close(&closes, id),
            )
            .button_style(ButtonStyle::Plain)
            .accessibility_label(format!("Close {name}"))
            .help("Close");
            let tab = HStack![spacing: Spacing::Small; title, close]
                .padding_hv(Spacing::Medium, Spacing::Small)
                .background_shape(
                    Token::Foreground.opacity(if id == now { 0.09 } else { 0.0 }),
                    Shape::RoundedRectangle(CornerRadii::all(10.0)),
                );
            match path {
                Some(path) => {
                    let (shown, copied) = (path.clone(), path);
                    tab.context_menu(vec![
                        Button("Show in Files", move || files::reveal(shown.clone())),
                        Button("Copy the file", move || {
                            system::copy_files(std::slice::from_ref(&copied), false, WINDOW);
                        }),
                    ])
                }
                None => tab,
            }
            .id(id as i64)
        });
        let tabs = stack(Axis::Horizontal, Spacing::Small, tabs.collect());
        ScrollView![ScrollAxes::HORIZONTAL; tabs.padding_hv(Spacing::Medium, Spacing::Small)]
            .frame_flex(fill(), Flex::new().min(48.0).max(48.0))
    })
}

fn editor(notes: &Shared<Notes>, id: u64) -> Element {
    let notes = notes.clone();
    component(move || {
        let focused = State::new(true);
        let (size, reading, history) = notes.with(|n| {
            let note = n.note(id);
            (
                n.size,
                note.is_some_and(|n| n.reading),
                note.map(|n| n.history.clone()),
            )
        });
        let (reads, writes) = (notes.clone(), notes.clone());
        let text = Bind::new(
            move || reads.with(|n| n.note(id).map_or(String::new(), |n| n.text.clone())),
            move |text: String| {
                writes.update(|n| {
                    if let Some(note) = n.note_mut(id) {
                        note.text = notes::plain(&text);
                    }
                });
                changed();
            },
        );
        let (reads, writes) = (notes.clone(), notes.clone());
        let selected = Bind::new(
            move || reads.with(|n| n.note(id).and_then(|n| n.selected.clone())),
            move |selected| {
                writes.update(|n| {
                    if let Some(note) = n.note_mut(id) {
                        note.selected = selected;
                    }
                });
            },
        );
        TextEditor(text)
            .text_selection(selected)
            .text_field_style_plain(true)
            .font(Font::System {
                size: size as f32,
                weight: Weight::Regular,
            })
            .accessibility_label("Text")
            .read_only(reading)
            .focused(focused)
            .undo_manager(history.unwrap_or_else(UndoManager::new))
            .padding_hv(Spacing::Medium, 0.0)
            .frame_flex(fill(), fill())
    })
    .id(id as i64)
}

fn footer(notes: &Shared<Notes>) -> Element {
    let notes = notes.clone();
    component(move || {
        let ((line, column), letters, format, size) = notes.with(|n| {
            let note = n.note(n.now);
            (
                note.map_or((1, 1), Note::place),
                note.map_or(0, |n| n.text.chars().count()),
                note.map_or(String::new(), |n| n.format.name()),
                n.size,
            )
        });
        let letters = match letters {
            1 => "1 character".into(),
            many => format!("{many} characters"),
        };
        let mut parts = vec![
            quiet(format!("Line {line}, column {column}")),
            quiet(letters),
            Spacer(),
        ];
        if size != SIZE {
            parts.push(quiet(format!("{} %", size * 100 / SIZE)));
        }
        parts.push(quiet(format));
        stack(Axis::Horizontal, Spacing::Large, parts)
            .padding_hv(Spacing::Large, Spacing::Small)
            .frame_flex(fill(), Flex::new())
    })
}

/// The dialogs of Windows that choose a file.
fn dialogs(notes: &Shared<Notes>, view: Element) -> Element {
    let (opening, naming) = notes.with(|n| (n.opening, n.naming));
    let note = naming.and_then(|(id, _)| notes.with(|n| n.note(id).cloned()));
    let (opens, names, done) = (notes.clone(), notes.clone(), notes.clone());
    let (name, kind) = match &note {
        Some(note) => {
            let own = note
                .path
                .as_ref()
                .and_then(|p| p.extension()?.to_str())
                .unwrap_or("txt");
            let name = note.name();
            let name = match note.path {
                Some(_) => name,
                None => {
                    let allowed = |c: char| !c.is_control() && !r#"\/:*?"<>|"#.contains(c);
                    let name: String = name.chars().filter(|&c| allowed(c)).collect();
                    format!("{}.txt", name.trim_matches([' ', '.']))
                }
            };
            (name, ContentType::new("Text", &[own]))
        }
        None => (String::new(), ContentType::plain_text()),
    };
    view.file_importer(
        Bind::new(move || opening, move |on| opens.update(|n| n.opening = on)),
        Vec::new(),
        true,
        |paths| {
            if let Ok(paths) = paths {
                open_on(paths);
            }
        },
    )
    .file_exporter_bytes(
        Bind::new(
            move || naming.is_some(),
            move |on: bool| {
                if !on {
                    names.update(|n| n.naming = None);
                }
            },
        ),
        {
            let note = note.clone();
            move || Ok(note.as_ref().map_or(Vec::new(), |n| bytes(&n.text, n.format).0))
        },
        kind,
        name,
        move |result| {
            let (Some(note), Some((id, then))) = (note.clone(), naming) else {
                return;
            };
            let format = bytes(&note.text, note.format).1;
            match result {
                Ok(path) => {
                    // Another tab on this file would write its old text over it.
                    done.update(|n| n.all.retain(|n| n.id == id || n.path.as_ref() != Some(&path)));
                    let time = std::fs::metadata(&path).and_then(|f| f.modified()).ok();
                    written(id, path, note.text, format, Ok(time), then);
                }
                Err(why) => done.update(|n| n.refused = Some(format!("It was not saved. {why}"))),
            }
        },
    )
}

fn questions(notes: &Shared<Notes>, view: Element) -> Element {
    let question = notes.with(|n| n.question.clone());
    let name = |id| notes.with(|n| n.note(id).map(Note::name).unwrap_or_default());
    let leaves = notes.clone();
    let (yes, no) = (notes.clone(), notes.clone());
    let (title, actions, about) = match question {
        None => (String::new(), Vec::new(), None),
        Some(Question::Close(id)) => (
            format!("Save “{}” before closing it?", name(id)),
            vec![
                AlertAction::cancel("Cancel"),
                AlertAction::destructive("Do not save", move || {
                    no.update(|n| n.close(id));
                    changed();
                }),
                AlertAction::new("Save", move || save(&yes, id, Then::Close)),
            ],
            Some("Without it, what you wrote is lost."),
        ),
        Some(Question::Over(id, then)) => (
            format!("“{}” has changed since Notes read it. Save over it?", name(id)),
            vec![
                AlertAction::cancel("Cancel"),
                AlertAction::destructive("Save over it", move || save_over(&yes, id, then, true)),
            ],
            Some("What the other program wrote is lost."),
        ),
    };
    let asked = question.is_some();
    view.alert(
        title,
        Bind::new(
            move || asked,
            move |on: bool| {
                if !on {
                    leaves.update(|n| n.question = None);
                }
            },
        ),
        actions,
        about,
    )
}
