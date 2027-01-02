//! The bar, the Dock and their panels: start and quick settings.

use azos_core::apps::{App, SETTINGS, search};
use azos_core::dock::{Click, Item};
use azos_core::media::{Media, Order};
use azos_core::status::{Battery, Network, Sound, Status};
use azos_core::windows::WindowId;
use veka::graphics::CornerRadii;
use veka::prelude::*;
use veka::ui::views::{KeyPressResult, stack};

use crate::desktop::{self, Desktop, Panel, Under, pin, show, show_taskbar, toggle, use_win_key};
use crate::system::{self, Power};
use crate::theme::Style;
use crate::{buttons, place, preview, theme};

fn row(views: Vec<Element>, spacing: Spacing) -> Element {
    stack(Axis::Horizontal, spacing, views)
}

pub fn fill() -> Flex {
    Flex::new().max(f32::INFINITY)
}

/// The root of a window: its theme, and what its matter bends.
pub fn root(content: Element, under: Under) -> Element {
    let Under::Picture(behind) = under else {
        return content.theme(theme::theme());
    };
    thread_local!(static NOTHING: ImageData = ImageData::from_rgba(1, 1, vec![0; 4]).expect("one pixel"));
    // Always there, so that the views stay the same ones when the picture comes.
    let (picture, frame) = behind.unwrap_or_else(|| (NOTHING.with(Clone::clone), Rect::default()));
    content.theme(theme::theme()).behind_window(&picture, frame)
}

/// In the top left corner of its window, which Windows never makes less than 39 pixels high.
/// The rest stays clear, and lets the clicks through.
pub fn cornered(content: Element, width: Flex, height: f32) -> Element {
    content
        .frame_flex(width, Flex::new().min(height).max(height))
        // A blur reads further than it draws, and would take the clicks there.
        .clipped()
        .frame_flex(fill(), fill())
        .frame_alignment(Alignment2D::TOP_LEADING)
}

/// A button that is only its content, lit under the pointer.
pub fn plain(content: impl Into<Element>, on: bool, radius: f32, action: impl FnMut() + 'static) -> Element {
    let content = content.into();
    let action = std::rc::Rc::new(std::cell::RefCell::new(action));
    component(move || {
        let over = State::new(false);
        let action = action.clone();
        ButtonWith(
            theme::lit(content.clone(), on || over.get(), radius).foreground(Token::Foreground),
            move || (action.borrow_mut())(),
        )
        .button_style(ButtonStyle::Plain)
        .on_hover(move |on| over.set(on))
    })
}

// The bar

pub fn bar(desktop: Shared<Desktop>, rank: usize) -> Element {
    component(move || {
        let (status, clock, active, open, behind) = desktop.with(|d| {
            let item = d.dock().into_iter().find(|i| i.active.is_some());
            let active = item.map(|i| {
                let window = d.windows.windows().iter().find(|w| Some(w.id) == i.active);
                (i.name, window.map(|w| w.title.clone()).unwrap_or_default())
            });
            (d.status, d.clock.to_string(), active, d.open, d.under(rank))
        });
        let (name, mut title) = active.unwrap_or_else(|| ("AzOS".into(), String::new()));
        let mut first = Vec::new();
        if theme::style() == Style::Glass {
            title.clear();
            let opener = desktop.clone();
            let mark = mark(18.0)
                .padding_hv(Spacing::Xs, 0.0)
                .frame_flex(Flex::new(), fill());
            let on = open == Some((Panel::Start, rank));
            let start = plain(mark, on, 8.0, move || toggle(&opener, Panel::Start, rank));
            first.push(start.accessibility_label("Start"));
        }
        let content = HStack![spacing: Spacing::Small;
            row(first, Spacing::Small),
            Text(name).font_weight(Weight::SemiBold).line_limit(1),
            Text(title).foreground(Token::Foreground.secondary()).line_limit(1),
            Spacer(),
            HStack![spacing: 0;
                windows(&desktop, rank, open),
                quick_opener(&desktop, rank, status, open),
                clock_opener(&desktop, rank, Text(clock), open),
            ],
        ]
        .font(Font::Footnote)
        .padding_insets(Insets {
            leading: if theme::style() == Style::Glass { 6.0 } else { 14.0 },
            trailing: 4.0,
            top: 3.0,
            bottom: 3.0,
        })
        .frame_flex(fill(), fill());
        let height = theme::look().bar.unwrap_or(crate::BAR);
        root(cornered(theme::strip(content), fill(), height), behind)
    })
}

/// What shows all the open windows.
fn windows(desktop: &Shared<Desktop>, rank: usize, open: Option<(Panel, usize)>) -> Element {
    let symbol = SystemImage("square.3.layers.3d").frame(30, 24);
    let desktop = desktop.clone();
    let on = open == Some((Panel::Overview, rank));
    plain(symbol, on, 8.0, move || toggle(&desktop, Panel::Overview, rank))
        .accessibility_label("All windows")
        .help("All windows")
        // Exactly: a plain button takes margins where it is free to.
        .frame(30, 24)
}

/// The state of the computer, which opens the quick settings.
fn quick_opener(
    desktop: &Shared<Desktop>,
    rank: usize,
    status: Option<Status>,
    open: Option<(Panel, usize)>,
) -> Element {
    let content = status.map_or_else(|| SystemImage("slider.horizontal.3"), symbols);
    opener(desktop, (Panel::Quick, rank), open, content, "Quick settings")
}

/// The clock, which opens the calendar, with a dot for what the apps told since.
fn clock_opener(
    desktop: &Shared<Desktop>,
    rank: usize,
    clock: Element,
    open: Option<(Panel, usize)>,
) -> Element {
    let mut parts = vec![clock];
    if desktop.with(|d| d.notices.unseen()) {
        parts.push(Circle().fill(Token::Tint).frame(7, 7).into_element());
    }
    let content = row(parts, Spacing::Small);
    opener(desktop, (Panel::Calendar, rank), open, content, "Calendar")
}

/// What opens a panel from the corner.
fn opener(
    desktop: &Shared<Desktop>,
    of: (Panel, usize),
    open: Option<(Panel, usize)>,
    content: Element,
    name: &str,
) -> Element {
    let content = content
        .padding_hv(Spacing::Small, 0.0)
        .frame_flex(Flex::new(), fill());
    let desktop = desktop.clone();
    plain(content, open == Some(of), 8.0, move || {
        toggle(&desktop, of.0, of.1)
    })
    .accessibility_label(name)
    // The least room around it.
    .control_size(ControlSize::Mini)
}

fn symbols(status: Status) -> Element {
    let mut parts = vec![network(status.network).0];
    parts.extend(status.sound.map(|s| SystemImage(speaker(s))));
    parts.extend(status.battery.map(|b| SystemImage(level(b))));
    row(parts, Spacing::Small)
}

pub fn network(network: Network) -> (Element, &'static str) {
    let (symbol, name) = match network {
        Network::Offline => ("wifi.slash", "Offline"),
        Network::Limited => ("wifi", "No Internet"),
        Network::Internet => ("wifi", "Connected"),
    };
    let faded = if network == Network::Limited { 0.5 } else { 1.0 };
    (SystemImage(symbol).opacity(faded).accessibility_label(name), name)
}

pub fn speaker(sound: Sound) -> &'static str {
    match sound.volume {
        _ if sound.muted => "speaker.slash",
        0..=33 => "speaker.wave.1",
        34..=66 => "speaker.wave.2",
        _ => "speaker.wave.3",
    }
}

fn level(battery: Battery) -> &'static str {
    match battery.level {
        _ if battery.plugged => "battery.100.bolt",
        0..=10 => "battery.0",
        11..=35 => "battery.25",
        36..=60 => "battery.50",
        61..=85 => "battery.75",
        _ => "battery.100",
    }
}

// The Dock

pub fn dock(desktop: Shared<Desktop>, rank: usize) -> Element {
    component(move || {
        let over = State::new(None::<usize>);
        let look = theme::look();
        let (items, open, behind, status, clock) = desktop.with(|d| {
            let items = d.dock().into_iter().map(|i| {
                let icon = d.icon(i.app.as_deref(), i.program.as_deref());
                (i, icon)
            });
            (
                items.collect::<Vec<_>>(),
                d.open,
                d.under_dock(rank),
                d.status,
                d.clock,
            )
        });
        let out = desktop.with(|d| d.dock_out(rank));
        // They shrink rather than leave the screen.
        let width = screens().get(rank).map_or(1280.0, |s| s.frame.width());
        let side = ((width - look.sides) / (items.len() + 1) as f32 - look.tile.width).clamp(16.0, look.icon);
        // The start panel is in use as an app is.
        let starting = open.is_some_and(|(panel, _)| panel == Panel::Start);
        let mut tiles = Vec::new();
        // In the bar, otherwise.
        if theme::style() != Style::Glass {
            let (opener, on) = (desktop.clone(), open == Some((Panel::Start, rank)));
            let start = Tile {
                name: "Start".into(),
                picture: mark(side),
                side,
                under: Mark::None,
                lit: on,
                place: 0,
                over,
                previews: None,
            };
            tiles.push(start.show(move || toggle(&opener, Panel::Start, rank)));
        }
        if theme::style() == Style::Waves {
            let line = Rectangle()
                .fill(Token::Foreground.opacity(0.18))
                .frame(1, side * 0.8);
            tiles.push(line.padding_hv(4.0, 0.0));
        }
        for (i, (item, icon)) in items.into_iter().enumerate() {
            tiles.push(dock_item(
                &desktop,
                rank,
                item,
                icon,
                (side, i + 1, over),
                starting,
            ));
        }
        let content = row(
            tiles,
            if look.bar.is_some() {
                Spacing::Xxs
            } else {
                Spacing::Xs
            },
        );
        let laid = if look.bar.is_some() {
            theme::island(content.padding(Spacing::Small)).frame_flex(fill(), fill())
        } else {
            let time = VStack![alignment: Alignment::Trailing, spacing: 0;
                Text(clock.time()),
                Text(clock.date()),
            ];
            let corner = HStack![
                Spacer(),
                windows(&desktop, rank, open),
                quick_opener(&desktop, rank, status, open),
                clock_opener(&desktop, rank, time.into_element(), open),
            ]
            .font(Font::Footnote)
            .padding_hv(Spacing::Small, 4.0);
            let strip = theme::strip(ZStack![corner, content].frame_flex(fill(), fill()));
            VStack![spacing: 0; Spacer(), strip.frame_flex(fill(), Flex::new().min(look.dock).max(look.dock))]
                .frame_flex(fill(), fill())
        };
        let away = if out { 0.0 } else { look.dock + look.above };
        // Its blur reads further than it draws, and would take the clicks there.
        let laid = laid
            .clipped()
            .offset(0.0, away)
            .animation(Animation::snappy(), out);
        root(laid, behind)
    })
}

/// The mark of AzOS: its waves.
fn mark(side: f32) -> Element {
    let waves = Canvas(|cx, size| {
        let (w, h) = (size.width, size.height);
        for (i, alpha) in [0.55, 1.0, 0.75].into_iter().enumerate() {
            let y = h * (0.34 + 0.17 * i as f32);
            let mut path = Path::new();
            path.move_to(Point::new(w * 0.2, y));
            path.cubic_to(
                Point::new(w * 0.4, y - h * 0.16),
                Point::new(w * 0.58, y + h * 0.17),
                Point::new(w * 0.8, y - h * 0.02),
            );
            let style = StrokeStyle::new(h * 0.085).cap(LineCap::Round);
            cx.stroke_with(path, Color::White.opacity(alpha), style);
        }
    });
    let colors = [0x35C8FF, 0x2F7BFF, 0x8A4DFF].map(Color::hex);
    waves.frame(side, side).background_shape(
        LinearGradient::new(colors)
            .from(UnitPoint::TOP_LEADING)
            .to(UnitPoint::BOTTOM_TRAILING),
        Shape::RoundedRectangle(CornerRadii::all(side * 0.26)),
    )
}

/// What is under an icon.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    None,
    Open,
    Active,
}

fn dock_item(
    desktop: &Shared<Desktop>,
    rank: usize,
    item: Item,
    icon: Option<ImageData>,
    (side, place, over): (f32, usize, State<Option<usize>>),
    starting: bool,
) -> Element {
    let picture = icon_view(icon, &item.name, side);
    let under = match (&item.active, item.windows.is_empty()) {
        (Some(_), _) if !starting => Mark::Active,
        (_, false) => Mark::Open,
        _ => Mark::None,
    };
    let mut menu = Vec::new();
    if let Some(app) = item.app.clone() {
        let (desktop, pinned) = (desktop.clone(), item.pinned);
        let label = if pinned { "Unpin from Dock" } else { "Pin to Dock" };
        menu.push(Button(label, move || pin(&desktop, &app, !pinned)));
    }
    if !item.windows.is_empty() {
        let windows = item.windows.clone();
        let label = if windows.len() > 1 {
            "Close all windows"
        } else {
            "Close"
        };
        menu.push(Button(label, move || system::close(&windows)));
    }
    let (name, key, desktop) = (item.name.clone(), item.key.clone(), desktop.clone());
    let previews = (!item.windows.is_empty()).then(|| {
        let (desktop, key) = (desktop.clone(), key.clone());
        move |icon: Option<Rect>| {
            let at = |r: Rect| preview::Icon {
                rank,
                center: r.center().x,
            };
            let icon = icon.map(|r| (key.clone(), at(r)));
            preview::point(&desktop, icon);
        }
    });
    let previews = previews.map(|p| std::rc::Rc::new(p) as std::rc::Rc<dyn Fn(Option<Rect>)>);
    let tile = Tile {
        name,
        picture,
        side,
        under,
        lit: under != Mark::None,
        place,
        over,
        previews,
    };
    tile.show(move || {
        if let Some(click) = item.click() {
            preview::close(&desktop);
            show(&desktop, None);
            desktop::click(&desktop, click);
        }
    })
    .context_menu(menu)
    .id(key)
}

/// An icon to click, that grows under the pointer, with a mark under it.
struct Tile {
    name: String,
    picture: Element,
    side: f32,
    under: Mark,
    /// On a strip, whether it stays lit without the pointer.
    lit: bool,
    /// Its rank in the Dock, and the one under the pointer.
    place: usize,
    over: State<Option<usize>>,
    /// Takes its frame in the Dock when the pointer comes, then nothing when it leaves.
    previews: Option<std::rc::Rc<dyn Fn(Option<Rect>)>>,
}

impl Tile {
    fn show(self, action: impl FnMut() + 'static) -> Element {
        let action = std::rc::Rc::new(std::cell::RefCell::new(action));
        component(move || self.view(&action))
    }

    fn view(&self, action: &std::rc::Rc<std::cell::RefCell<impl FnMut() + 'static>>) -> Element {
        let frame = State::new(Rect::ZERO);
        let (look, style) = (theme::look(), theme::style());
        let (action, previews) = (action.clone(), self.previews.clone());
        let (side, place, over) = (self.side, self.place, self.over);
        let (width, color) = match self.under {
            Mark::None => (4.0_f32, Color::Clear.into()),
            Mark::Open => (4.0, Paint::from(Token::Foreground.opacity(0.55))),
            // The bar already names the app in use.
            Mark::Active if style == Style::Glass => (4.0, Token::Foreground.into()),
            Mark::Active => (16.0, Token::Tint.into()),
        };
        let grown = match over.get().map(|o| o.abs_diff(place)) {
            Some(0) => look.grown[0],
            Some(1) => look.grown[1],
            _ => 1.0,
        };
        // From its foot.
        let up = -side * (grown - 1.0) / 2.0;
        let content = VStack![spacing: 4;
            self.picture.clone()
                .frame(side, side)
                .scale_effect(grown)
                .offset(0.0, up)
                .animation(Animation::snappy(), grown.to_bits()),
            Capsule().fill(color).frame(width, 4).animation(Animation::snappy(), width.to_bits()),
        ];
        let (width, height) = (side + look.tile.width, side + look.tile.height);
        let content = if style == Style::Strip {
            let on = self.lit || over.get() == Some(place);
            theme::lit(content.frame(width, height), on, look.corners[2])
        } else {
            content
        };
        let button = ButtonWith(content, move || (action.borrow_mut())())
            .button_style(ButtonStyle::Plain)
            .accessibility_label(self.name.clone());
        // The previews say more than the name.
        let button = if previews.is_some() {
            button
        } else {
            button.help(self.name.clone())
        };
        button
            // Exactly: a plain button takes margins where it is free to.
            .frame(width, height)
            .on_geometry_change(move |r| frame.set(r))
            .on_hover(move |on| {
                if on {
                    over.set(Some(place));
                } else if over.get() == Some(place) {
                    // Not when the pointer is already on the next one.
                    over.set(None);
                }
                if let Some(previews) = &previews {
                    previews(on.then(|| frame.get()));
                }
            })
    }
}

// The previews of the windows of an app

pub fn previews(desktop: Shared<Desktop>) -> Element {
    component(move || {
        let (cards, behind) = desktop.with(|d| {
            let Some(shown) = &d.preview else {
                return (Vec::new(), None);
            };
            let item = d.dock().into_iter().find(|i| i.key == shown.key);
            let icon = item.and_then(|i| d.icon(i.app.as_deref(), i.program.as_deref()));
            let cards = preview::windows(d, &shown.key, shown.icon.rank)
                .into_iter()
                .map(|id| {
                    let window = d.windows.windows().iter().find(|w| w.id == id);
                    let title = window.map(|w| w.title.clone()).unwrap_or_default();
                    (id, shown.icon.rank, title, icon.clone())
                });
            (cards.collect(), shown.behind.clone())
        });
        let count = cards.len();
        let cards = cards.into_iter().map(|c| card(&desktop, c)).collect();
        let content = stack(Axis::Horizontal, Spacing::Small, cards).padding(theme::PREVIEW_GAP);
        let (held, fitted) = (desktop.clone(), desktop.clone());
        let panel = theme::panel(content.frame_flex(fill(), fill()))
            .on_hover(move |on| preview::hold(&held, on))
            .on_change(count, move || preview::fit(&fitted));
        root(panel, Under::Picture(behind))
    })
}

/// A window, the screen of the previews, its title and the icon of its app.
type Card = (WindowId, usize, String, Option<ImageData>);

fn card(desktop: &Shared<Desktop>, (id, rank, title, icon): Card) -> Element {
    let Size { width, height } = theme::PREVIEW;
    // The icon shows until Windows lays the window over it.
    let inside = icon_view(icon, &title, 48.0)
        .frame(width - 12.0, height - 12.0)
        .on_geometry_change(move |room| system::show_live(preview::WINDOW, id, rank, room));
    let desktop = desktop.clone();
    let open = plain(inside.frame(width, height), false, 12.0, move || {
        preview::close(&desktop);
        system::click(Click::Activate(id));
    })
    .accessibility_label(title.clone())
    .frame(width, height);
    let close = plain(
        SystemImage("xmark")
            .font(Font::Footnote)
            .frame(theme::PREVIEW_TITLE, theme::PREVIEW_TITLE),
        false,
        theme::PREVIEW_TITLE / 2.0,
        move || system::close(&[id]),
    )
    .accessibility_label("Close")
    .frame(theme::PREVIEW_TITLE, theme::PREVIEW_TITLE);
    VStack![spacing: Spacing::Small;
        HStack![spacing: Spacing::Xs;
            Text(title).font(Font::Footnote).line_limit(1),
            Spacer(),
            close,
        ]
        .padding_hv(Spacing::Xs, 0.0)
        .frame(width, theme::PREVIEW_TITLE),
        open,
    ]
    .id(id.0 as i64)
}

/// The icon of an app, or its first letter until it is read.
pub fn icon_view(icon: Option<ImageData>, name: &str, side: f32) -> Element {
    match icon {
        Some(icon) => Image(icon).resizable().frame(side, side),
        None => Text(name.chars().next().unwrap_or('?').to_uppercase().to_string())
            .font(Font::System {
                size: side * 0.5,
                weight: Weight::SemiBold,
            })
            .frame(side, side)
            .background_shape(
                Token::Foreground.quaternary(),
                Shape::RoundedRectangle(CornerRadii::all(side * 0.24)),
            ),
    }
}

// The start panel

pub fn start(desktop: Shared<Desktop>) -> Element {
    component(move || {
        let typed = State::new(String::new());
        let focused = State::new(true);
        let (open, apps, pins, behind, taskbar, win_key, covers) = desktop.with(|d| {
            let found = search(&d.apps, &typed.get())
                .into_iter()
                .map(|a| (a.clone(), d.icon(Some(&a.id), None)));
            (
                d.open,
                found.collect::<Vec<_>>(),
                d.pins(),
                d.screen.clone(),
                d.taskbar,
                d.win_key,
                (d.covers, d.left),
            )
        });
        let first = apps.first().map(|(app, _)| app.clone());
        let searching = !typed.get().trim().is_empty();
        let results = if apps.is_empty() {
            Text("No app with this name").foreground(Token::Foreground.secondary())
        } else {
            grid(&desktop, apps, &pins, searching)
        };
        let (submit, close) = (desktop.clone(), desktop.clone());
        let field = HStack![spacing: Spacing::Small;
            SystemImage("magnifyingglass").foreground(Token::Foreground.secondary()),
            TextField("Search apps", typed)
                .text_field_style_plain(true)
                .focused(focused)
                .on_submit(move || {
                    if let Some(app) = &first {
                        launch(&submit, &app.id);
                    }
                })
                .on_key_press(KeyEquivalent::Escape, move |_| {
                    show(&close, None);
                    KeyPressResult::Handled
                }),
        ]
        .font(Font::Title3)
        .padding_hv(Spacing::Large, Spacing::Medium);
        let content = VStack![spacing: Spacing::Medium;
            theme::tile(field),
            results.frame_flex(fill(), fill()),
            footer(&desktop, taskbar, win_key, covers),
        ]
        .padding(Spacing::Large);
        // Each time, a fresh search.
        let fresh = theme::panel(content).on_change(open, move || {
            typed.set(String::new());
            focused.set(true);
        });
        root(fresh, Under::Picture(behind))
    })
}

fn launch(desktop: &Shared<Desktop>, app: &str) {
    show(desktop, None);
    desktop::click(desktop, Click::Launch(app.into()));
}

fn grid(
    desktop: &Shared<Desktop>,
    apps: Vec<(App, Option<ImageData>)>,
    pins: &[String],
    searching: bool,
) -> Element {
    let (desktop, pins) = (desktop.clone(), pins.to_vec());
    let rows: Vec<_> = apps.into_iter().enumerate().collect();
    let grid = LazyVGrid(
        vec![GridItem::adaptive(theme::look().start_cell)],
        ForEach(rows, move |(i, (app, icon))| {
            let content = VStack![spacing: Spacing::Small;
                icon_view(icon.clone(), &app.name, theme::look().start_icon),
                Text(app.name.clone()).font(Font::Footnote).line_limit(1),
            ]
            .padding(Spacing::Small)
            .frame_flex(fill(), Flex::new());
            let (starter, pinner) = (desktop.clone(), desktop.clone());
            let (id, of) = (app.id.clone(), app.id.clone());
            let pinned = pins.contains(&app.id);
            let label = if pinned { "Unpin from Dock" } else { "Pin to Dock" };
            // The one Enter opens is lit.
            plain(
                content,
                searching && *i == 0,
                theme::look().corners[2],
                move || launch(&starter, &id),
            )
            .accessibility_label(app.name.clone())
            .context_menu(vec![Button(label, move || pin(&pinner, &of, !pinned))])
            .id(app.id.clone())
        }),
    )
    .spacing(Spacing::Xs);
    ScrollView![grid.into_element()]
}

/// Who is there, and the ways out.
fn footer(desktop: &Shared<Desktop>, taskbar: Option<bool>, win_key: bool, covers: (bool, bool)) -> Element {
    let mut power = vec![
        Button("Lock", || system::power(Power::Lock)),
        Button("Restart", || system::power(Power::Restart)),
        Button("Shut down", || system::power(Power::Off)),
        Divider(),
    ];
    let keys = desktop.clone();
    let win = Bind::new(move || win_key, move |on| use_win_key(&keys, on));
    power.push(Toggle("Windows key opens AzOS", win));
    let (apps, (on, left)) = (desktop.clone(), covers);
    // The panel leaves the windows to be seen. Its waves also keep a slow graphics card busy, and each change of size
    // of our windows waits for it.
    let covers = Bind::new(
        move || on,
        move |on| {
            show(&apps, None);
            buttons::ask(&apps, on);
        },
    );
    power.push(Toggle("AzOS buttons on windows (beta)", covers));
    if on {
        let apps = desktop.clone();
        let left = Bind::new(
            move || left,
            move |on| {
                show(&apps, None);
                buttons::ask_left(&apps, on);
            },
        );
        power.push(Toggle("On the left, title centered", left));
    }
    if let Some(shown) = taskbar {
        let desktop = desktop.clone();
        let taskbar = Bind::new(
            move || shown,
            move |on| {
                show(&desktop, None);
                show_taskbar(&desktop, on);
            },
        );
        power.push(Toggle("Show Windows taskbar", taskbar));
    }
    power.push(Button("Quit AzOS", system::quit));
    power.push(Button(version(), || {}).disabled(true));
    HStack![spacing: Spacing::Small;
        SystemImage("person.crop.circle").font(Font::Title2),
        Text(system::user()).font_weight(Weight::Medium).line_limit(1),
        Spacer(),
        MenuWithIcon("Power", "power", power)
        .label_style(LabelStyle::IconOnly),
    ]
    .into_element()
}

/// "AzOS 0.1.0 (12)", or "(dev)" for a build that looks for no update.
pub fn version() -> String {
    let build = azos_core::update::build().map_or("dev".into(), |build| build.to_string());
    format!("AzOS {} ({build})", env!("CARGO_PKG_VERSION"))
}

// The quick settings

pub fn quick(desktop: Shared<Desktop>) -> Element {
    component(move || {
        let (status, clock, behind, update, media) =
            desktop.with(|d| (d.status, d.clock, d.screen.clone(), d.update, d.media.clone()));
        let mut tiles = Vec::new();
        // Only what there is: an empty part would leave its space.
        let mut parts = Vec::new();
        if let Some(status) = status {
            let (symbol, name) = network(status.network);
            tiles.push(fact(symbol, "Network", name.into()));
            if let Some(battery) = status.battery {
                let state = if battery.plugged { "Plugged in" } else { "Battery" };
                tiles.push(fact(
                    SystemImage(level(battery)),
                    state,
                    format!("{}%", battery.level),
                ));
            }
            parts.push(row(tiles, Spacing::Small));
            parts.extend(status.sound.map(|sound| theme::tile(slider(&desktop, sound))));
        }
        parts.extend(media.map(playing));
        parts.extend(update.then(new_version));
        let style = Bind::new(theme::style, place::use_style);
        let settings = desktop.clone();
        let close = desktop.clone();
        let content = VStack![spacing: Spacing::Medium;
            HStack![spacing: Spacing::Small;
                VStack![alignment: Alignment::Leading, spacing: 0;
                    Text(clock.time()).font(Font::LargeTitle).font_weight(Weight::SemiBold),
                    Text(clock.date()).font(Font::Footnote).foreground(Token::Foreground.secondary()),
                ],
                Spacer(),
                round("gearshape", "Settings", move || launch(&settings, SETTINGS)),
                round("lock", "Lock", || system::power(Power::Lock)),
            ],
            stack(Axis::Vertical, Spacing::Medium, parts),
            Spacer(),
            Picker("Style", style, theme::STYLES.map(|s| (s, s.look().name))),
        ]
        .padding(Spacing::Large)
        .frame_flex(fill(), fill());
        let panel = theme::panel(content).on_key_press(KeyEquivalent::Escape, move |_| {
            show(&close, None);
            KeyPressResult::Handled
        });
        root(panel, Under::Picture(behind))
    })
}

/// What an app plays, and how to go on.
fn playing((media, cover): (Media, Option<ImageData>)) -> Element {
    const COVER: f32 = 44.0;
    let radius = Shape::RoundedRectangle(CornerRadii::all(8.0));
    let cover = match cover {
        Some(cover) => Image(cover).resizable().frame(COVER, COVER).corner_radius(8.0),
        None => SystemImage("music.note")
            .frame(COVER, COVER)
            .background_shape(Token::Foreground.quaternary(), radius),
    };
    let title = if media.title.is_empty() {
        "Unknown title".into()
    } else {
        media.title
    };
    let artist = if media.artist.is_empty() {
        HStack![].into_element()
    } else {
        let artist = Text(media.artist).font(Font::Footnote).line_limit(1);
        artist.foreground(Token::Foreground.secondary())
    };
    let (symbol, name) = if media.playing {
        ("pause", "Pause")
    } else {
        ("play", "Play")
    };
    let can = media.can;
    let orders = [
        (can.previous, "backward.end", "Previous", Order::Previous),
        (can.toggle, symbol, name, Order::Toggle),
        (can.next, "forward.end", "Next", Order::Next),
    ];
    let orders = orders
        .into_iter()
        .filter(|(can, ..)| *can)
        .map(|(_, symbol, name, order)| round(symbol, name, move || system::ask(order)));
    let content = HStack![spacing: Spacing::Small;
        cover,
        VStack![alignment: Alignment::Leading, spacing: 0;
            Text(title).font_weight(Weight::Medium).line_limit(1),
            artist,
        ]
            .frame_flex(fill(), Flex::new())
            .frame_alignment(Alignment2D::LEADING),
        stack(Axis::Horizontal, 0.0, orders.collect()),
    ]
    .padding(Spacing::Medium)
    .frame_flex(fill(), Flex::new());
    theme::tile(content)
}

/// Without a click, it takes its place the next time AzOS starts.
fn new_version() -> Element {
    let content = HStack![spacing: Spacing::Small;
        Text("Update ready").font_weight(Weight::Medium).line_limit(1),
        Spacer(),
        Button("Restart AzOS", system::update).button_style(ButtonStyle::Prominent),
    ]
    .padding_hv(Spacing::Medium, Spacing::Small)
    .frame_flex(fill(), Flex::new());
    theme::tile(content)
}

pub fn round(symbol: &str, name: &str, action: impl FnMut() + 'static) -> Element {
    plain(
        SystemImage(symbol).font(Font::Title3).frame(36, 36),
        false,
        18.0,
        action,
    )
    .accessibility_label(name)
    .help(name)
}

fn fact(symbol: Element, name: &str, value: String) -> Element {
    let words = VStack![alignment: Alignment::Leading, spacing: 0;
        Text(name).font(Font::Footnote).foreground(Token::Foreground.secondary()),
        Text(value).font_weight(Weight::Medium).line_limit(1),
    ];
    let content = HStack![spacing: Spacing::Small;
        symbol
            .foreground(Color::White)
            .frame(32, 32)
            .background_shape(Token::Tint, Shape::Capsule),
        words,
        Spacer(),
    ]
    .padding(Spacing::Medium)
    .frame_flex(fill(), Flex::new());
    theme::tile(content)
}

fn slider(desktop: &Shared<Desktop>, sound: Sound) -> Element {
    let moved = desktop.clone();
    let volume = Bind::new(
        move || f64::from(sound.volume),
        move |v: f64| {
            let volume = v.round().clamp(0.0, 100.0) as u8;
            // At once under the finger; Windows confirms after.
            moved.update(|d| {
                if let Some(sound) = d.status.as_mut().and_then(|s| s.sound.as_mut()) {
                    sound.volume = volume;
                }
            });
            system::set_volume(volume);
        },
    );
    let (help, muted) = (if sound.muted { "Unmute" } else { "Mute" }, sound.muted);
    HStack![spacing: Spacing::Small;
        round(speaker(sound), help, move || system::set_muted(!muted)),
        Slider(volume, 0.0..=100.0).accessibility_label("Volume"),
    ]
    .padding_hv(Spacing::Medium, Spacing::Small)
}
