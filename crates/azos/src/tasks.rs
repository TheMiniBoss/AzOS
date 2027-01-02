//! The Tasks app: what runs, what it takes, and how to end it.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use azos_core::apps::{Icon, TASKS};
use azos_core::settings::bytes;
use azos_core::tasks::{Load, Task, load, share, speed, tasks};
use veka::foundation::Key as Press;
use veka::graphics::CornerRadii;
use veka::prelude::*;
use veka::ui::run_on_main_thread;
use veka::ui::views::{AlertAction, Chart, ContentUnavailableView, KeyPressResult, TableSort, stack};

use crate::desktop::{Desktop, image};
use crate::settings::{note, quiet, symbol};
use crate::views::fill;
use crate::{files, system, theme};

/// The name of its window.
pub const WINDOW: &str = "tasks";

const EVERY: Duration = Duration::from_millis(1500);
/// How many readings the curves hold: a minute and a half.
const KEPT: usize = 60;

#[derive(Default)]
struct Tasks {
    /// `None` until there are two readings.
    all: Option<Rc<Vec<Task>>>,
    loads: VecDeque<Load>,
    /// What is in use, and all of it.
    memory: (u64, u64),
    pictures: HashMap<String, ImageData>,
    chosen: Option<Key>,
    typed: String,
    sort: Option<TableSort>,
    /// To end, once the user says so.
    ending: Option<Task>,
    refused: Option<String>,
}

thread_local! {
    static STATE: RefCell<Option<Shared<Tasks>>> = const { RefCell::new(None) };
}

/// Whether a thread reads the computer, which it does for as long as the window is open.
static FOLLOWED: Mutex<bool> = Mutex::new(false);

fn state() -> Shared<Tasks> {
    STATE.with_borrow_mut(|s| s.get_or_insert_with(|| Shared::new(Tasks::default())).clone())
}

/// Declares its window, which opens when it is asked for.
pub fn declare(app: App) -> App {
    let window = Window::new("Tasks")
        .size(Size::new(820.0, 640.0))
        .min_size(Size::new(620.0, 420.0));
    app.window_group(WINDOW, window, || window_view(state()).on_appear(follow))
}

/// Its icon in the Dock.
pub fn start(desktop: &Shared<Desktop>) {
    let drawn = ImageRenderer::new(symbol("waveform.path.ecg", 0x1FA862, 64.0))
        .is_opaque(false)
        .scale(2.0)
        .rgba();
    match drawn {
        Ok((width, height, rgba)) => desktop.update(|d| {
            d.add_icon(TASKS.into(), Icon { width, height, rgba });
        }),
        Err(e) => eprintln!("AzOS: no icon for the tasks: {e}"),
    }
}

pub fn open() {
    open_window(WINDOW);
}

fn follow() {
    if std::mem::replace(&mut *FOLLOWED.lock().unwrap(), true) {
        return;
    }
    // The curves would join two moments far apart.
    state().update(|t| {
        t.loads.clear();
        t.refused = None;
    });
    thread::spawn(|| {
        let mut reader = system::Reader::default();
        let mut before = None;
        let (mut names, mut drawn) = (HashMap::new(), HashSet::new());
        while *FOLLOWED.lock().unwrap() {
            match reader.read() {
                Ok(now) => {
                    if let Some(before) = before.replace(now.clone()) {
                        let mut all = tasks(&before, &now);
                        for task in &mut all {
                            let name = names.entry(task.key.clone()).or_insert_with(|| name(task));
                            task.name.clone_from(name);
                        }
                        let programs: Vec<_> = all.iter().filter_map(|t| t.program.clone()).collect();
                        let load = load(&before, &now);
                        let memory = (now.memory.saturating_sub(now.memory_free), now.memory);
                        run_on_main_thread(move || show(all, load, memory));
                        for program in programs {
                            if drawn.insert(program.clone()) {
                                draw(program);
                            }
                        }
                    }
                }
                Err(why) => eprintln!("AzOS: the processes cannot be read: {why}"),
            }
            // The first numbers need two readings.
            thread::sleep(if drawn.is_empty() {
                Duration::from_millis(400)
            } else {
                EVERY
            });
            run_on_main_thread(|| {
                // The sample data has windows without a handle.
                if cfg!(windows) && veka::window_handle(WINDOW).is_none() {
                    *FOLLOWED.lock().unwrap() = false;
                }
            });
        }
    });
}

/// What the program calls itself, or else its file.
fn name(task: &Task) -> String {
    let file = task.name.trim_end_matches(".exe").trim_end_matches(".EXE");
    if file.eq_ignore_ascii_case("azos") {
        return "AzOS".into();
    }
    let title = task.program.as_deref().and_then(system::program_title);
    title.unwrap_or_else(|| file.to_string())
}

fn draw(program: String) {
    if let Some(picture) = system::file_picture(&PathBuf::from(&program)) {
        run_on_main_thread(move || {
            if let Some(picture) = image(picture) {
                state().update(|t| t.pictures.insert(program, picture));
            }
        });
    }
}

fn show(all: Vec<Task>, load: Load, memory: (u64, u64)) {
    state().update(|t| {
        if !all.iter().any(|task| Some(key(task)) == t.chosen) {
            t.chosen = None;
        }
        t.all = Some(Rc::new(all));
        t.memory = memory;
        t.loads.push_back(load);
        if t.loads.len() > KEPT {
            t.loads.pop_front();
        }
    });
}

/// What `system` says once it ended the processes.
pub fn ended(result: Result<(), String>) {
    state().update(|t| t.refused = result.err());
}

fn key(task: &Task) -> Key {
    Key::from(task.key.as_str())
}

impl Tasks {
    fn shown(&self) -> Vec<Task> {
        let typed = self.typed.trim().to_lowercase();
        let found = |t: &&Task| t.name.to_lowercase().contains(&typed) || t.key.contains(&typed);
        self.all
            .iter()
            .flat_map(|all| all.iter())
            .filter(found)
            .cloned()
            .collect()
    }

    fn chosen(&self) -> Option<Task> {
        let chosen = self.chosen.as_ref()?;
        self.shown().into_iter().find(|t| key(t) == *chosen)
    }

    /// The one that the user may end: AzOS quits from its power menu.
    fn to_end(&self) -> Option<Task> {
        let ours = std::env::current_exe().ok();
        self.chosen()
            .filter(|t| t.program.is_none() || t.program.as_ref().map(PathBuf::from) != ours)
    }
}

fn ask_end(tasks: &Shared<Tasks>) {
    if let Some(task) = tasks.with(Tasks::to_end) {
        tasks.update(|t| {
            t.refused = None;
            t.ending = Some(task);
        });
    }
}

// The window

fn window_view(tasks: Shared<Tasks>) -> Element {
    component(move || {
        let (ending, refused, can_end, typed) = tasks.with(|t| {
            (
                t.ending.clone(),
                t.refused.clone(),
                t.to_end().is_some(),
                t.typed.clone(),
            )
        });
        let writes = tasks.clone();
        let search = Bind::new(
            move || typed.clone(),
            move |typed| writes.update(|t| t.typed = typed),
        );
        let asks = tasks.clone();
        let end = ButtonWith(
            Label("End", "xmark.circle").label_style(LabelStyle::TitleAndIcon),
            move || ask_end(&asks),
        )
        .disabled(!can_end)
        .help("End what is chosen");
        let mut parts = vec![loads(&tasks)];
        parts.extend(refused.map(|why| {
            note(
                "exclamationmark.triangle",
                &format!("This did not end, or not all of it. {why}"),
            )
        }));
        parts.push(content(&tasks).frame_flex(fill(), fill()));

        let asked = ending.is_some();
        let (title, processes) = ending.map_or_else(Default::default, |t| {
            (format!("End “{}”?", t.name), t.processes.clone())
        });
        let leaves = tasks.clone();
        stack(Axis::Vertical, Spacing::Medium, parts)
            .padding(Spacing::Medium)
            .toolbar(vec![end])
            .searchable(search, SearchFieldPlacement::Toolbar, "Search")
            .alert(
                title,
                Bind::new(
                    move || asked,
                    move |on: bool| {
                        if !on {
                            leaves.update(|t| t.ending = None);
                        }
                    },
                ),
                vec![
                    AlertAction::cancel("Cancel"),
                    AlertAction::destructive("End", move || system::end_processes(processes.clone())),
                ],
                Some("What it has not saved is lost."),
            )
            .background(Token::WindowBackground)
            .theme(theme::theme())
    })
}

/// What the whole computer does, with the last minute and a half.
fn loads(tasks: &Shared<Tasks>) -> Element {
    let (loads, (used, all)) = tasks.with(|t| (t.loads.clone(), t.memory));
    let now = loads.back().copied().unwrap_or_default();
    // From the right, as the time goes.
    let curve = |value: fn(&Load) -> f32| {
        let mut values = vec![f32::NAN; KEPT - loads.len()];
        values.extend(loads.iter().map(value));
        values
    };
    let tile = |name: &str, value: String, more: String, chart: Element| {
        VStack![alignment: Alignment::Leading, spacing: Spacing::Small;
            HStack![quiet(name), Spacer(), quiet(more)],
            Text(value).font(Font::Title2).font_weight(Weight::SemiBold).line_limit(1),
            chart.frame_height(56).accessibility_hidden(true),
        ]
        .padding(Spacing::Medium)
        .frame_flex(fill().min(0.0).ideal(0.0), Flex::new())
        .background_shape(
            Token::Foreground.opacity(0.05),
            Shape::RoundedRectangle(CornerRadii::all(14.0)),
        )
    };
    let percents = |value, color: Token| {
        Chart(curve(value))
            .color(color)
            .y_range(0.0, 100.0)
            .grid(0)
            .labels(false)
            .area(true)
            .hover_tooltip(false)
            .into_element()
    };
    let network = Chart(curve(|l| l.received as f32))
        .color(Token::Purple)
        .series(curve(|l| l.sent as f32), Token::Orange)
        .grid(0)
        .labels(false)
        .area(true)
        .hover_tooltip(false)
        .into_element();
    HStack![spacing: Spacing::Medium;
        tile("Processor", share(now.processor), String::new(), percents(|l| l.processor, Token::Blue)),
        tile("Memory", bytes(used), format!("of {}", bytes(all)), percents(|l| l.memory, Token::Green)),
        tile("Network", speed(now.received), format!("Sent: {}", speed(now.sent)), network),
    ]
    .into_element()
}

fn content(tasks: &Shared<Tasks>) -> Element {
    if tasks.with(|t| t.all.is_none()) {
        return ProgressView().frame_flex(fill(), fill());
    }
    let (shown, typed) = tasks.with(|t| (t.shown(), t.typed.clone()));
    if shown.is_empty() {
        return ContentUnavailableView::search(typed).into_element();
    }
    let keys = tasks.clone();
    table(tasks, shown)
        .context_menu(menu(tasks))
        .on_any_key_press(move |press| {
            if press.key == Press::Delete && press.modifiers.is_empty() {
                ask_end(&keys);
                KeyPressResult::Handled
            } else {
                KeyPressResult::Ignored
            }
        })
}

fn menu(tasks: &Shared<Tasks>) -> Vec<Element> {
    let (chosen, can_end) = tasks.with(|t| (t.chosen(), t.to_end().is_some()));
    let program = chosen.and_then(|t| t.program).map(PathBuf::from);
    let (asks, none) = (tasks.clone(), program.is_none());
    vec![
        Button("Show its file", move || {
            if let Some(program) = &program {
                files::reveal(program.clone());
            }
        })
        .disabled(none),
        Divider(),
        Button("End…", move || ask_end(&asks))
            .role(ButtonRole::Destructive)
            .disabled(!can_end),
    ]
}

fn table(tasks: &Shared<Tasks>, shown: Vec<Task>) -> Element {
    let (chosen, sort) = tasks.with(|t| (t.chosen.clone(), t.sort));
    let (chooses, sorts) = (tasks.clone(), tasks.clone());
    let selection = ListSelection::Single {
        get: Rc::new(move || chosen.clone()),
        set: Rc::new(move |key| chooses.update(|t| t.chosen = key)),
    };
    let sort = Bind::new(move || sort, move |sort| sorts.update(|t| t.sort = sort));
    let pictures = tasks.clone();
    Table(
        shown,
        key,
        vec![
            TableColumn("Name", move |task: &Task| {
                let of = task.program.as_ref();
                let picture = match pictures.with(|t| of.and_then(|p| t.pictures.get(p)).cloned()) {
                    Some(picture) => Image(picture).resizable().scaled_to_fit(),
                    None => SystemImage("gearshape").foreground(Token::Foreground.secondary()),
                };
                let mut words = vec![
                    picture.frame(20, 20).accessibility_hidden(true),
                    Text(task.name.clone()).line_limit(1),
                ];
                if task.processes.len() > 1 {
                    words.push(quiet(task.processes.len().to_string()));
                }
                stack(Axis::Horizontal, Spacing::Small, words)
            })
            .width_range(180.0, 360.0, 1000.0)
            .weight(3.0)
            .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            TableColumn("Processor", |task: &Task| {
                Text(share(task.processor)).line_limit(1)
            })
            .width_range(70.0, 110.0, 200.0)
            .sort_by(|a, b| a.processor.total_cmp(&b.processor)),
            TableColumn("Memory", |task: &Task| Text(bytes(task.memory)).line_limit(1))
                .width_range(70.0, 110.0, 200.0)
                .sort_by(|a, b| a.memory.cmp(&b.memory)),
        ],
    )
    .selection(selection)
    .sort_order(sort)
    .alternating_rows(false)
    .into_element()
}
