//! Terminal: command lines, each in its tab. What programs write is read by `alacritty_terminal`, which also holds the
//! pseudo console; here are its colors, its keys and its drawing.

use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use alacritty_terminal::{
    event::{Event, EventListener, WindowSize},
    event_loop::{EventLoop, EventLoopSender, Msg},
    grid::{Dimensions, Scroll},
    index::{Column, Point as Place, Side},
    selection::{Selection, SelectionType},
    sync::FairMutex,
    term::{Config, Term, TermMode, cell::Flags, color::Colors, viewport_to_point},
    tty,
    vte::ansi::{Color as Ink, CursorShape, NamedColor, Rgb},
};
use azos_core::apps::{Icon, TERMINAL};
use veka::{
    foundation::{Cursor, Key as Press, Point},
    graphics::{Path as Drawn, Shape},
    prelude::*,
    text::{TextLine, TextStyle},
    ui::views::{MenuWithIcon, stack},
    ui::{
        EventCx, EventResult, KeyEvent, PointerButton, PointerEvent, Primitive, ScrollEvent, ScrollResult,
        TextInput, clipboard_text, run_on_main_thread, set_clipboard_text,
    },
};

use crate::{
    desktop::Desktop,
    settings::{note, symbol},
    system, theme,
    views::fill,
};

pub const WINDOW: &str = "terminal";
/// The sizes of the letters, in points.
const SIZES: std::ops::RangeInclusive<u32> = 8..=40;
const SIZE: u32 = 14;
/// Around the text, in points.
const EDGE: f32 = 10.0;
/// What fast programs write stays this far back.
const HISTORY: usize = 10_000;

const PAPER: u32 = 0x17181C;
const LETTERS: u32 = 0xE6E6EA;
const SELECTED: u32 = 0x3A4A6B;
/// Black, red, green, yellow, blue, magenta, cyan and white, then the same, brighter.
const INKS: [u32; 16] = [
    0x2A2C33, 0xF0616D, 0x7CC77B, 0xE3B95C, 0x5FA3F5, 0xC58AF0, 0x4FC4CF, 0xC9CAD1, //
    0x6B6E7A, 0xFF8089, 0x9BE29A, 0xFFD67E, 0x8ABEFF, 0xDDABFF, 0x7FE3EC, 0xFFFFFF,
];

// A command line

/// What the thread of a command line tells.
#[derive(Clone)]
struct Listener {
    id: u64,
    /// A redraw is on its way: a program that writes a lot asks for one at a time.
    waiting: Arc<AtomicBool>,
    line: Arc<OnceLock<EventLoopSender>>,
}

impl Listener {
    fn write(&self, text: String) {
        if let Some(line) = self.line.get() {
            let _ = line.send(Msg::Input(Cow::Owned(text.into_bytes())));
        }
    }
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let id = self.id;
        match event {
            Event::Wakeup => {
                if !self.waiting.swap(true, Ordering::AcqRel) {
                    let waiting = self.waiting.clone();
                    run_on_main_thread(move || {
                        waiting.store(false, Ordering::Release);
                        if let Some(tab) = tab(id) {
                            tab.changed();
                        }
                    });
                }
            }
            Event::PtyWrite(text) => self.write(text),
            Event::Title(title) => run_on_main_thread(move || rename(id, short(&title))),
            Event::ResetTitle => run_on_main_thread(move || rename(id, String::new())),
            Event::ClipboardStore(_, text) => run_on_main_thread(move || set_clipboard_text(&text)),
            Event::ColorRequest(index, answer) => self.write(answer(rgb(ink_at(index)))),
            Event::ChildExit(_) | Event::Exit => run_on_main_thread(move || close(id)),
            // Reading the clipboard is for the user, not for what runs in the terminal.
            _ => {}
        }
    }
}

/// The title that a shell gives to its window is often its own path.
fn short(title: &str) -> String {
    let name = title.rsplit(['\\', '/']).next().unwrap_or(title);
    match name.to_lowercase().strip_suffix(".exe") {
        Some("pwsh" | "powershell") => "PowerShell".into(),
        Some("cmd") => "Command Prompt".into(),
        Some(_) => name[..name.len() - 4].into(),
        None => title.into(),
    }
}

/// The size of the grid, in cells.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Grid {
    columns: usize,
    lines: usize,
}

impl Dimensions for Grid {
    fn total_lines(&self) -> usize {
        self.lines
    }
    fn screen_lines(&self) -> usize {
        self.lines
    }
    fn columns(&self) -> usize {
        self.columns
    }
}

struct Session {
    term: Arc<FairMutex<Term<Listener>>>,
    line: EventLoopSender,
    grid: Cell<Grid>,
    /// The size of a cell, in points.
    cell: Cell<(f32, f32)>,
    /// What a wheel has not turned into a line yet, in points.
    rolled: Cell<f32>,
    /// The button is down.
    held: Cell<bool>,
    /// The last press: its time, its place and how many came there in a row.
    pressed: Cell<(f64, Place, u32)>,
    /// Counts what changed: its view is drawn again.
    changes: Shared<u64>,
}

impl Session {
    fn new(id: u64, shell: &system::Shell) -> std::io::Result<Session> {
        let grid = Grid {
            columns: 80,
            lines: 24,
        };
        let listener = Listener {
            id,
            waiting: Arc::default(),
            line: Arc::default(),
        };
        let config = Config {
            scrolling_history: HISTORY,
            ..Config::default()
        };
        let term = Arc::new(FairMutex::new(Term::new(config, &grid, listener.clone())));
        let options = tty::Options {
            shell: Some(tty::Shell::new(shell.program.clone(), shell.arguments.clone())),
            working_directory: std::env::home_dir(),
            env: shell.variables.iter().cloned().collect(),
            ..tty::Options::default()
        };
        let console = tty::new(&options, window_size(grid), id)?;
        let events = EventLoop::new(term.clone(), listener.clone(), console, false, false)?;
        let line = events.channel();
        let _ = listener.line.set(line.clone());
        // It ends with the shell, or with `Msg::Shutdown`.
        events.spawn();
        Ok(Session {
            term,
            line,
            grid: Cell::new(grid),
            cell: Cell::new((8.0, 16.0)),
            rolled: Cell::new(0.0),
            held: Cell::new(false),
            pressed: Cell::new((f64::MIN, Place::default(), 0)),
            changes: Shared::new(0),
        })
    }

    fn changed(&self) {
        self.changes.update(|n| *n += 1);
    }

    /// What the user types: the view goes back to the last line.
    fn write(&self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        {
            let mut term = self.term.lock();
            term.scroll_display(Scroll::Bottom);
            term.selection = None;
        }
        self.changed();
        let _ = self.line.send(Msg::Input(Cow::Owned(bytes)));
    }

    fn paste(&self) {
        let Some(text) = clipboard_text() else { return };
        let marked = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        self.write(pasted(&text, marked));
    }

    /// Copies what is selected; false when nothing is.
    fn copy(&self) -> bool {
        let text = self.term.lock().selection_to_string().filter(|t| !t.is_empty());
        let Some(text) = text else { return false };
        set_clipboard_text(&text);
        self.term.lock().selection = None;
        self.changed();
        true
    }

    fn scroll(&self, scroll: Scroll) {
        self.term.lock().scroll_display(scroll);
        self.changed();
    }

    /// Gives the program the size of the view.
    fn fit(&self, size: Size, cell: (f32, f32)) {
        self.cell.set(cell);
        let cells =
            |room: f32, one: f32, least: usize| (((room - 2.0 * EDGE) / one) as usize).clamp(least, 1000);
        let grid = Grid {
            columns: cells(size.width, cell.0, 2),
            lines: cells(size.height, cell.1, 1),
        };
        if self.grid.replace(grid) != grid {
            self.term.lock().resize(grid);
            let _ = self.line.send(Msg::Resize(window_size(grid)));
        }
    }

    /// The cell under a point of the view, and the half of it.
    fn place(&self, at: Point) -> (Place, Side) {
        let (grid, (width, height)) = (self.grid.get(), self.cell.get());
        let x = ((at.x - EDGE) / width).clamp(0.0, grid.columns as f32 - 0.01);
        let y = ((at.y - EDGE) / height).clamp(0.0, grid.lines as f32 - 0.01);
        let back = self.term.lock().grid().display_offset();
        let side = if x.fract() < 0.5 { Side::Left } else { Side::Right };
        (
            viewport_to_point(back, Place::new(y as usize, Column(x as usize))),
            side,
        )
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.line.send(Msg::Shutdown);
    }
}

fn window_size(grid: Grid) -> WindowSize {
    WindowSize {
        num_lines: grid.lines as u16,
        num_cols: grid.columns as u16,
        cell_width: 8,
        cell_height: 16,
    }
}

/// A text as if it was typed. `marked`: the program tells a paste from the keys.
fn pasted(text: &str, marked: bool) -> Vec<u8> {
    let lines = text.replace("\r\n", "\r").replace('\n', "\r");
    if marked {
        // Without the sign that would end the paste early.
        format!("\x1b[200~{}\x1b[201~", lines.replace('\x1b', "")).into_bytes()
    } else {
        lines.into_bytes()
    }
}

/// What a key sends to the program. `None`: it writes a letter, which comes by itself, or it is not for the program.
/// `app`: the program asked for the other arrows.
fn sent(key: Press, held: Modifiers, app: bool) -> Option<Vec<u8>> {
    let (shift, alt, control) = (
        held.contains(Modifiers::SHIFT),
        held.contains(Modifiers::ALT),
        held.contains(Modifiers::CONTROL),
    );
    if held.contains(Modifiers::META) {
        return None;
    }
    let with = 1 + shift as u8 + 2 * alt as u8 + 4 * control as u8;
    let letter = |letter: char| match with {
        1 if app => format!("\x1bO{letter}"),
        1 => format!("\x1b[{letter}"),
        _ => format!("\x1b[1;{with}{letter}"),
    };
    let number = |number: u8| match with {
        1 => format!("\x1b[{number}~"),
        _ => format!("\x1b[{number};{with}~"),
    };
    let after = |text: &str| if alt { format!("\x1b{text}") } else { text.into() };
    let text = match key {
        // AltGr is both: it writes a letter.
        Press::Character(_) if alt && control => return None,
        Press::Character(c) if control => {
            let code = match c {
                'a'..='z' => c as u8 - b'a' + 1,
                ' ' | '2' => 0,
                '[' => 27,
                '\\' => 28,
                ']' => 29,
                '6' => 30,
                '-' => 31,
                _ => return None,
            };
            char::from(code).to_string()
        }
        // Alt and the space bar open the menu of the window.
        Press::Character(' ') => return None,
        Press::Character(c) if alt && shift => after(&c.to_uppercase().to_string()),
        Press::Character(c) if alt => after(&c.to_string()),
        Press::Character(_) => return None,
        Press::Enter => after("\r"),
        Press::Tab if shift => "\x1b[Z".into(),
        Press::Tab if alt => return None,
        Press::Tab => "\t".into(),
        Press::Escape => after("\x1b"),
        Press::Backspace => after(if control { "\x08" } else { "\x7f" }),
        Press::ArrowUp => letter('A'),
        Press::ArrowDown => letter('B'),
        Press::ArrowRight => letter('C'),
        Press::ArrowLeft => letter('D'),
        Press::Home => letter('H'),
        Press::End => letter('F'),
        Press::Insert => number(2),
        Press::Delete => number(3),
        Press::PageUp => number(5),
        Press::PageDown => number(6),
        Press::F(4) if alt => return None,
        Press::F(n @ 1..=4) => {
            let letter = char::from(b'P' + n - 1);
            match with {
                1 => format!("\x1bO{letter}"),
                _ => format!("\x1b[1;{with}{letter}"),
            }
        }
        Press::F(n @ 5..=12) => number([15, 17, 18, 19, 20, 21, 23, 24][n as usize - 5]),
        Press::F(_) => return None,
    };
    Some(text.into_bytes())
}

// Its colors

/// The color of the 256 of a terminal.
fn ink_at(index: usize) -> u32 {
    match index {
        0..=15 => INKS[index],
        // A cube of 6 × 6 × 6.
        16..=231 => {
            let level = |n: usize| if n == 0 { 0 } else { 55 + 40 * n as u32 };
            let n = index - 16;
            level(n / 36) << 16 | level(n / 6 % 6) << 8 | level(n % 6)
        }
        232..=255 => (8 + 10 * (index as u32 - 232)) * 0x010101,
        _ if index == NamedColor::Background as usize => PAPER,
        _ => LETTERS,
    }
}

fn rgb(color: u32) -> Rgb {
    Rgb {
        r: (color >> 16) as u8,
        g: (color >> 8) as u8,
        b: color as u8,
    }
}

fn number(c: Rgb) -> u32 {
    u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b)
}

/// `own`: the colors that the program changed.
fn color_of(ink: Ink, own: &Colors, bold: bool) -> u32 {
    let at = |index: usize| own[index].map_or_else(|| ink_at(index), number);
    match ink {
        Ink::Spec(color) => number(color),
        Ink::Indexed(index) => at(index as usize),
        // Bold letters are in the brighter of the two.
        Ink::Named(name) if bold && (name as usize) < 8 => at(name as usize + 8),
        Ink::Named(name) => at(name as usize),
    }
}

// Its drawing

/// Letters side by side that look the same.
#[derive(Clone, Debug, PartialEq)]
struct Run {
    line: usize,
    column: usize,
    text: String,
    ink: u32,
    flags: Flags,
}

/// Cells side by side on the same color.
#[derive(Clone, Debug, PartialEq)]
struct Back {
    line: usize,
    column: usize,
    width: usize,
    color: u32,
}

#[derive(Default)]
struct Picture {
    backs: Vec<Back>,
    runs: Vec<Run>,
    /// Its line, its column and its shape, when it is on the screen.
    cursor: Option<(usize, usize, CursorShape)>,
    /// How far back it is, among how many lines.
    back: (usize, usize),
}

const LOOKS: Flags = Flags::BOLD
    .union(Flags::ITALIC)
    .union(Flags::ALL_UNDERLINES)
    .union(Flags::STRIKEOUT);

/// What to draw. `focused`: the cursor is full.
fn picture<T: EventListener>(term: &Term<T>, focused: bool) -> Picture {
    let content = term.renderable_content();
    let back = content.display_offset;
    let mut picture = Picture {
        back: (back, term.grid().history_size()),
        ..Picture::default()
    };
    let cursor = content.cursor;
    let line = cursor.point.line.0 + back as i32;
    if cursor.shape != CursorShape::Hidden && (0..term.screen_lines() as i32).contains(&line) {
        picture.cursor = Some((line as usize, cursor.point.column.0, cursor.shape));
    }
    for cell in content.display_iter {
        let (line, column) = ((cell.point.line.0 + back as i32) as usize, cell.point.column.0);
        let flags = cell.flags;
        if flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
            continue;
        }
        let width = if flags.contains(Flags::WIDE_CHAR) { 2 } else { 1 };
        let mut ink = color_of(cell.fg, content.colors, flags.contains(Flags::BOLD));
        let mut paper = color_of(cell.bg, content.colors, false);
        if flags.contains(Flags::INVERSE) {
            (ink, paper) = (paper, ink);
        }
        if flags.contains(Flags::DIM) {
            let mix = |a: u8, b: u8| ((u32::from(a) * 3 + u32::from(b) * 2) / 5) as u8;
            let (a, b) = (rgb(ink), rgb(paper));
            ink = number(Rgb {
                r: mix(a.r, b.r),
                g: mix(a.g, b.g),
                b: mix(a.b, b.b),
            });
        }
        if content.selection.is_some_and(|s| s.contains(cell.point)) {
            paper = SELECTED;
        }
        let under = focused && picture.cursor == Some((line, column, CursorShape::Block));
        if under {
            (ink, paper) = (PAPER, LETTERS);
        }
        if paper != PAPER {
            match picture.backs.last_mut() {
                Some(b) if b.line == line && b.column + b.width == column && b.color == paper => {
                    b.width += width
                }
                _ => picture.backs.push(Back {
                    line,
                    column,
                    width,
                    color: paper,
                }),
            }
        }
        let looks = flags & LOOKS;
        let empty = cell.c == ' ' || cell.c == '\t' || flags.contains(Flags::HIDDEN);
        let letter = if empty { ' ' } else { cell.c };
        // Others may come from a font with other widths: each of them goes to its own cell.
        let plain = letter.is_ascii();
        match picture.runs.last_mut() {
            Some(run)
                if plain
                    && run.text.is_ascii()
                    && run.line == line
                    && run.column + run.text.len() == column
                    && (run.ink, run.flags) == (ink, looks) =>
            {
                run.text.push(letter);
            }
            _ if empty && !looks.intersects(Flags::ALL_UNDERLINES | Flags::STRIKEOUT) => {}
            _ => {
                let mut text = String::from(letter);
                text.extend(cell.zerowidth().into_iter().flatten());
                picture.runs.push(Run {
                    line,
                    column,
                    text,
                    ink,
                    flags: looks,
                });
            }
        }
    }
    picture
}

/// The blocks that programs draw bars with: a font leaves gaps between them. In eighths of the cell: left, top, right
/// and bottom.
fn block(letter: &str) -> Option<[f32; 4]> {
    let mut letters = letter.chars();
    let (Some(c), None) = (letters.next(), letters.next()) else {
        return None;
    };
    let n = c as u32;
    Some(match n {
        0x2580 => [0.0, 0.0, 8.0, 4.0],
        0x2581..=0x2588 => [0.0, 8.0 - (n - 0x2580) as f32, 8.0, 8.0],
        0x2589..=0x258F => [0.0, 0.0, 8.0 - (n - 0x2588) as f32, 8.0],
        0x2590 => [4.0, 0.0, 8.0, 8.0],
        _ => return None,
    })
}

fn style(size: f32, run: &Run) -> TextStyle {
    let has = |flags| run.flags.intersects(flags);
    TextStyle {
        size,
        monospaced: true,
        color: Color::hex(run.ink),
        weight: if has(Flags::BOLD) {
            Weight::Bold
        } else {
            Weight::Regular
        },
        italic: has(Flags::ITALIC),
        underline: has(Flags::ALL_UNDERLINES).then(TextLine::default),
        strikethrough: has(Flags::STRIKEOUT).then(TextLine::default),
        ..TextStyle::default()
    }
}

fn screen(session: &Rc<Session>, size: f32) -> Element {
    let session = session.clone();
    component(move || {
        // A tab that comes takes the keys.
        let focused = State::new(true);
        let drawn = session.clone();
        let view = component(move || {
            let _ = drawn.changes.get();
            let (session, focused) = (drawn.clone(), focused.get());
            Canvas(move |canvas, room| {
                let plain = TextStyle {
                    size,
                    monospaced: true,
                    ..TextStyle::default()
                };
                // Of many letters, as one may be rounded.
                let hundred = canvas.measure_text_styled(&"0".repeat(100), &plain);
                let (width, height) = (hundred.width / 100.0, hundred.height.ceil());
                session.fit(room, (width, height));
                let picture = picture(&session.term.lock(), focused);
                let at =
                    |line: usize, column: f32| Point::new(EDGE + column * width, EDGE + line as f32 * height);
                let mut area = |line: usize, [left, top, right, bottom]: [f32; 4], color: u32| {
                    let from = at(line, left);
                    let (w, h) = ((right - left) * width, (bottom - top) * height);
                    let rect = Rect::new(from.x, from.y + top * height, w, h);
                    canvas.fill(Drawn::rect(rect), Color::hex(color));
                };
                for back in &picture.backs {
                    let from = back.column as f32;
                    area(back.line, [from, 0.0, from + back.width as f32, 1.0], back.color);
                }
                for run in &picture.runs {
                    if let Some([left, top, right, bottom]) = block(&run.text) {
                        let from = run.column as f32;
                        let part = [from + left / 8.0, top / 8.0, from + right / 8.0, bottom / 8.0];
                        area(run.line, part, run.ink);
                    }
                }
                if let Some((line, column, shape)) = picture.cursor {
                    let from = column as f32;
                    let thin = (1.5 / width, 1.5 / height);
                    let sides = match shape {
                        CursorShape::Block if focused => vec![],
                        CursorShape::Beam => vec![[from, 0.0, from + thin.0, 1.0]],
                        CursorShape::Underline => vec![[from, 1.0 - thin.1, from + 1.0, 1.0]],
                        _ => vec![
                            [from, 0.0, from + thin.0, 1.0],
                            [from + 1.0 - thin.0, 0.0, from + 1.0, 1.0],
                            [from, 0.0, from + 1.0, thin.1],
                            [from, 1.0 - thin.1, from + 1.0, 1.0],
                        ],
                    };
                    for side in sides {
                        area(line, side, LETTERS);
                    }
                }
                for run in picture.runs.iter().filter(|r| block(&r.text).is_none()) {
                    canvas.draw_text_styled(&run.text, at(run.line, run.column as f32), style(size, run));
                }
                let (back, all) = picture.back;
                if back > 0 {
                    let seen = session.grid.get().lines as f32;
                    let whole = all as f32 + seen;
                    let tall = (room.height * seen / whole).max(24.0);
                    let top = (room.height - tall) * (all - back) as f32 / all as f32;
                    let bar = Rect::new(room.width - 8.0, top, 5.0, tall);
                    canvas.fill(Drawn::rounded_rect(bar, 2.5), Color::hex(0x6B6E7A));
                }
            })
            .frame_flex(fill(), fill())
        });
        view.wrap(Keys(session.clone())).focused(focused)
    })
}

// Its keys and its pointer

/// Gives what the user does on the view to the command line.
struct Keys(Rc<Session>);

fn handled() -> EventResult {
    EventResult {
        handled: true,
        ..EventResult::default()
    }
}

impl Primitive for Keys {
    fn name(&self) -> &'static str {
        "terminal"
    }

    fn hit_shape(&self) -> Option<Shape> {
        Some(Shape::Rectangle)
    }

    fn focusable(&self) -> bool {
        true
    }

    fn accepts_text(&self) -> bool {
        true
    }

    fn cursor_at(&self, _: &dyn std::any::Any, _: Rect, _: Point) -> Option<Cursor> {
        Some(Cursor::Text)
    }

    fn takes_button(&self, button: PointerButton) -> bool {
        matches!(button, PointerButton::Primary | PointerButton::Secondary)
    }

    fn pointer(&self, cx: &mut EventCx<'_>, event: PointerEvent) -> EventResult {
        let from = cx.rect().origin;
        let inside = |at: Point| Point::new(at.x - from.x, at.y - from.y);
        match event {
            PointerEvent::Down { .. } if cx.button() == PointerButton::Secondary => {
                // As the terminal of Windows does.
                if !self.0.copy() {
                    self.0.paste();
                }
            }
            PointerEvent::Down { position } => {
                let (place, side) = self.0.place(inside(position));
                let (before, last, times) = self.0.pressed.get();
                let again = place == last && cx.now() - before < 0.5;
                let times = if again { times % 3 + 1 } else { 1 };
                self.0.pressed.set((cx.now(), place, times));
                self.0.held.set(true);
                let mut term = self.0.term.lock();
                match &mut term.selection {
                    Some(selection) if cx.modifiers().contains(Modifiers::SHIFT) => {
                        selection.update(place, side)
                    }
                    _ => {
                        let kind = [
                            SelectionType::Simple,
                            SelectionType::Semantic,
                            SelectionType::Lines,
                        ];
                        term.selection = Some(Selection::new(kind[times as usize - 1], place, side));
                    }
                }
                drop(term);
                self.0.changed();
            }
            PointerEvent::Move { position, .. } if self.0.held.get() => {
                let at = inside(position);
                if at.y < 0.0 {
                    self.0.scroll(Scroll::Delta(1));
                } else if at.y > cx.rect().height() {
                    self.0.scroll(Scroll::Delta(-1));
                }
                let (place, side) = self.0.place(at);
                if let Some(selection) = &mut self.0.term.lock().selection {
                    selection.update(place, side);
                }
                self.0.changed();
            }
            PointerEvent::Up { .. } => self.0.held.set(false),
            _ => return EventResult::default(),
        }
        handled()
    }

    fn scroll(&self, _: &mut EventCx<'_>, event: &ScrollEvent) -> ScrollResult {
        let height = self.0.cell.get().1;
        let all = self.0.rolled.get() + event.delta.y;
        let lines = (all / height).trunc();
        self.0.rolled.set(all - lines * height);
        if lines == 0.0 {
            return ScrollResult::Consumed;
        }
        let mode = *self.0.term.lock().mode();
        if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            // Nothing is behind the page of an editor: the wheel moves in it.
            let key = if lines < 0.0 {
                Press::ArrowUp
            } else {
                Press::ArrowDown
            };
            let one = sent(key, Modifiers::NONE, mode.contains(TermMode::APP_CURSOR)).unwrap_or_default();
            self.0.write(one.repeat(lines.abs() as usize));
        } else {
            self.0.scroll(Scroll::Delta(-lines as i32));
        }
        ScrollResult::Consumed
    }

    fn text_input(&self, _: &mut EventCx<'_>, input: &TextInput) -> EventResult {
        match input {
            TextInput::Char(c) => self.0.write(c.to_string().into_bytes()),
            TextInput::Commit(text) => self.0.write(text.clone().into_bytes()),
            TextInput::Compose { .. } => {}
        }
        handled()
    }

    fn key(&self, _: &mut EventCx<'_>, event: &KeyEvent) -> EventResult {
        let held = event.modifiers;
        if shortcut(event.key, held) {
            return handled();
        }
        let (shift, control) = (
            held.contains(Modifiers::SHIFT),
            held.contains(Modifiers::CONTROL) && !held.contains(Modifiers::ALT),
        );
        let (mode, selected) = {
            let term = self.0.term.lock();
            (
                *term.mode(),
                term.selection.as_ref().is_some_and(|s| !s.is_empty()),
            )
        };
        match event.key {
            // A first Ctrl+C copies, the next one stops the program.
            Press::Character('c') if control && (shift || selected) => {
                self.0.copy();
            }
            Press::Character('v') if control => self.0.paste(),
            Press::Insert if shift => self.0.paste(),
            Press::PageUp if shift && !control => self.0.scroll(Scroll::PageUp),
            Press::PageDown if shift && !control => self.0.scroll(Scroll::PageDown),
            key => match sent(key, held, mode.contains(TermMode::APP_CURSOR)) {
                Some(bytes) => self.0.write(bytes),
                None => return EventResult::default(),
            },
        }
        handled()
    }
}

// Its tabs

#[derive(Clone)]
struct Tab {
    id: u64,
    /// That of its shell.
    name: &'static str,
    /// What its program calls it, if it does.
    title: String,
    session: Rc<Session>,
}

impl Tab {
    fn changed(&self) {
        self.session.changed();
    }
}

struct Terminal {
    all: Vec<Tab>,
    now: u64,
    size: u32,
    refused: Option<String>,
}

thread_local! {
    static STATE: RefCell<Option<Shared<Terminal>>> = const { RefCell::new(None) };
    static LAST: Cell<u64> = const { Cell::new(0) };
}

fn state() -> Shared<Terminal> {
    STATE.with_borrow_mut(|s| {
        s.get_or_insert_with(|| {
            Shared::new(Terminal {
                all: Vec::new(),
                now: 0,
                size: SIZE,
                refused: None,
            })
        })
        .clone()
    })
}

fn tab(id: u64) -> Option<Tab> {
    state().with(|t| t.all.iter().find(|t| t.id == id).cloned())
}

fn rename(id: u64, title: String) {
    state().update(|t| {
        if let Some(tab) = t.all.iter_mut().find(|t| t.id == id) {
            tab.title = title;
        }
    });
}

fn add(shell: &system::Shell) {
    let id = LAST.get() + 1;
    LAST.set(id);
    let session = Session::new(id, shell);
    state().update(|t| match session {
        Ok(session) => {
            t.refused = None;
            t.now = id;
            t.all.push(Tab {
                id,
                name: shell.name,
                title: String::new(),
                session: Rc::new(session),
            });
        }
        Err(why) => t.refused = Some(format!("{} did not start. {}", shell.name, system::why(&why))),
    });
}

fn add_first() {
    if let Some(shell) = system::shells().first() {
        add(shell);
    }
}

/// The last one closes the window.
fn close(id: u64) {
    let (closed, none) = state().update(|t| {
        let Some(at) = t.all.iter().position(|t| t.id == id) else {
            return (None, false);
        };
        let closed = t.all.remove(at);
        if t.now == id {
            t.now = t
                .all
                .get(at.min(t.all.len().saturating_sub(1)))
                .map_or(0, |t| t.id);
        }
        (Some(closed), t.all.is_empty())
    });
    drop(closed);
    if none {
        dismiss_window_id(WINDOW);
    }
}

fn beside(step: isize) {
    state().update(|t| {
        if let Some(at) = t.all.iter().position(|tab| tab.id == t.now) {
            let at = (at as isize + step).rem_euclid(t.all.len() as isize) as usize;
            t.now = t.all[at].id;
        }
    });
}

fn resize(size: impl Fn(u32) -> u32) {
    state().update(|t| t.size = size(t.size).clamp(*SIZES.start(), *SIZES.end()));
}

// The window

/// Declares its window, which opens when it is asked for.
pub fn declare(app: App) -> App {
    let window = Window::new("Terminal")
        .size(Size::new(860.0, 560.0))
        .min_size(Size::new(420.0, 260.0));
    app.window_group(WINDOW, window, || {
        window_view(state()).on_close_request(|| {
            // What runs in them ends with them.
            let closed = state().update(|t| std::mem::take(&mut t.all));
            drop(closed);
            dismiss_window();
        })
    })
}

/// Its icon in the Dock.
pub fn start(desktop: &Shared<Desktop>) {
    let drawn = ImageRenderer::new(symbol("terminal", 0x3B3F4A, 64.0))
        .is_opaque(false)
        .scale(2.0)
        .rgba();
    match drawn {
        Ok((width, height, rgba)) => desktop.update(|d| {
            d.add_icon(TERMINAL.into(), Icon { width, height, rgba });
        }),
        Err(e) => eprintln!("AzOS: no icon for the terminal: {e}"),
    }
}

pub fn open() {
    // Once; Veka has done it already, except when a test drives it.
    veka::app::install_monospace_font();
    if state().with(|t| t.all.is_empty()) {
        add_first();
    }
    open_window(WINDOW);
}

fn window_view(terminal: Shared<Terminal>) -> Element {
    component(move || {
        let (refused, now, size) = terminal.with(|t| {
            let now = t.all.iter().find(|tab| tab.id == t.now).cloned();
            (t.refused.clone(), now, t.size)
        });
        let mut parts = vec![tabs(&terminal)];
        parts.extend(refused.map(|why| note("exclamationmark.triangle", &why).padding(Spacing::Small)));
        if let Some(tab) = now {
            parts.push(
                screen(&tab.session, size as f32)
                    .id(tab.id as i64)
                    .background(Color::hex(PAPER))
                    .clipped(),
            );
        }
        stack(Axis::Vertical, 0, parts)
            .background(Token::WindowBackground)
            .theme(theme::theme())
    })
}

/// The keys of the window, before those of the program.
fn shortcut(key: Press, held: Modifiers) -> bool {
    let shift = held.contains(Modifiers::SHIFT);
    if !held.contains(Modifiers::CONTROL) || held.contains(Modifiers::ALT) {
        return false;
    }
    match key {
        Press::Tab => beside(if shift { -1 } else { 1 }),
        Press::Character('t') if shift => add_first(),
        Press::Character('w') if shift => close(state().with(|t| t.now)),
        Press::Character('+' | '=') => resize(|s| s + 1),
        Press::Character('-') => resize(|s| s - 1),
        Press::Character('0') => resize(|_| SIZE),
        _ => return false,
    }
    true
}

fn tabs(terminal: &Shared<Terminal>) -> Element {
    let terminal = terminal.clone();
    component(move || {
        let (all, now) = terminal.with(|t| {
            let name = |t: &Tab| match t.title.trim() {
                "" => t.name.to_owned(),
                title => title.to_owned(),
            };
            (t.all.iter().map(|t| (t.id, name(t))).collect::<Vec<_>>(), t.now)
        });
        let tabs = all.into_iter().map(|(id, name)| {
            let title = ButtonWith(
                Text(name.clone())
                    .line_limit(1)
                    .foreground(Token::Foreground)
                    .font_weight(if id == now {
                        Weight::SemiBold
                    } else {
                        Weight::Regular
                    })
                    .frame_flex(Flex::new().max(240.0), Flex::new()),
                move || state().update(|t| t.now = id),
            )
            .button_style(ButtonStyle::Plain)
            .help(name.clone());
            let close = ButtonWith(
                SystemImage("xmark")
                    .font(Font::Caption2)
                    .foreground(Token::Foreground.secondary())
                    .frame(20.0, 20.0),
                move || close(id),
            )
            .button_style(ButtonStyle::Plain)
            .accessibility_label(format!("Close {name}"))
            .help("Close");
            HStack![spacing: Spacing::Small; title, close]
                .padding_hv(Spacing::Medium, Spacing::Small)
                .background_shape(
                    Token::Foreground.opacity(if id == now { 0.09 } else { 0.0 }),
                    Shape::RoundedRectangle(CornerRadii::all(10.0)),
                )
                .id(id as i64)
        });
        let tabs = stack(Axis::Horizontal, Spacing::Small, tabs.collect());
        let kinds = system::shells().into_iter().map(|shell| {
            let name = shell.name;
            Button(name, move || add(&shell))
        });
        HStack![spacing: Spacing::Small;
            ScrollView![ScrollAxes::HORIZONTAL; tabs.padding_hv(Spacing::Medium, Spacing::Small)]
                .frame_flex(fill(), Flex::new().min(48.0).max(48.0)),
            MenuWithIcon("New tab", "plus", kinds.collect()).label_style(LabelStyle::IconOnly).help("New tab"),
        ]
        .padding_hv(Spacing::Medium, 0.0)
    })
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::{event::VoidListener, vte::ansi::Processor};

    use super::*;

    fn written(text: &str) -> Term<VoidListener> {
        let mut term = Term::new(
            Config::default(),
            &Grid {
                columns: 20,
                lines: 3,
            },
            VoidListener,
        );
        Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new().advance(&mut term, text.as_bytes());
        term
    }

    fn texts(picture: &Picture) -> Vec<(usize, usize, &str, u32)> {
        picture
            .runs
            .iter()
            .map(|r| (r.line, r.column, r.text.trim_end(), r.ink))
            .collect()
    }

    #[test]
    fn letters_that_look_the_same_are_drawn_together() {
        let term = written("ab \x1b[31mcd\x1b[0m\r\n\x1b[1;32mok\x1b[0m é!");
        let picture = picture(&term, false);
        assert_eq!(
            texts(&picture),
            [
                (0, 0, "ab", LETTERS),
                (0, 3, "cd", INKS[1]),
                (1, 0, "ok", INKS[10]),
                (1, 3, "é", LETTERS),
                (1, 4, "!", LETTERS),
            ]
        );
        assert_eq!(picture.cursor, Some((1, 5, CursorShape::Block)));
        assert!(picture.backs.is_empty());
    }

    #[test]
    fn colors_change_places_in_reverse_and_wide_letters_take_two_cells() {
        let term = written("\x1b[7mx\x1b[0m\x1b[44m日\x1b[0m");
        let picture = picture(&term, true);
        assert_eq!(texts(&picture), [(0, 0, "x", PAPER), (0, 1, "日", LETTERS)]);
        let back = |column, width, color| Back {
            line: 0,
            column,
            width,
            color,
        };
        assert_eq!(
            picture.backs,
            [back(0, 1, LETTERS), back(1, 2, INKS[4]), back(3, 1, LETTERS)]
        );
    }

    #[test]
    fn the_256_colors() {
        assert_eq!(ink_at(16), 0x000000);
        assert_eq!(ink_at(196), 0xFF0000);
        assert_eq!(ink_at(231), 0xFFFFFF);
        assert_eq!(ink_at(232), 0x080808);
        assert_eq!(ink_at(255), 0xEEEEEE);
    }

    #[test]
    fn keys_as_programs_read_them() {
        let key = |key, held: Modifiers| sent(key, held, false).map(|b| String::from_utf8(b).unwrap());
        let (none, shift, alt, control) = (
            Modifiers::NONE,
            Modifiers::SHIFT,
            Modifiers::ALT,
            Modifiers::CONTROL,
        );
        assert_eq!(key(Press::Character('a'), none), None);
        assert_eq!(key(Press::Character('c'), control).unwrap(), "\x03");
        assert_eq!(key(Press::Character('b'), alt).unwrap(), "\x1bb");
        // AltGr writes a letter: « @ » on a French keyboard.
        assert_eq!(key(Press::Character('à'), alt | control), None);
        assert_eq!(key(Press::F(4), alt), None);
        assert_eq!(key(Press::Backspace, none).unwrap(), "\x7f");
        assert_eq!(key(Press::ArrowUp, none).unwrap(), "\x1b[A");
        assert_eq!(key(Press::ArrowLeft, control).unwrap(), "\x1b[1;5D");
        assert_eq!(key(Press::Delete, none).unwrap(), "\x1b[3~");
        assert_eq!(key(Press::F(5), shift).unwrap(), "\x1b[15;2~");
        assert_eq!(key(Press::Tab, shift).unwrap(), "\x1b[Z");
        assert_eq!(sent(Press::ArrowUp, none, true).unwrap(), b"\x1bOA");
    }

    #[test]
    fn a_paste_has_the_line_ends_of_the_keys() {
        assert_eq!(pasted("a\r\nb\nc", false), b"a\rb\rc");
        assert_eq!(pasted("a\x1b[201~b", true), b"\x1b[200~a[201~b\x1b[201~");
    }

    #[test]
    fn the_title_of_a_shell_is_its_name() {
        assert_eq!(short(r"C:\Program Files\PowerShell\7\pwsh.exe"), "PowerShell");
        assert_eq!(short(r"C:\WINDOWS\system32\cmd.exe"), "Command Prompt");
        assert_eq!(short("vim notes.txt"), "vim notes.txt");
    }
}
