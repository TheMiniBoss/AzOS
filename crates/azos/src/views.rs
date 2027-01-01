//! The bar, the Dock and the launcher.

use azos_core::apps::{App, search};
use azos_core::dock::Item;
use azos_core::status::{Network, Status};
use veka::prelude::*;
use veka::ui::views::{KeyPressResult, stack};

use crate::desktop::{Desktop, show_launcher};
use crate::{system, theme};

pub fn bar(desktop: Shared<Desktop>) -> Element {
    component(move || {
        let (status, clock, name) = desktop.with(|d| {
            let active = d.dock().into_iter().find(|i| i.active.is_some());
            (d.status, d.clock.to_string(), active.map(|i| i.name))
        });
        let right = match status {
            Some(s) => status_view(s),
            None => HStack![].into_element(),
        };
        let content = HStack![spacing: Spacing::Large;
            Text(name.unwrap_or_else(|| "AzOS".into())).font_weight(Weight::SemiBold).line_limit(1),
            Spacer(),
            right,
            Text(clock).numeric(),
        ]
        .font(Font::Footnote)
        .padding_hv(Spacing::Medium, 0.0)
        .frame_flex(Flex::new().max(f32::INFINITY), Flex::new().max(f32::INFINITY));
        theme::strip(content).theme(theme::theme())
    })
}

fn status_view(status: Status) -> Element {
    let (network, network_name) = match status.network {
        Network::Offline => ("wifi.slash", "Offline"),
        Network::Limited => ("wifi", "Connected without Internet"),
        Network::Internet => ("wifi", "Connected"),
    };
    let mut parts = vec![
        SystemImage(network)
            .accessibility_label(network_name)
            .help(network_name)
            .opacity(if status.network == Network::Limited {
                0.5
            } else {
                1.0
            }),
    ];
    if let Some(sound) = status.sound {
        let symbol = match sound.volume {
            _ if sound.muted => "speaker.slash",
            0..=33 => "speaker.wave.1",
            34..=66 => "speaker.wave.2",
            _ => "speaker.wave.3",
        };
        let help = if sound.muted { "Unmute" } else { "Mute" };
        let label =
            HStack![spacing: Spacing::Xs; SystemImage(symbol), Text(format!("{}%", sound.volume)).numeric()];
        parts.push(
            ButtonWith(label.foreground(Token::Foreground), move || {
                system::set_muted(!sound.muted)
            })
            .button_style(ButtonStyle::Plain)
            .accessibility_label(help)
            .help(help),
        );
    }
    if let Some(battery) = status.battery {
        let symbol = match battery.level {
            _ if battery.plugged => "battery.100.bolt",
            0..=10 => "battery.0",
            11..=35 => "battery.25",
            36..=60 => "battery.50",
            61..=85 => "battery.75",
            _ => "battery.100",
        };
        parts.push(
            HStack![spacing: Spacing::Xs; SystemImage(symbol), Text(format!("{}%", battery.level)).numeric()]
                .into_element(),
        );
    }
    row(parts, Spacing::Large)
}

fn row(views: Vec<Element>, spacing: Spacing) -> Element {
    stack(Axis::Horizontal, spacing, views)
}

pub fn dock(desktop: Shared<Desktop>) -> Element {
    component(move || {
        let (items, launcher) = desktop.with(|d| {
            let items = d.dock().into_iter().map(|i| {
                let icon = d.icon(i.app.as_deref(), i.program.as_deref());
                (i, icon)
            });
            (items.collect::<Vec<_>>(), d.launcher)
        });
        // They shrink rather than leave the screen.
        let width = screens()
            .iter()
            .find(|s| s.primary)
            .map_or(1280.0, |s| s.frame.width());
        let side = ((width - 80.0) / (items.len() + 1) as f32 - 12.0).clamp(20.0, theme::DOCK_ICON);
        let opener = desktop.clone();
        let mut tiles = vec![tile(
            "Apps",
            SystemImage("square.grid.3x3").font(Font::System {
                size: side * 0.6,
                weight: Weight::Regular,
            }),
            side,
            launcher,
            0,
            move || show_launcher(&opener, !launcher),
        )];
        for (item, icon) in items {
            tiles.push(dock_item(item, icon, side).id(tiles.len() as i64));
        }
        let content = row(tiles, Spacing::Xs).padding(Spacing::Small);
        theme::surface(content, 24.0, false)
            .frame_flex(Flex::new().max(f32::INFINITY), Flex::new().max(f32::INFINITY))
            .theme(theme::theme())
    })
}

fn dock_item(item: Item, icon: Option<ImageData>, side: f32) -> Element {
    let picture = icon_view(icon, &item.name, side);
    let (name, active, windows) = (item.name.clone(), item.active.is_some(), item.windows.len());
    let closing = item.windows.clone();
    tile(&name, picture, side, active, windows, move || {
        if let Some(click) = item.click() {
            system::click(click);
        }
    })
    .context_menu(vec![Button(
        if windows > 1 { "Close all windows" } else { "Close" },
        move || system::close(&closing),
    )])
}

/// A picture to click, with a dot for each open window (three at most).
fn tile(
    name: &str,
    picture: Element,
    side: f32,
    lit: bool,
    windows: usize,
    action: impl FnMut() + 'static,
) -> Element {
    let dots = (0..windows.min(3)).map(|_| Circle().fill(Token::Foreground.secondary()).frame(4, 4));
    let content = VStack![spacing: 2;
        picture.frame(side, side),
        row(dots.collect(), Spacing::Xxs).frame(side, 4),
    ]
    .padding(4);
    ButtonWith(
        theme::lit(content, lit, 14.0).foreground(Token::Foreground),
        action,
    )
    .button_style(ButtonStyle::Plain)
    .accessibility_label(name)
    .help(name)
}

/// The icon of an app, or its first letter until it is read.
fn icon_view(icon: Option<ImageData>, name: &str, side: f32) -> Element {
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

pub fn launcher(desktop: Shared<Desktop>) -> Element {
    component(move || {
        let typed = State::new(String::new());
        let focused = State::new(true);
        let (open, apps) = desktop.with(|d| {
            let found = search(&d.apps, &typed.get())
                .into_iter()
                .map(|a| (a.clone(), d.icon(Some(&a.id), None)));
            (d.launcher, found.collect::<Vec<_>>())
        });
        let first = apps.first().map(|(app, _)| app.clone());
        let searching = !typed.get().trim().is_empty();
        let nothing = apps.is_empty();

        let start = {
            let desktop = desktop.clone();
            move |app: &App| {
                system::launch(&app.id);
                show_launcher(&desktop, false);
            }
        };
        let submit = start.clone();
        let close = desktop.clone();
        let field = HStack![spacing: Spacing::Small;
            SystemImage("magnifyingglass"),
            TextField("Search apps", typed)
                .text_field_style_plain(true)
                .focused(focused)
                .on_submit(move || {
                    if let Some(app) = &first {
                        submit(app);
                    }
                })
                .on_key_press(KeyEquivalent::Escape, move |_| {
                    show_launcher(&close, false);
                    KeyPressResult::Handled
                }),
            Button("Quit AzOS", system::quit).font(Font::Body),
        ]
        .font(Font::Title3)
        .padding(Spacing::Large);

        let rows: Vec<_> = apps.into_iter().enumerate().collect();
        let grid = LazyVGrid(
            vec![GridItem::adaptive(112.0)],
            ForEach(rows, move |(i, (app, icon))| {
                let (start, chosen) = (start.clone(), app.clone());
                let content = VStack![spacing: Spacing::Small;
                    icon_view(icon.clone(), &app.name, theme::LAUNCHER_ICON),
                    Text(app.name.clone()).font(Font::Footnote).line_limit(1),
                ]
                .padding(Spacing::Small)
                .frame_flex(Flex::new().max(f32::INFINITY), Flex::new());
                // The one Enter opens.
                ButtonWith(
                    theme::lit(content, searching && *i == 0, 16.0).foreground(Token::Foreground),
                    move || start(&chosen),
                )
                .button_style(ButtonStyle::Plain)
                .accessibility_label(app.name.clone())
                .id(app.id.clone())
            }),
        )
        .spacing(Spacing::Small);
        let results = if nothing {
            Text("No app with this name").foreground(Token::Foreground.secondary())
        } else {
            ScrollView![grid.into_element().padding(Spacing::Small)]
        };
        let content = VStack![spacing: 0;
            field,
            results.frame_flex(Flex::new().max(f32::INFINITY), Flex::new().max(f32::INFINITY)),
        ]
        .padding(Spacing::Small);
        theme::surface(content, 28.0, true)
            .padding(Spacing::Small)
            // Each time, a fresh search.
            .on_change(open, move || {
                typed.set(String::new());
                focused.set(true);
            })
            .theme(theme::theme())
    })
}
