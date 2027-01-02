//! The Calculator app: a calculation as it is written, its result as it goes, and those before.

use std::cell::RefCell;
use std::ops::Range;

use azos_core::apps::{CALCULATOR, Icon};
use azos_core::calculator::result;
use veka::foundation::Key as Press;
use veka::prelude::*;
use veka::ui::views::{KeyPressResult, stack};

use crate::desktop::Desktop;
use crate::settings::{quiet, symbol};
use crate::theme;
use crate::views::fill;

/// The name of its window.
pub const WINDOW: &str = "calculator";

/// How many calculations stay.
const MOST: usize = 50;

const KEYS: [[&str; 4]; 6] = [
    ["x²", "√", "^", "%"],
    ["C", "(", ")", "÷"],
    ["7", "8", "9", "×"],
    ["4", "5", "6", "-"],
    ["1", "2", "3", "+"],
    ["0", ".", "⌫", "="],
];

#[derive(Default)]
struct Calculator {
    text: String,
    selected: Option<Range<usize>>,
    /// The text is a result: a digit begins another calculation, and a sign goes on with it.
    done: bool,
    /// What is wrong, once the user asked for the result.
    wrong: Option<&'static str>,
    /// Goes up when the keyboard must go back to the field.
    asked: u32,
    /// The calculations and their results, the last one at the end.
    before: Vec<(String, String)>,
}

impl Calculator {
    fn put(&mut self, text: String) {
        self.selected = Some(text.len()..text.len());
        self.text = text;
        self.wrong = None;
        self.done = false;
    }

    /// What the user wrote in the field.
    fn write(&mut self, text: String) {
        let added = text.strip_prefix(&self.text).unwrap_or_default();
        if self.done && added.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
            let added = added.to_owned();
            return self.put(added);
        }
        // The field moves its cursor itself.
        if text != self.text {
            (self.text, self.wrong, self.done) = (text, None, false);
        }
    }

    /// At the cursor, as a key of the keyboard.
    fn insert(&mut self, sign: &str) {
        if self.done && sign.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | '√' | '(')) {
            self.text.clear();
        }
        let at = self.place();
        self.text.replace_range(at.clone(), sign);
        let after = at.start + sign.len();
        self.selected = Some(after..after);
        (self.wrong, self.done) = (None, false);
    }

    /// The selection, within the text.
    fn place(&self) -> Range<usize> {
        let end = self.text.len();
        match &self.selected {
            Some(s) if self.text.get(s.clone()).is_some() => s.clone(),
            _ => end..end,
        }
    }

    fn delete(&mut self) {
        let mut at = self.place();
        if at.is_empty() {
            at.start -= self.text[..at.start]
                .chars()
                .next_back()
                .map_or(0, char::len_utf8);
        }
        self.text.replace_range(at.clone(), "");
        self.selected = Some(at.start..at.start);
        (self.wrong, self.done) = (None, false);
    }

    fn finish(&mut self) {
        if self.text.is_empty() {
            return;
        }
        match result(&self.text) {
            Ok(made) => {
                if made != self.text {
                    self.before.push((self.text.clone(), made.clone()));
                    let extra = self.before.len().saturating_sub(MOST);
                    self.before.drain(..extra);
                }
                self.put(made);
                self.done = true;
            }
            Err(wrong) => self.wrong = Some(wrong.words()),
        }
    }

    fn press(&mut self, key: &str) {
        self.asked += 1;
        match key {
            "C" => self.put(String::new()),
            "⌫" => self.delete(),
            "=" => self.finish(),
            "x²" => self.insert("²"),
            sign => self.insert(sign),
        }
    }
}

thread_local! {
    static STATE: RefCell<Option<Shared<Calculator>>> = const { RefCell::new(None) };
}

fn state() -> Shared<Calculator> {
    STATE.with_borrow_mut(|s| {
        s.get_or_insert_with(|| Shared::new(Calculator::default()))
            .clone()
    })
}

/// Declares its window, which opens when it is asked for.
pub fn declare(app: App) -> App {
    let window = Window::new("Calculator")
        .size(Size::new(340.0, 580.0))
        .min_size(Size::new(300.0, 480.0));
    app.window_group(WINDOW, window, || window_view(state()))
}

/// Its icon in the Dock.
pub fn start(desktop: &Shared<Desktop>) {
    let drawn = ImageRenderer::new(symbol("plus.forwardslash.minus", 0x5B6270, 64.0))
        .is_opaque(false)
        .scale(2.0)
        .rgba();
    match drawn {
        Ok((width, height, rgba)) => desktop.update(|d| {
            d.add_icon(CALCULATOR.into(), Icon { width, height, rgba });
        }),
        Err(e) => eprintln!("AzOS: no icon for the calculator: {e}"),
    }
}

pub fn open() {
    open_window(WINDOW);
}

fn window_view(calculator: Shared<Calculator>) -> Element {
    component(move || {
        let keys = calculator.clone();
        stack(
            Axis::Vertical,
            Spacing::Small,
            vec![before(&calculator), field(&calculator), keypad(&calculator)],
        )
        .padding(Spacing::Medium)
        .on_any_key_press(move |press| {
            if press.key == Press::Escape {
                keys.update(|c| c.press("C"));
                return KeyPressResult::Handled;
            }
            KeyPressResult::Ignored
        })
        .background(Token::WindowBackground)
        .theme(theme::theme())
    })
}

/// The calculations before. A click takes the result of one.
fn before(calculator: &Shared<Calculator>) -> Element {
    let calculator = calculator.clone();
    component(move || {
        let lines = calculator.with(|c| c.before.clone());
        let mut parts = vec![Spacer()];
        for (i, (text, made)) in lines.into_iter().enumerate() {
            let (takes, taken) = (calculator.clone(), made.clone());
            let line = VStack![alignment: Alignment::Trailing, spacing: 0.0;
                quiet(text).line_limit(1),
                Text(made).line_limit(1).foreground(Token::Foreground),
            ]
            .frame_flex(fill(), Flex::new())
            .frame_alignment(Alignment2D::TRAILING);
            parts.push(
                ButtonWith(line, move || takes.update(|c| c.press(&taken)))
                    .button_style(ButtonStyle::Plain)
                    .help("Use this result")
                    .id(i as i64),
            );
        }
        ScrollView![stack(Axis::Vertical, Spacing::Small, parts)]
            .default_scroll_anchor(UnitPoint::BOTTOM)
            .frame_flex(fill(), fill())
    })
}

fn field(calculator: &Shared<Calculator>) -> Element {
    let calculator = calculator.clone();
    component(move || {
        let focused = State::new(true);
        let (text, wrong, done, asked) = calculator.with(|c| (c.text.clone(), c.wrong, c.done, c.asked));
        // While the user writes, only a result is worth saying.
        let under = match wrong {
            Some(wrong) => wrong.into(),
            None if done => String::new(),
            None => match result(&text) {
                Ok(made) if made != text => format!("= {made}"),
                _ => String::new(),
            },
        };
        let (reads, writes) = (calculator.clone(), calculator.clone());
        let (looks, selects, ends) = (calculator.clone(), calculator.clone(), calculator.clone());
        let text = Bind::new(
            move || reads.with(|c| c.text.clone()),
            move |text: String| writes.update(|c| c.write(text)),
        );
        let selected = Bind::new(
            move || looks.with(|c| c.selected.clone()),
            move |at| selects.update(|c| c.selected = at),
        );
        VStack![alignment: Alignment::Trailing, spacing: Spacing::Small;
            TextField("0", text)
                .text_selection(selected)
                .focused(focused)
                .on_change(asked, move || focused.set(true))
                .on_submit(move || ends.update(|c| c.press("=")))
                .font(Font::Title)
                .accessibility_label("Calculation"),
            quiet(if under.is_empty() { " ".into() } else { under }).line_limit(1),
        ]
        .frame_flex(fill(), Flex::new())
    })
}

fn keypad(calculator: &Shared<Calculator>) -> Element {
    let rows = KEYS.map(|row| {
        let keys = row.map(|key| {
            let calculator = calculator.clone();
            let name = match key {
                "C" => "Clear",
                "⌫" => "Delete",
                "x²" => "Square",
                "√" => "Square root",
                "^" => "Power",
                "=" => "Result",
                key => key,
            };
            let face = match key {
                "⌫" => SystemImage("delete.left"),
                key => Text(key),
            };
            let style = match key {
                "=" => ButtonStyle::Prominent,
                _ => ButtonStyle::Automatic,
            };
            let face = face
                .font(Font::Title3)
                .frame_flex(fill().min(0.0).ideal(0.0), Flex::new().min(36.0).max(36.0));
            ButtonWith(face, move || calculator.update(|c| c.press(key)))
                .button_style(style)
                .accessibility_label(name)
                .help(name)
        });
        stack(Axis::Horizontal, Spacing::Small, keys.into())
    });
    stack(Axis::Vertical, Spacing::Small, rows.into())
}
