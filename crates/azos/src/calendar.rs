//! The calendar that the clock opens: a month at a time.

use veka::prelude::*;
use veka::ui::views::{FirstWeekday, KeyPressResult, stack};
use veka::ui::{Date, Environment, Weekday};

use crate::desktop::{Desktop, Panel, Under, show};
use crate::views::{fill, root, round};
use crate::{notices, theme};

/// As many as the longest month takes, so that the panel keeps its size.
const WEEKS: i64 = 6;
const LINE: f32 = 32.0;

pub fn view(desktop: Shared<Desktop>) -> Element {
    component(move || {
        let (clock, open, behind) = desktop.with(|d| {
            let open = d.open.filter(|(panel, _)| *panel == Panel::Calendar);
            (d.clock, open, d.screen.clone())
        });
        let today = Date::clamped(clock.year.into(), clock.month as u8, clock.day as u8);
        // From the month of today.
        let away = State::new(0_i64);
        let focused = State::new(true);
        let month = today.first_of_month().add_months(away.get());
        let turn = move |by: i64| move || away.set(away.get() + by);

        let head = VStack![alignment: Alignment::Leading, spacing: 0;
            Text(clock.time()).font(Font::LargeTitle).font_weight(Weight::SemiBold),
            Text(format!("{} {}", clock.date(), clock.year))
                .font(Font::Footnote)
                .foreground(Token::Foreground.secondary()),
        ];
        let title = HStack![spacing: 0;
            Text(format!("{} {}", month.month_name(), month.year))
                .font_weight(Weight::SemiBold)
                .padding_hv(Spacing::Small, 0.0),
            Spacer(),
            // Only when there is a way back.
            if away.get() == 0 {
                HStack![].into_element()
            } else {
                round("arrow.uturn.backward", "Today", move || away.set(0))
            },
            round("chevron.left", "Previous month", turn(-1)),
            round("chevron.right", "Next month", turn(1)),
        ];
        let first = Environment::get::<FirstWeekday>();
        let mut lines = vec![title.into_element(), names(first)];
        lines.extend(days(month, today, first));
        let content = VStack![alignment: Alignment::Leading, spacing: Spacing::Medium;
            head,
            theme::tile(stack(Axis::Vertical, 0.0, lines).padding(Spacing::Small)),
            notices::view(&desktop),
        ]
        .padding(Spacing::Large)
        .frame_flex(fill(), fill())
        .frame_alignment(Alignment2D::TOP_LEADING);
        let close = desktop.clone();
        let panel = theme::panel(content)
            .focusable()
            .focused(focused)
            .on_any_key_press(move |press| {
                match press.key {
                    KeyEquivalent::Escape => show(&close, None),
                    KeyEquivalent::ArrowLeft => turn(-1)(),
                    KeyEquivalent::ArrowRight => turn(1)(),
                    _ => return KeyPressResult::Ignored,
                }
                KeyPressResult::Handled
            })
            // Each time, the month of today.
            .on_change(open, move || {
                away.set(0);
                focused.set(true);
            });
        root(panel, Under::Picture(behind))
    })
}

fn line(cells: Vec<Element>, height: f32) -> Element {
    let cells = cells
        .into_iter()
        .map(|c| c.frame_flex(fill(), Flex::new().min(height).max(height)))
        .collect();
    stack(Axis::Horizontal, 0.0, cells)
}

fn names(first: Weekday) -> Element {
    let day = |i| Weekday::from_index(i64::from(first.index()) + i).short_name();
    let names = (0..7).map(|i| {
        Text(day(i))
            .font(Font::Footnote)
            .foreground(Token::Foreground.secondary())
    });
    line(names.collect(), 24.0)
}

/// The weeks of a month, with the days of the ones around it that share them.
fn days(month: Date, today: Date, first: Weekday) -> impl Iterator<Item = Element> {
    let before = i64::from(month.weekday().index()) - i64::from(first.index());
    let start = month.add_days(-before.rem_euclid(7));
    (0..WEEKS).map(move |week| {
        let days = (0..7).map(|i| {
            let day = start.add_days(week * 7 + i);
            let number = Text(day.day.to_string()).frame(LINE - 4.0, LINE - 4.0);
            if day == today {
                number
                    .font_weight(Weight::SemiBold)
                    .foreground(Color::White)
                    .background_shape(Token::Tint, Shape::Capsule)
            } else if day.month == month.month {
                number
            } else {
                number.foreground(Token::Foreground.tertiary())
            }
        });
        line(days.collect(), LINE)
    })
}
