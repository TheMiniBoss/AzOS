//! The Settings app: what AzOS shows, and what Windows lets a user change without an administrator. The rest opens
//! in the Settings of Windows.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use azos_core::apps::{Icon, SETTINGS};
use azos_core::settings::{
    Change, Devices, Display, Drive, From, Idle, Mode, Pointer, Program, Settings, Startup, bytes, durations,
    minutes,
};
use azos_core::status::Status;
use veka::graphics::CornerRadii;
use veka::prelude::*;
use veka::ui::ContentType;
use veka::ui::views::stack;

use crate::desktop::{Desktop, on_main, show_taskbar, use_win_key};
use crate::views::{fill, network, speaker, version};
use crate::{buttons, hiding, place, system, theme};

/// The name of its window.
pub const WINDOW: &str = "settings";

#[derive(Default)]
pub struct Kept {
    /// `None` until they are read.
    pub windows: Option<Settings>,
    /// Why Windows did not make the last change.
    refused: Option<String>,
    trial: Option<Trial>,
    page: Page,
}

/// A mode that a display tries: without an answer, the last one comes back.
#[derive(Clone)]
struct Trial {
    number: u32,
    display: String,
    before: Mode,
    wanted: Mode,
    /// In seconds.
    left: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Desktop,
    Appearance,
    Sound,
    Display,
    Input,
    Power,
    Network,
    Apps,
    Startup,
    Storage,
    About,
    More,
}

const PAGES: [Page; 12] = [
    Page::Desktop,
    Page::Appearance,
    Page::Sound,
    Page::Display,
    Page::Input,
    Page::Power,
    Page::Network,
    Page::Apps,
    Page::Startup,
    Page::Storage,
    Page::About,
    Page::More,
];

impl Page {
    /// Its name, its symbol with its color, and what else finds it.
    fn about(self) -> (&'static str, &'static str, u32, &'static str) {
        match self {
            Page::Desktop => (
                "Desktop",
                "dock.rectangle",
                0x2F7BFF,
                "style waves glass strip windows key taskbar buttons hide dock",
            ),
            Page::Appearance => (
                "Appearance",
                "paintbrush",
                0x8A4DFF,
                "dark light theme transparency wallpaper background picture",
            ),
            Page::Sound => (
                "Sound",
                "speaker.wave.2",
                0xF0427A,
                "volume mute output input speaker headphones microphone",
            ),
            Page::Display => (
                "Display",
                "display",
                0x1F9BE8,
                "screen resolution refresh rate hertz scale",
            ),
            Page::Input => (
                "Mouse & keyboard",
                "computermouse",
                0x6B7686,
                "pointer speed acceleration wheel scroll left repeat",
            ),
            Page::Power => ("Power", "bolt", 0xF08A1D, "battery sleep screen off"),
            Page::Network => (
                "Network",
                "wifi",
                0x12A5B8,
                "internet wi-fi bluetooth vpn ethernet",
            ),
            Page::Apps => ("Apps", "square.grid.2x2", 0x3D6BF0, "programs uninstall remove"),
            Page::Startup => ("Startup", "power", 0x1FA862, "open sign in session launch"),
            Page::Storage => ("Storage", "internaldrive", 0x7A6BE8, "disk drive space free"),
            Page::About => (
                "About",
                "info.circle",
                0x5B6B82,
                "version update processor memory name computer",
            ),
            Page::More => (
                "Windows settings",
                "ellipsis.circle",
                0x8B93A1,
                "update accounts notifications time language privacy accessibility printer default",
            ),
        }
    }

    fn found(self, typed: &str) -> bool {
        let (name, _, _, words) = self.about();
        let typed = typed.trim().to_lowercase();
        name.to_lowercase().contains(&typed) || words.contains(&typed)
    }
}

/// Declares its window, which opens when it is asked for.
pub fn declare(app: App, desktop: &Shared<Desktop>) -> App {
    let desktop = desktop.clone();
    let window = Window::new("Settings")
        .size(Size::new(920.0, 660.0))
        .min_size(Size::new(700.0, 460.0));
    app.window_group(WINDOW, window, move || {
        window_view(desktop.clone()).on_appear(system::read_settings)
    })
}

/// Its icon in the Dock.
pub fn start(desktop: &Shared<Desktop>) {
    let drawn = ImageRenderer::new(symbol("gearshape", 0x5B6B82, 64.0))
        .is_opaque(false)
        .scale(2.0)
        .rgba();
    match drawn {
        Ok((width, height, rgba)) => desktop.update(|d| {
            d.add_icon(SETTINGS.into(), Icon { width, height, rgba });
        }),
        Err(e) => eprintln!("AzOS: no icon for the settings: {e}"),
    }
}

pub fn open(desktop: &Shared<Desktop>) {
    desktop.update(|d| d.settings.refused = None);
    open_window(WINDOW);
    system::read_settings();
}

/// What Windows has now.
pub fn show(desktop: &Shared<Desktop>, now: Settings) {
    if desktop.with(|d| d.settings.windows.as_ref() != Some(&now)) {
        desktop.update(|d| d.settings.windows = Some(now));
    }
}

/// Windows did not make this change.
#[cfg_attr(not(windows), expect(dead_code, reason = "the sample data takes them all"))]
pub fn refuse(desktop: &Shared<Desktop>, change: &Change, why: String) {
    eprintln!("AzOS: {change:?} was refused: {why}");
    let why = if why.is_empty() {
        "No reason given.".into()
    } else {
        why
    };
    desktop.update(|d| {
        d.settings.refused = Some(why);
        if matches!(change, Change::Display(..)) {
            d.settings.trial = None;
        }
    });
}

/// On screen at once; Windows confirms after.
fn ask(desktop: &Shared<Desktop>, change: Change) {
    desktop.update(|d| {
        d.settings.refused = None;
        if let Some(settings) = &mut d.settings.windows {
            settings.expect(&change);
        }
    });
    system::change(change);
}

/// A value of Windows, and the change that sets it.
fn bind<T: Clone + PartialEq + 'static>(
    desktop: &Shared<Desktop>,
    now: T,
    change: impl Fn(T) -> Change + 'static,
) -> Bind<T> {
    let desktop = desktop.clone();
    let shown = now.clone();
    Bind::new(
        move || shown.clone(),
        move |wanted| {
            if wanted != now {
                ask(&desktop, change(wanted));
            }
        },
    )
}

// A display that tries a mode

const SECONDS: u32 = 15;

fn try_mode(desktop: &Shared<Desktop>, display: &Display, wanted: Mode) {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let trial = Trial {
        number,
        display: display.id.clone(),
        before: display.mode,
        wanted,
        left: SECONDS,
    };
    desktop.update(|d| d.settings.trial = Some(trial));
    ask(desktop, Change::Display(display.id.clone(), wanted));
    std::thread::spawn(move || {
        for _ in 0..SECONDS {
            std::thread::sleep(Duration::from_secs(1));
            on_main(move |desktop| count_down(desktop, number));
        }
    });
}

fn count_down(desktop: &Shared<Desktop>, number: u32) {
    let left = desktop.with(|d| {
        let trial = d.settings.trial.as_ref().filter(|t| t.number == number)?;
        Some(trial.left - 1)
    });
    match left {
        Some(0) => end_trial(desktop, false),
        Some(left) => desktop.update(|d| {
            if let Some(trial) = &mut d.settings.trial {
                trial.left = left;
            }
        }),
        // It has its answer.
        None => {}
    }
}

fn end_trial(desktop: &Shared<Desktop>, keep: bool) {
    let Some(trial) = desktop.with(|d| d.settings.trial.clone()) else {
        return;
    };
    desktop.update(|d| d.settings.trial = None);
    ask(
        desktop,
        if keep {
            Change::KeepDisplay(trial.display, trial.wanted)
        } else {
            Change::Display(trial.display, trial.before)
        },
    );
}

// The window

fn window_view(desktop: Shared<Desktop>) -> Element {
    component(move || {
        let typed = State::new(String::new());
        let (page, trial) = desktop.with(|d| (d.settings.page, d.settings.trial.clone()));
        let (keeper, back) = (desktop.clone(), desktop.clone());
        let message = trial.as_ref().map(|t| {
            let Mode { width, height, rate } = t.wanted;
            format!(
                "{width} × {height} at {rate} Hz. The last one comes back in {} s.",
                t.left
            )
        });
        NavigationSplitView(
            sidebar(&desktop, page, typed).navigation_split_view_column_width(220.0, 244.0, 280.0),
            page_view(&desktop, page).id(page.about().0),
        )
        .sidebar_toggle(false)
        .into_element()
        .alert(
            "Keep this display mode?",
            Bind::new(
                move || trial.is_some(),
                |on: bool| {
                    // Escape only dismisses the alert. So does a button, just before it ends the trial itself.
                    if !on {
                        on_main(|desktop| end_trial(desktop, false));
                    }
                },
            ),
            vec![
                AlertAction::primary("Keep", move || end_trial(&keeper, true)),
                AlertAction::with_role(
                    "Go back",
                    ButtonRole::Cancel,
                    Some(std::rc::Rc::new(move || end_trial(&back, false))),
                ),
            ],
            message.as_deref(),
        )
        .background(Token::WindowBackground)
        .theme(theme::theme())
    })
}

fn sidebar(desktop: &Shared<Desktop>, page: Page, typed: State<String>) -> Element {
    let rows: Vec<_> = PAGES.into_iter().filter(|p| p.found(&typed.get())).collect();
    let desktop = desktop.clone();
    let selection = ListSelection::Single {
        get: std::rc::Rc::new(move || Some(page.about().0.into())),
        set: std::rc::Rc::new(move |key| {
            let chosen = PAGES.into_iter().find(|p| Some(p.about().0.into()) == key);
            if let Some(chosen) = chosen {
                desktop.update(|d| {
                    d.settings.page = chosen;
                    d.settings.refused = None;
                });
            }
        }),
    };
    List![selection: selection; ForEach(rows, |page| {
        let (name, icon, color, _) = page.about();
        HStack![spacing: Spacing::Small; symbol(icon, color, 24.0), Text(name).line_limit(1), Spacer()]
            .id(name)
    })]
    .searchable(typed, SearchFieldPlacement::Sidebar, "Search")
}

/// A white symbol on its color.
pub fn symbol(name: &str, color: u32, side: f32) -> Element {
    // Veka draws nothing for a name that it does not know.
    debug_assert!(veka::symbols::exists(name), "no symbol {name}");
    let color = Color::hex(color);
    SystemImage(name)
        .font(Font::System {
            size: side * 0.58,
            weight: Weight::Medium,
        })
        .foreground(Color::White)
        .frame(side, side)
        .background_shape(
            LinearGradient::new([color.opacity(0.78), color])
                .from(UnitPoint::TOP)
                .to(UnitPoint::BOTTOM),
            Shape::RoundedRectangle(CornerRadii::all(side * 0.28)),
        )
}

fn page_view(desktop: &Shared<Desktop>, page: Page) -> Element {
    let desktop = desktop.clone();
    component(move || {
        let (windows, refused, status) =
            desktop.with(|d| (d.settings.windows.clone(), d.settings.refused.clone(), d.status));
        let mut parts = vec![
            Text(page.about().0)
                .font(Font::LargeTitle)
                .font_weight(Weight::SemiBold),
        ];
        parts.extend(refused.map(|why| {
            note(
                "exclamationmark.triangle",
                &format!("Windows did not make this change. {why}"),
            )
        }));
        match &windows {
            Some(settings) => parts.extend(content(&desktop, page, settings, status)),
            // A moment, the first time.
            None => parts.push(ProgressView()),
        }
        let column = stack_leading(parts)
            .padding(Spacing::Xl)
            .frame_flex(Flex::new().max(720.0), Flex::new());
        ScrollView![column.frame_flex(fill(), Flex::new())].frame_flex(fill(), fill())
    })
}

fn stack_leading(views: Vec<Element>) -> Element {
    veka::ui::views::stack_aligned(Axis::Vertical, Alignment::Leading, Spacing::Large, views)
}

fn form(sections: Vec<Element>) -> Element {
    Form(sections).form_style(FormStyle::Grouped)
}

pub fn quiet(words: impl Into<String>) -> Element {
    Text(words.into())
        .font(Font::Footnote)
        .foreground(Token::Foreground.secondary())
}

pub fn note(icon: &str, words: &str) -> Element {
    HStack![spacing: Spacing::Small; SystemImage(icon), Text(words)]
        .padding(Spacing::Medium)
        .frame_flex(fill(), Flex::new())
        .frame_alignment(Alignment2D::LEADING)
        .background_shape(
            Token::Foreground.opacity(0.07),
            Shape::RoundedRectangle(CornerRadii::all(12.0)),
        )
}

fn elsewhere(links: Vec<Element>) -> Element {
    FormSection("In the Settings of Windows", links)
}

/// A line that opens a page of the Settings of Windows.
fn link(name: &str, page: &'static str) -> Element {
    LabeledContent(
        name,
        Button("Open", move || system::open_page(page)).accessibility_label(format!("Open {name}")),
    )
}

fn menu<T: Clone + PartialEq + 'static>(name: &str, value: Bind<T>, choices: Vec<(T, String)>) -> Element {
    Picker(name, value, choices).picker_style(PickerStyle::Menu)
}

/// A slider with what its ends mean.
fn scale(name: &str, value: Bind<f64>, last: f64, ends: [&str; 2]) -> Element {
    let slider = HStack![spacing: Spacing::Small;
        quiet(ends[0]),
        Slider(value, 0.0..=last).accessibility_label(name).frame_width(180),
        quiet(ends[1]),
    ];
    LabeledContent(name, slider.into_element())
}

/// Whole numbers, from `first`, for a slider that starts at 0.
fn steps(value: Bind<u32>, first: u32) -> Bind<f64> {
    let Bind { get, set } = value;
    Bind::new(
        move || f64::from(get().saturating_sub(first)),
        move |v: f64| set(v.round().max(0.0) as u32 + first),
    )
}

fn content(
    desktop: &Shared<Desktop>,
    page: Page,
    settings: &Settings,
    status: Option<Status>,
) -> Vec<Element> {
    match page {
        Page::Desktop => vec![on_desktop(desktop)],
        Page::Appearance => appearance(desktop, settings),
        Page::Sound => vec![sound(desktop, settings, status)],
        Page::Display => vec![displays(desktop, settings)],
        Page::Input => vec![input(desktop, settings)],
        Page::Power => vec![power(desktop, settings, status)],
        Page::Network => vec![network_page(status)],
        Page::Apps => vec![apps(desktop, settings)],
        Page::Startup => vec![startup(desktop, settings)],
        Page::Storage => vec![storage(settings)],
        Page::About => vec![about(desktop, settings)],
        Page::More => vec![more()],
    }
}

fn on_desktop(desktop: &Shared<Desktop>) -> Element {
    let (taskbar, win_key, covers, hides) = desktop.with(|d| (d.taskbar, d.win_key, d.covers, d.hiding.on));
    let style = Bind::new(theme::style, place::use_style);
    let (keys, apps, dock) = (desktop.clone(), desktop.clone(), desktop.clone());
    let mut rows = vec![
        Toggle(
            "Hide the Dock",
            Bind::new(move || hides, move |on| hiding::ask(&dock, on)),
        ),
        Toggle(
            "Windows key opens AzOS",
            Bind::new(move || win_key, move |on| use_win_key(&keys, on)),
        ),
        Toggle(
            "AzOS buttons on windows (beta)",
            Bind::new(move || covers, move |on| buttons::ask(&apps, on)),
        ),
    ];
    if let Some(shown) = taskbar {
        let desktop = desktop.clone();
        rows.push(Toggle(
            "Show Windows taskbar",
            Bind::new(move || shown, move |on| show_taskbar(&desktop, on)),
        ));
    }
    form(vec![
        FormSection(
            "",
            vec![Picker("Style", style, theme::STYLES.map(|s| (s, s.look().name)))],
        ),
        FormSection("", rows),
    ])
}

fn appearance(desktop: &Shared<Desktop>, settings: &Settings) -> Vec<Element> {
    let (dark, clear) = (settings.dark, settings.transparency);
    let path = settings.wallpaper.clone();
    let desktop = desktop.clone();
    // The first screen shows it as it is there.
    let first = place::of(0).map(|place| place.screen.id);
    let picture = desktop.with(|d| Some(d.wallpapers.get(&first?)?.0.clone()));
    let looks = form(vec![FormSection(
        "",
        vec![
            Picker(
                "Theme",
                bind(&desktop, dark, Change::Dark),
                [(false, "Light"), (true, "Dark")],
            ),
            Toggle(
                "Transparency in Windows",
                bind(&desktop, clear, Change::Transparency),
            ),
        ],
    )]);
    let wallpaper = component(move || {
        let choosing = State::new(false);
        let desktop = desktop.clone();
        let name = path.as_deref().and_then(|p| p.rsplit(['\\', '/']).next());
        let shown = picture.clone().map(|image| {
            Image(image)
                .resizable()
                .scaled_to_fill()
                .frame(192, 108)
                .clipped()
                .corner_radius(12.0)
                .accessibility_hidden(true)
        });
        let words = VStack![alignment: Alignment::Leading, spacing: Spacing::Small;
            Text("Wallpaper").font_weight(Weight::Medium),
            quiet(name.unwrap_or("None")).line_limit(1),
            Button("Choose picture…", move || choosing.set(true)),
        ];
        let pictures = ContentType::new("Pictures", &["jpg", "jpeg", "png", "bmp", "webp", "tif", "tiff"]);
        let mut parts: Vec<Element> = shown.into_iter().collect();
        parts.push(words.into_element());
        stack(Axis::Horizontal, Spacing::Large, parts).file_importer(
            choosing,
            vec![pictures],
            false,
            move |chosen| {
                if let Some(path) = chosen.ok().and_then(|paths| paths.into_iter().next()) {
                    ask(&desktop, Change::Wallpaper(path.display().to_string()));
                }
            },
        )
    });
    vec![looks, wallpaper]
}

fn sound(desktop: &Shared<Desktop>, settings: &Settings, status: Option<Status>) -> Element {
    let device = |name: &str, devices: &Devices, change: fn(String) -> Change| {
        if devices.all.is_empty() {
            return LabeledContent(name, quiet("None"));
        }
        let used = devices.used.clone().unwrap_or_default();
        menu(name, bind(desktop, used, change), devices.all.clone())
    };
    let mut output = vec![device("Play on", &settings.speakers, Change::Speaker)];
    if let Some(sound) = status.and_then(|s| s.sound) {
        let moved = desktop.clone();
        let volume = Bind::new(
            move || f64::from(sound.volume),
            move |v: f64| {
                let volume = v.round().clamp(0.0, 100.0) as u8;
                moved.update(|d| {
                    if let Some(sound) = d.status.as_mut().and_then(|s| s.sound.as_mut()) {
                        sound.volume = volume;
                    }
                });
                system::set_volume(volume);
            },
        );
        let slider = HStack![spacing: Spacing::Small;
            SystemImage(speaker(sound)),
            Slider(volume, 0.0..=100.0).accessibility_label("Volume").frame_width(220),
            Text(format!("{}%", sound.volume)).frame_width(44),
        ];
        output.push(LabeledContent("Volume", slider.into_element()));
        let muted = sound.muted;
        output.push(Toggle("Mute", Bind::new(move || muted, system::set_muted)));
    }
    form(vec![
        FormSection("Output", output),
        FormSection(
            "Input",
            vec![device("Listen with", &settings.microphones, Change::Microphone)],
        ),
        elsewhere(vec![link("Volume of each app", "ms-settings:apps-volume")]),
    ])
}

fn displays(desktop: &Shared<Desktop>, settings: &Settings) -> Element {
    let one = |display: &Display| {
        let sizes = display.sizes().into_iter();
        let sizes = sizes.map(|size| (size, format!("{} × {}", size.0, size.1)));
        let rates = display.rates().into_iter().map(|r| (r, format!("{r} Hz")));
        let mode = display.mode;
        let (on, of) = (desktop.clone(), display.clone());
        let size = Bind::new(
            move || mode.size(),
            move |size| {
                if let Some(wanted) = of.at(size).filter(|wanted| *wanted != mode) {
                    try_mode(&on, &of, wanted);
                }
            },
        );
        let (on, of) = (desktop.clone(), display.clone());
        let rate = Bind::new(
            move || mode.rate,
            move |rate| {
                if rate != mode.rate {
                    try_mode(&on, &of, Mode { rate, ..mode });
                }
            },
        );
        FormSection(
            display.name.clone(),
            vec![
                menu("Resolution", size, sizes.collect()),
                menu("Refresh rate", rate, rates.collect()),
            ],
        )
    };
    let mut sections: Vec<_> = settings.displays.iter().map(one).collect();
    sections.push(elsewhere(vec![
        link("Scale and position of the displays", "ms-settings:display"),
        link("Night light", "ms-settings:nightlight"),
    ]));
    form(sections)
}

fn input(desktop: &Shared<Desktop>, settings: &Settings) -> Element {
    let pointer = settings.pointer;
    let keys = settings.keys;
    let speed = bind(desktop, pointer.speed, move |speed| {
        Change::Pointer(Pointer { speed, ..pointer })
    });
    let lines = bind(desktop, pointer.lines, move |lines| {
        Change::Pointer(Pointer { lines, ..pointer })
    });
    // A page at a time, for Windows, is the greatest number.
    let mut choices: Vec<_> = (1..=10).chain([15, 20]).collect();
    if !choices.contains(&pointer.lines) && pointer.lines != u32::MAX {
        choices.push(pointer.lines);
    }
    let name = |n: u32| format!("{n} line{}", if n == 1 { "" } else { "s" });
    let mut choices: Vec<_> = choices.into_iter().map(|n| (n, name(n))).collect();
    choices.push((u32::MAX, "One page".into()));
    let delay = bind(desktop, 3 - keys.delay.min(3), move |quick| {
        let delay = 3 - quick.min(3);
        Change::Keys(azos_core::settings::Keys { delay, ..keys })
    });
    let repeat = bind(desktop, keys.speed, move |speed| {
        Change::Keys(azos_core::settings::Keys { speed, ..keys })
    });
    form(vec![
        FormSection(
            "Mouse",
            vec![
                scale("Pointer speed", steps(speed, 1), 19.0, ["Slow", "Fast"]),
                Toggle(
                    "Go further when the mouse moves fast",
                    bind(desktop, pointer.precise, move |precise| {
                        Change::Pointer(Pointer { precise, ..pointer })
                    }),
                ),
                Picker(
                    "Main button",
                    bind(desktop, pointer.left_handed, move |left_handed| {
                        Change::Pointer(Pointer {
                            left_handed,
                            ..pointer
                        })
                    }),
                    [(false, "Left"), (true, "Right")],
                ),
                menu("A notch of the wheel scrolls", lines, choices),
            ],
        ),
        FormSection(
            "Keyboard",
            vec![
                scale(
                    "Delay before a key repeats",
                    steps(delay, 0),
                    3.0,
                    ["Long", "Short"],
                ),
                scale("Repeat speed", steps(repeat, 0), 31.0, ["Slow", "Fast"]),
            ],
        ),
        elsewhere(vec![
            link("Touchpad", "ms-settings:devices-touchpad"),
            link("Keyboard layouts", "ms-settings:regionlanguage"),
        ]),
    ])
}

fn power(desktop: &Shared<Desktop>, settings: &Settings, status: Option<Status>) -> Element {
    let battery = status.and_then(|s| s.battery);
    let mut sections = Vec::new();
    if let Some(battery) = battery {
        let state = match (battery.charging, battery.plugged, battery.left) {
            (true, ..) => "Charging".into(),
            (_, true, _) => "Plugged in".into(),
            (.., Some(left)) => format!("{} h {:02} left", left.as_secs() / 3600, left.as_secs() / 60 % 60),
            _ => "On battery".into(),
        };
        sections.push(FormSection(
            "Battery",
            vec![LabeledContent(
                format!("{}%", battery.level),
                Text(state).foreground(Token::Foreground.secondary()),
            )],
        ));
    }
    if let Some(power) = settings.power {
        let idle = |title: &str, idle: Idle, with: fn(azos_core::settings::Power, Idle) -> Change| {
            let choices = |used| durations(used).into_iter().map(|m| (m, minutes(m))).collect();
            let screen = bind(desktop, idle.screen, move |screen| {
                with(power, Idle { screen, ..idle })
            });
            let sleep = bind(desktop, idle.sleep, move |sleep| {
                with(power, Idle { sleep, ..idle })
            });
            FormSection(
                title,
                vec![
                    menu("Turn the screen off after", screen, choices(idle.screen)),
                    menu("Sleep after", sleep, choices(idle.sleep)),
                ],
            )
        };
        // A computer without a battery is always plugged in.
        let title = if battery.is_some() {
            "Plugged in"
        } else {
            "Without activity"
        };
        sections.push(idle(title, power.plugged, |power, plugged| {
            Change::Power(azos_core::settings::Power { plugged, ..power })
        }));
        if battery.is_some() {
            sections.push(idle("On battery", power.battery, |power, battery| {
                Change::Power(azos_core::settings::Power { battery, ..power })
            }));
        }
    }
    sections.push(elsewhere(vec![link(
        "Power mode and energy saver",
        "ms-settings:powersleep",
    )]));
    form(sections)
}

fn network_page(status: Option<Status>) -> Element {
    let mut sections = Vec::new();
    if let Some(status) = status {
        let (icon, state) = network(status.network);
        let state = HStack![spacing: Spacing::Small; icon, Text(state)];
        sections.push(FormSection(
            "",
            vec![LabeledContent("Internet", state.into_element())],
        ));
    }
    sections.push(elsewhere(vec![
        link("Wi-Fi", "ms-settings:network-wifi"),
        link("Ethernet", "ms-settings:network-ethernet"),
        link("Bluetooth", "ms-settings:bluetooth"),
        link("VPN", "ms-settings:network-vpn"),
        link("Proxy", "ms-settings:network-proxy"),
    ]));
    form(sections)
}

fn apps(desktop: &Shared<Desktop>, settings: &Settings) -> Element {
    let programs = settings.programs.clone();
    let desktop = desktop.clone();
    component(move || {
        let typed = State::new(String::new());
        let leaving = State::new(None::<Program>);
        let wanted = typed.get().trim().to_lowercase();
        let found = |p: &&Program| {
            p.name.to_lowercase().contains(&wanted) || p.publisher.to_lowercase().contains(&wanted)
        };
        let rows: Vec<Program> = programs.iter().filter(found).cloned().collect();
        let count = rows.len();
        let list = LazyVStack![spacing: Spacing::Xs; ForEach(rows, move |program: &Program| {
            let of = program.clone();
            let mut facts = vec![program.publisher.clone(), program.version.clone()];
            facts.extend(program.size.map(bytes));
            facts.retain(|fact| !fact.is_empty());
            HStack![spacing: Spacing::Medium;
                VStack![alignment: Alignment::Leading, spacing: 0;
                    Text(program.name.clone()).font_weight(Weight::Medium).line_limit(1),
                    quiet(facts.join(" · ")).line_limit(1),
                ],
                Spacer(),
                Button("Uninstall…", move || leaving.set(Some(of.clone())))
                    .button_style(ButtonStyle::Borderless),
            ]
            .padding_hv(Spacing::Medium, Spacing::Small)
            .id(format!("{} {}", program.name, program.version))
        })];
        let going = leaving.get();
        let asker = desktop.clone();
        let title = going
            .as_ref()
            .map_or(String::new(), |p| format!("Uninstall {}?", p.name));
        stack_leading(vec![
            TextField("Search the apps", typed).accessibility_label("Search the apps"),
            if count == 0 { quiet("No app found") } else { list },
            form(vec![elsewhere(vec![
                link("Apps from the Microsoft Store", "ms-settings:appsfeatures"),
                link("Default apps", "ms-settings:defaultapps"),
            ])]),
        ])
        .alert(
            title,
            Bind::new(
                move || leaving.with(Option::is_some),
                move |on: bool| {
                    if !on {
                        leaving.set(None);
                    }
                },
            ),
            vec![
                AlertAction::cancel("Cancel"),
                AlertAction::destructive("Uninstall", move || {
                    if let Some(program) = going.clone() {
                        ask(&asker, Change::Uninstall(program));
                    }
                }),
            ],
            Some("This starts the uninstaller of the app. Some remove the app without asking again."),
        )
    })
}

fn startup(desktop: &Shared<Desktop>, settings: &Settings) -> Element {
    let row = |app: &Startup| {
        let of = app.clone();
        // A file of the Startup folder, most often a shortcut.
        let name = match app.from {
            From::Folder => Path::new(&app.name)
                .file_stem()
                .map_or_else(|| app.name.clone(), |stem| stem.to_string_lossy().into_owned()),
            _ => app.name.clone(),
        };
        Toggle(
            name,
            bind(desktop, app.on, move |on| {
                Change::Startup(Startup { on, ..of.clone() })
            }),
        )
        .disabled(app.from == From::Everyone)
        .id(format!("{:?} {}", app.from, app.name))
    };
    let (everyone, mine): (Vec<_>, Vec<_>) = settings
        .startup
        .iter()
        .partition(|app| app.from == From::Everyone);
    let mut sections = vec![FormSection(
        "Open at sign-in",
        if mine.is_empty() {
            vec![quiet("No app")]
        } else {
            mine.into_iter().map(row).collect()
        },
    )];
    if !everyone.is_empty() {
        sections.push(FormSection(
            "For everyone on this computer",
            everyone.into_iter().map(row).collect(),
        ));
    }
    sections.push(elsewhere(vec![link(
        "Apps from the Microsoft Store",
        "ms-settings:startupapps",
    )]));
    form(sections)
}

fn storage(settings: &Settings) -> Element {
    let row = |drive: &Drive| {
        let name = match drive.name.as_str() {
            "" => format!("Disk ({})", drive.letter),
            name => format!("{name} ({})", drive.letter),
        };
        let used = drive.size.saturating_sub(drive.free);
        let words = HStack![
            Text(name).font_weight(Weight::Medium),
            Spacer(),
            quiet(format!("{} free of {}", bytes(drive.free), bytes(drive.size))),
        ];
        VStack![spacing: Spacing::Small;
            words,
            ProgressViewValue(used as f64, drive.size.max(1) as f64),
        ]
        .id(drive.letter.clone())
    };
    form(vec![
        FormSection("Drives", settings.drives.iter().map(row).collect()),
        elsewhere(vec![link("Free up space", "ms-settings:storagesense")]),
    ])
}

fn about(desktop: &Shared<Desktop>, settings: &Settings) -> Element {
    let computer = &settings.computer;
    let fact = |name: &str, value: String| {
        LabeledContent(name, Text(value).foreground(Token::Foreground.secondary()))
    };
    let update = if desktop.with(|d| d.update) {
        LabeledContent(
            "Update ready",
            Button("Restart AzOS", system::update).button_style(ButtonStyle::Prominent),
        )
    } else if azos_core::update::build().is_some() {
        fact("Updates", "Installed by themselves".into())
    } else {
        fact("Updates", "None for this build".into())
    };
    form(vec![
        FormSection("AzOS", vec![fact("Version", version()), update]),
        FormSection(
            "Computer",
            vec![
                fact("Name", computer.name.clone()),
                fact("Processor", computer.processor.clone()),
                fact("Memory", bytes(computer.memory)),
                fact("Windows", computer.windows.clone()),
            ],
        ),
        elsewhere(vec![link("Windows Update", "ms-settings:windowsupdate")]),
    ])
}

/// What AzOS does not change yet.
fn more() -> Element {
    form(vec![elsewhere(vec![
        link("Windows Update", "ms-settings:windowsupdate"),
        link("Accounts", "ms-settings:yourinfo"),
        link("Sign-in options", "ms-settings:signinoptions"),
        link("Notifications", "ms-settings:notifications"),
        link("Date and time", "ms-settings:dateandtime"),
        link("Language and region", "ms-settings:regionlanguage"),
        link("Privacy", "ms-settings:privacy"),
        link("Accessibility", "ms-settings:easeofaccess"),
        link("Printers", "ms-settings:printers"),
        link("All of them", "ms-settings:"),
    ])])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_finds_a_page_by_its_words() {
        let found = |typed: &str| {
            let pages = PAGES.into_iter().filter(|p| p.found(typed));
            pages.collect::<Vec<_>>()
        };
        assert_eq!(found(" Wallpaper "), [Page::Appearance]);
        assert_eq!(found("mouse"), [Page::Input]);
        assert_eq!(found("").len(), PAGES.len());
    }
}
