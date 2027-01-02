//! The notifications, under the calendar.

use std::collections::HashSet;

use azos_core::notifications::{Ask, Note};
use veka::prelude::*;
use veka::ui::views::stack;

use crate::desktop::{self, Desktop, Panel, resize, show};
use crate::views::{fill, icon_view, plain};
use crate::{system, theme};

pub struct Kept {
    /// `None` when Windows does not let us read them.
    list: Option<Vec<Note>>,
    /// The ones that the user had before their eyes.
    seen: HashSet<u32>,
    looks: bool,
}

/// Until Windows answers, nothing to say.
impl Default for Kept {
    fn default() -> Kept {
        Kept {
            list: Some(Vec::new()),
            seen: HashSet::new(),
            looks: false,
        }
    }
}

impl Kept {
    /// Whether some came since the last look.
    pub fn unseen(&self) -> bool {
        let mut all = self.list.iter().flatten();
        all.any(|note| !self.seen.contains(&note.id))
    }

    /// The panel that shows them opens or closes.
    pub fn look(&mut self, on: bool) {
        self.looks = on;
        if on {
            self.seen = self.list.iter().flatten().map(|note| note.id).collect();
        }
    }
}

pub fn told(desktop: &Shared<Desktop>, now: Option<Vec<Note>>) {
    desktop.update(|d| {
        d.notices.list = now;
        d.notices.look(d.notices.looks);
    });
    resize(desktop, Panel::Calendar, size(desktop));
}

/// The size of the calendar with them.
pub fn size(desktop: &Shared<Desktop>) -> Size {
    desktop.with(|d| theme::calendar(d.notices.list.as_ref().map(Vec::len)))
}

pub fn view(desktop: &Shared<Desktop>) -> Element {
    let Some(list) = desktop.with(|d| d.notices.list.clone()) else {
        return title("Allow", || system::ask_notices(Ask::Access));
    };
    if list.is_empty() {
        return HStack![].into_element();
    }
    let notes = list.into_iter().map(|note| one(desktop, note)).collect();
    VStack![spacing: 0;
        title("Clear all", || system::ask_notices(Ask::Clear)),
        ScrollView![stack(Axis::Vertical, theme::PREVIEW_GAP, notes)].frame_flex(fill(), fill()),
    ]
    .frame_flex(fill(), fill())
}

fn title(action: &str, act: impl FnMut() + 'static) -> Element {
    let does = Text(action).font(Font::Footnote).padding_hv(Spacing::Small, 4.0);
    HStack![
        Text("Notifications")
            .font_weight(Weight::SemiBold)
            .padding_hv(Spacing::Small, 0.0),
        Spacer(),
        plain(does, false, 8.0, act).control_size(ControlSize::Mini),
    ]
    .frame_flex(
        fill(),
        Flex::new().min(theme::NOTES_TITLE).max(theme::NOTES_TITLE),
    )
}

/// A click goes to its app, and it has been read.
fn one(desktop: &Shared<Desktop>, note: Note) -> Element {
    let (icon, now) = desktop.with(|d| (d.icon(Some(&note.app), None), d.clock));
    let quiet = |text: String| {
        Text(text)
            .font(Font::Footnote)
            .foreground(Token::Foreground.secondary())
            .line_limit(1)
    };
    let (id, when) = (note.id, note.when(&now));
    let from = if note.name.is_empty() {
        when
    } else {
        format!("{} · {when}", note.name)
    };
    let mut lines = vec![
        quiet(from),
        Text(note.title).font_weight(Weight::Medium).line_limit(1),
    ];
    if !note.text.is_empty() {
        lines.push(quiet(note.text));
    }
    let lines = lines
        .into_iter()
        .map(|l| {
            l.frame_flex(fill(), Flex::new())
                .frame_alignment(Alignment2D::LEADING)
        })
        .collect();
    let words = stack(Axis::Vertical, 0.0, lines);
    let content = HStack![spacing: Spacing::Small;
        icon_view(icon, &note.name, 32.0),
        words,
    ]
    .padding_hv(Spacing::Medium, 0.0)
    // A button keeps room around what has no size of its own: this one, less the edges of the panel.
    .frame(theme::CALENDAR.width - 32.0, theme::NOTE);
    let (desktop, app) = (desktop.clone(), note.app);
    let open = plain(theme::tile(content), false, theme::look().corners[1], move || {
        show(&desktop, None);
        desktop::go_to(&desktop, &app);
        system::ask_notices(Ask::Remove(id));
    })
    .control_size(ControlSize::Mini);
    let cross = plain(
        SystemImage("xmark").font(Font::Caption).frame(22, 22),
        false,
        11.0,
        move || system::ask_notices(Ask::Remove(id)),
    )
    .accessibility_label("Remove")
    .help("Remove")
    .control_size(ControlSize::Mini)
    .padding(4.0);
    ZStack![open, HStack![Spacer(), VStack![spacing: 0; cross, Spacer()]]]
        .frame_flex(fill(), Flex::new().min(theme::NOTE).max(theme::NOTE))
}
