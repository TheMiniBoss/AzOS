//! The Clock app: alarms, a timer and a stopwatch. They ring as long as AzOS is there, with its window closed too.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU8, Ordering};
use std::thread;
use std::time::{Duration, SystemTime};

use azos_core::alarms::{Alarm, Stopwatch, Timer, countdown, counted};
use azos_core::apps::{CLOCK, Icon};
use azos_core::clock::Clock;
use veka::prelude::*;
use veka::ui::views::stack;
use veka::ui::{Time, run_on_main_thread};

use crate::desktop::Desktop;
use crate::settings::{quiet, symbol};
use crate::views::fill;
use crate::{place, system, theme};

/// The names of its windows: the app, and what rings.
pub const WINDOW: &str = "clock";
const RINGS: &str = "ringing";

const CARD: Size = Size::new(320.0, 150.0);
const AWAY: f32 = 16.0;

const MINUTE: u64 = 60_000;
const SNOOZE: u64 = 10 * MINUTE;
/// After this, it only stays on screen.
const LOUD: u64 = 5 * MINUTE;
const TIMERS: [u64; 6] = [1, 5, 10, 15, 30, 60];

// What is kept.
const ALARMS: &str = "alarms";
const TIMER: &str = "timer";
const WATCH: &str = "stopwatch";

/// How often the time is read: for the alarms, for a timer, or for the tenths of the stopwatch.
static PACE: AtomicU8 = AtomicU8::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Alarms,
    Timer,
    Stopwatch,
}

struct Clocks {
    page: Page,
    alarms: Vec<Alarm>,
    /// The alarm that the user changes.
    open: Option<usize>,
    timer: Timer,
    watch: Stopwatch,
    /// Alarms that ring again at a moment.
    later: Vec<(u64, String)>,
    ringing: Option<Ringing>,
    /// Its window is open.
    seen: bool,
    now: u64,
    clock: Clock,
}

#[derive(Clone)]
struct Ringing {
    name: String,
    /// The time of an alarm, which can ring again later. None for the timer.
    alarm: bool,
    since: u64,
}

thread_local! {
    static STATE: RefCell<Option<Shared<Clocks>>> = const { RefCell::new(None) };
    static KEPT: RefCell<Option<UserDefaults>> = const { RefCell::new(None) };
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn state() -> Shared<Clocks> {
    STATE.with_borrow_mut(|s| s.get_or_insert_with(|| Shared::new(Clocks::kept())).clone())
}

fn kept() -> UserDefaults {
    KEPT.with_borrow_mut(|k| {
        k.get_or_insert_with(|| match veka::ui::app_data_dir() {
            Some(folder) => UserDefaults::file(folder.join("clock.json")),
            None => UserDefaults::in_memory(),
        })
        .clone()
    })
}

impl Clocks {
    fn kept() -> Clocks {
        let store = kept();
        let numbers = |name| -> Vec<u64> {
            let kept = store.get::<Vec<String>>(name).unwrap_or_default();
            kept.iter().filter_map(|n| n.parse().ok()).collect()
        };
        let alarms = store.get::<Vec<Vec<String>>>(ALARMS).unwrap_or_default();
        let timer = match numbers(TIMER)[..] {
            // 0: it waits.
            [whole, ends, left] if whole > 0 => Timer {
                whole,
                ends: (ends > 0).then_some(ends),
                left,
            },
            _ => Timer::new(5 * MINUTE),
        };
        let watch = match &numbers(WATCH)[..] {
            [since, before, laps @ ..] => Stopwatch {
                since: (*since > 0).then_some(*since),
                before: *before,
                laps: laps.to_vec(),
            },
            _ => Stopwatch::default(),
        };
        Clocks {
            page: Page::Alarms,
            alarms: alarms.iter().filter_map(|a| Alarm::read(a)).collect(),
            open: None,
            timer,
            watch,
            later: Vec::new(),
            ringing: None,
            seen: false,
            now: now(),
            clock: system::clock(),
        }
    }

    fn keep(&self) {
        let store = kept();
        let alarms: Vec<Vec<String>> = self.alarms.iter().map(|a| a.write().into()).collect();
        store.set(ALARMS, &alarms);
        let text = |numbers: &[u64]| -> Vec<String> { numbers.iter().map(u64::to_string).collect() };
        let timer = [self.timer.whole, self.timer.ends.unwrap_or(0), self.timer.left];
        store.set(TIMER, &text(&timer));
        let mut watch = vec![self.watch.since.unwrap_or(0), self.watch.before];
        watch.extend(&self.watch.laps);
        store.set(WATCH, &text(&watch));
    }

    fn pace(&self) -> u8 {
        if self.seen && self.page == Page::Stopwatch && self.watch.since.is_some() {
            2
        } else if self.timer.ends.is_some() || !self.later.is_empty() || self.ringing.is_some() {
            1
        } else {
            0
        }
    }
}

/// A change by the user, which stays.
fn change(change: impl FnOnce(&mut Clocks)) {
    state().update(|c| {
        c.now = now();
        change(c);
        c.keep();
        PACE.store(c.pace(), Ordering::Relaxed);
    });
}

/// Declares its windows; `shell` makes the one of what rings.
pub fn declare(app: App, shell: fn(&str, &str, Size) -> Window) -> App {
    let window = Window::new("Clock")
        .size(Size::new(460.0, 600.0))
        .min_size(Size::new(400.0, 420.0));
    app.window_group(WINDOW, window, || {
        window_view(state())
            .on_appear(|| seen(true))
            .on_close_request(|| {
                seen(false);
                dismiss_window();
            })
    })
    .window_with(
        shell(RINGS, "AzOS alarm", CARD).activates(false).visible(false),
        || ringing_view(state()),
    )
}

fn seen(seen: bool) {
    change(|c| {
        c.seen = seen;
        c.clock = system::clock();
    });
}

/// Its icon in the Dock, and the alarms from now on.
pub fn start(desktop: &Shared<Desktop>) {
    let drawn = ImageRenderer::new(symbol("alarm", 0xE0484D, 64.0))
        .is_opaque(false)
        .scale(2.0)
        .rgba();
    match drawn {
        Ok((width, height, rgba)) => desktop.update(|d| {
            d.add_icon(CLOCK.into(), Icon { width, height, rgba });
        }),
        Err(e) => eprintln!("AzOS: no icon for the clock: {e}"),
    }
    // Once, with the timer that may have gone on.
    PACE.store(state().with(Clocks::pace), Ordering::Relaxed);
    thread::spawn(|| {
        let mut before = system::clock();
        loop {
            let pace = PACE.load(Ordering::Relaxed);
            thread::sleep(Duration::from_millis([1000, 250, 100][usize::from(pace.min(2))]));
            let clock = system::clock();
            if pace > 0 || clock != before {
                let passed = std::mem::replace(&mut before, clock);
                run_on_main_thread(move || tick(&passed, clock));
            }
        }
    });
}

pub fn open() {
    open_window(WINDOW);
}

fn tick(before: &Clock, clock: Clock) {
    let (clocks, now) = (state(), now());
    let (mut rings, mut once, mut timed) = (None, Vec::new(), false);
    clocks.with(|c| {
        for (i, alarm) in c
            .alarms
            .iter()
            .enumerate()
            .filter(|(_, a)| a.rings(before, &clock))
        {
            rings = Some(named(alarm));
            if !alarm.repeats() {
                once.push(i);
            }
        }
        if let Some((_, name)) = c.later.iter().find(|(at, _)| *at <= now) {
            rings = Some(name.clone());
        }
        timed = c.timer.ends.is_some_and(|ends| ends <= now);
    });
    let quiet_now = clocks.with(|c| {
        let loud = |r: &Ringing| now.saturating_sub(r.since);
        // Within this turn only, whatever its length.
        c.ringing
            .as_ref()
            .is_some_and(|r| (LOUD..LOUD + 2000).contains(&loud(r)))
    });
    if quiet_now {
        system::ring(false);
    }
    if rings.is_some() || timed {
        let ringing = Ringing {
            alarm: rings.is_some(),
            name: rings.unwrap_or_else(|| "The timer has ended".into()),
            since: now,
        };
        change(|c| {
            once.iter().for_each(|i| c.alarms[*i].on = false);
            c.later.retain(|(at, _)| *at > now);
            c.timer.ended(now);
            c.ringing = Some(ringing);
        });
        show_ringing();
    }
    // Only what is on screen is worth drawing again.
    let seen = clocks.with(|c| c.seen && (c.pace() > 0 || c.clock != clock));
    if seen {
        clocks.update(|c| (c.now, c.clock) = (now, clock));
    }
}

fn named(alarm: &Alarm) -> String {
    match alarm.name.trim() {
        "" => format!("Alarm of {}", alarm.time()),
        name => format!("{name}, {}", alarm.time()),
    }
}

fn show_ringing() {
    if let Some(place) = place::of(0) {
        let (x, y) = (place.free.max_x() - CARD.width - AWAY, place.free.y() + AWAY);
        set_window_frame_on(RINGS, &place.screen, Rect::new(x, y, CARD.width, CARD.height));
    }
    show_window(RINGS);
    system::ring(true);
}

fn quiet_down(snooze: bool) {
    system::ring(false);
    hide_window(RINGS);
    change(|c| {
        if let Some(was) = c.ringing.take().filter(|_| snooze) {
            c.later.push((c.now + SNOOZE, was.name));
        }
    });
}

// The windows

fn ringing_view(clocks: Shared<Clocks>) -> Element {
    component(move || {
        let Some(ringing) = clocks.with(|c| c.ringing.clone()) else {
            return Rectangle().fill(Color::Clear);
        };
        let snooze = ringing
            .alarm
            .then(|| Button("In 10 minutes", || quiet_down(true)));
        let mut buttons = vec![Spacer()];
        buttons.extend(snooze);
        buttons.push(Button("Stop", || quiet_down(false)).button_style(ButtonStyle::Prominent));
        VStack![spacing: Spacing::Medium;
            HStack![spacing: Spacing::Medium;
                symbol(if ringing.alarm { "alarm" } else { "timer" }, 0xE0484D, 40.0),
                Text(ringing.name).font(Font::Headline).line_limit(2),
                Spacer(),
            ],
            stack(Axis::Horizontal, Spacing::Small, buttons),
        ]
        .padding(Spacing::Large)
        .frame_flex(fill(), fill())
        .background_shape(
            Token::WindowBackground,
            Shape::RoundedRectangle(CornerRadii::all(16.0)),
        )
        .theme(theme::theme())
    })
}

fn window_view(clocks: Shared<Clocks>) -> Element {
    component(move || {
        let page = clocks.with(|c| c.page);
        let pages = [
            (Page::Alarms, "Alarms"),
            (Page::Timer, "Timer"),
            (Page::Stopwatch, "Stopwatch"),
        ];
        let choice = Bind::new(move || page, |page| change(|c| c.page = page));
        let shown = match page {
            Page::Alarms => alarms(&clocks),
            Page::Timer => timer(&clocks),
            Page::Stopwatch => stopwatch(&clocks),
        };
        VStack![spacing: Spacing::Large; Picker("", choice, pages), shown.frame_flex(fill(), fill())]
            .padding(Spacing::Large)
            .background(Token::WindowBackground)
            .theme(theme::theme())
    })
}

fn alarms(clocks: &Shared<Clocks>) -> Element {
    let (all, open, clock) = clocks.with(|c| (c.alarms.clone(), c.open, c.clock));
    let add = Button("New alarm", || {
        change(|c| {
            c.alarms.push(Alarm {
                hour: 7,
                minute: 0,
                days: [false; 7],
                on: true,
                name: String::new(),
            });
            c.open = Some(c.alarms.len() - 1);
        });
    });
    if all.is_empty() {
        return VStack![spacing: Spacing::Medium;
            SystemImage("alarm").font(Font::LargeTitle).foreground(Token::Foreground.secondary()),
            quiet("An alarm rings while the computer is on and AzOS is there."),
            add,
        ];
    }
    let cards = all.into_iter().enumerate();
    let mut rows: Vec<Element> = cards
        .map(|(i, alarm)| card(i, alarm, open == Some(i), &clock))
        .collect();
    rows.push(add);
    ScrollView![stack(Axis::Vertical, Spacing::Medium, rows).frame_flex(fill(), Flex::new())]
}

/// An alarm, with what changes it when it is open.
fn card(i: usize, alarm: Alarm, open: bool, clock: &Clock) -> Element {
    let under = match alarm.name.trim() {
        "" => alarm.when(),
        name => format!("{name}, {}", alarm.when()),
    };
    let says = alarm.says(clock);
    let on = alarm.on;
    let words = VStack![alignment: Alignment::Leading, spacing: 0.0;
        Text(alarm.time())
            .font(Font::LargeTitle)
            .foreground(Token::Foreground.opacity(if on { 1.0 } else { 0.45 })),
        quiet(under).line_limit(1),
        quiet(says),
    ]
    .frame_flex(fill(), Flex::new())
    .frame_alignment(Alignment2D::LEADING)
    .content_shape(Shape::Rectangle);
    let turn = Bind::new(move || on, move |on| change(|c| c.alarms[i].on = on));
    let head = HStack![
        ButtonWith(words, move || change(|c| c.open = (!open).then_some(i)))
            .button_style(ButtonStyle::Plain)
            .accessibility_label(format!("Change the alarm of {}", alarm.time())),
        Toggle("", turn).accessibility_label("On"),
    ];
    let mut parts = vec![head];
    if open {
        parts.extend(editor(i, &alarm));
    }
    stack(Axis::Vertical, Spacing::Medium, parts)
        .padding(Spacing::Large)
        .background_shape(
            Token::Foreground.opacity(0.05),
            Shape::RoundedRectangle(CornerRadii::all(16.0)),
        )
}

fn editor(i: usize, alarm: &Alarm) -> Vec<Element> {
    let time = Time {
        hour: alarm.hour,
        minute: alarm.minute,
        second: 0,
    };
    let time = Bind::new(
        move || time,
        move |to: Time| {
            change(|c| {
                let alarm = &mut c.alarms[i];
                (alarm.hour, alarm.minute, alarm.on) = (to.hour, to.minute, true);
            });
        },
    );
    let name = Bind::new(
        move || state().with(|c| c.alarms.get(i).map(|a| a.name.clone()).unwrap_or_default()),
        move |name| change(|c| c.alarms[i].name = name),
    );
    // From Monday.
    let days = [1, 2, 3, 4, 5, 6, 0].map(|day| {
        let (letter, whole) = [
            ("S", "Sunday"),
            ("M", "Monday"),
            ("T", "Tuesday"),
            ("W", "Wednesday"),
            ("T", "Thursday"),
            ("F", "Friday"),
            ("S", "Saturday"),
        ][day];
        let style = if alarm.days[day] {
            ButtonStyle::Prominent
        } else {
            ButtonStyle::Automatic
        };
        let turn = move || change(|c| c.alarms[i].days[day] ^= true);
        ButtonWith(
            Text(letter).frame_flex(fill().min(0.0).ideal(0.0), Flex::new()),
            turn,
        )
        .button_style(style)
        .accessibility_label(whole)
        .help(whole)
    });
    let delete = move || {
        change(|c| {
            c.alarms.remove(i);
            c.open = None;
        });
    };
    vec![
        DatePicker("Time", time).into_element(),
        TextField("Name", name).accessibility_label("Name"),
        stack(Axis::Horizontal, Spacing::Xs, days.into()),
        HStack![
            Button("Delete", delete),
            Spacer(),
            Button("Done", || change(|c| c.open = None)),
        ],
    ]
}

fn big(words: String) -> Element {
    Text(words).font(Font::System {
        size: 72.0,
        weight: Weight::Light,
    })
}

fn timer(clocks: &Shared<Clocks>) -> Element {
    let (timer, now) = clocks.with(|c| (c.timer.clone(), c.now));
    let (runs, left) = (timer.ends.is_some(), timer.left(now));
    let begun = runs || left < timer.whole;
    let minutes = (timer.whole / MINUTE) as i64;
    let choice = Bind::new(
        move || minutes,
        |minutes: i64| change(|c| c.timer = Timer::new(minutes as u64 * MINUTE)),
    );
    let quick = TIMERS.map(|m| {
        Button(format!("{m} min"), move || {
            change(|c| c.timer = Timer::new(m * MINUTE))
        })
    });
    let (first, second) = quick.split_at(3);
    let row = |parts: &[Element]| stack(Axis::Horizontal, Spacing::Small, parts.to_vec());
    let set = VStack![spacing: Spacing::Small;
        Stepper(format!("{minutes} minutes"), choice, 1..=24 * 60),
        row(first),
        row(second),
    ];
    VStack![spacing: Spacing::Large;
        Spacer(),
        big(countdown(left)),
        ProgressViewWith(quiet(""), Some((timer.whole - left.min(timer.whole)) as f64), timer.whole as f64).opacity(if begun { 1.0 } else { 0.0 }),
        HStack![spacing: Spacing::Medium;
            Button("Reset", || change(|c| c.timer = Timer::new(c.timer.whole))).disabled(!begun),
            Button(if runs { "Pause" } else { "Start" }, || change(|c| c.timer.toggle(c.now)))
                .button_style(ButtonStyle::Prominent),
        ],
        Spacer(),
        set.disabled(begun),
    ]
}

fn stopwatch(clocks: &Shared<Clocks>) -> Element {
    let (watch, now) = clocks.with(|c| (c.watch.clone(), c.now));
    let (runs, time) = (watch.since.is_some(), watch.counted(now));
    let laps = watch.laps.iter().enumerate().rev();
    let laps: Vec<Element> = laps
        .map(|(i, at)| {
            let before = i.checked_sub(1).map_or(0, |i| watch.laps[i]);
            HStack![
                Text(format!("Lap {}", i + 1)),
                Spacer(),
                Text(counted(at - before)),
                quiet(counted(*at)).frame_flex(Flex::new().min(90.0), Flex::new()),
            ]
            .id(i as i64)
        })
        .collect();
    let other = if runs {
        Button("Lap", || change(|c| c.watch.lap(c.now)))
    } else {
        Button("Reset", || change(|c| c.watch = Stopwatch::default())).disabled(time == 0)
    };
    VStack![spacing: Spacing::Large;
        big(counted(time)).padding(Spacing::Large),
        HStack![spacing: Spacing::Medium;
            other,
            Button(if runs { "Stop" } else { "Start" }, || change(|c| c.watch.toggle(c.now)))
                .button_style(ButtonStyle::Prominent),
        ],
        ScrollView![stack(Axis::Vertical, Spacing::Small, laps)].frame_flex(fill(), fill()),
    ]
}
