//! The Paint app: draws on a white page or on a picture.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use azos_core::apps::{Icon, PAINT};
use azos_core::files::name_of;
use azos_core::paint::{self, Color as Ink, History, Point as Dot, Step, Tool};
use veka::foundation::{Cursor, Key as Press, Modifiers};
use veka::graphics::{LineCap, LineJoin, Path as Drawn, StrokeStyle};
use veka::prelude::*;
use veka::ui::views::{DragGesture, GeometryReader, KeyPressResult, stack};
use veka::ui::{ContentType, run_on_main_thread};

use crate::desktop::{Desktop, image};
use crate::files::round;
use crate::settings::{note, quiet, symbol};
use crate::views::fill;
use crate::{system, theme};

/// The name of its window.
pub const WINDOW: &str = "paint";

/// A new page, in pixels.
const PAGE: (u32, u32) = (1280, 800);
const AROUND: f32 = 16.0;
/// How long after the last change it is kept for the next start.
const PAUSE: Duration = Duration::from_millis(800);

const TOOLS: [(Tool, &str, &str); 7] = [
    (Tool::Brush, "paintbrush", "Brush"),
    (Tool::Eraser, "eraser", "Eraser"),
    (Tool::Line, "pencil.line", "Line"),
    (Tool::Rectangle, "rectangle", "Rectangle"),
    (Tool::Ellipse, "oval", "Ellipse"),
    (Tool::Fill, "drop", "Fill"),
    (Tool::Pick, "eyedropper", "Take a color"),
];
const WHITE: Ink = [0xFF; 3];
const INKS: [(Ink, &str); 8] = [
    ([0x1A, 0x1A, 0x1A], "Black"),
    (WHITE, "White"),
    ([0xE5, 0x39, 0x35], "Red"),
    ([0xFB, 0x8C, 0x00], "Orange"),
    ([0xFD, 0xD8, 0x35], "Yellow"),
    ([0x43, 0xA0, 0x47], "Green"),
    ([0x1E, 0x88, 0xE5], "Blue"),
    ([0x8E, 0x24, 0xAA], "Purple"),
];

struct Paint {
    history: History,
    /// The picture of now, ready to draw.
    image: Option<ImageData>,
    saved: Option<Arc<Icon>>,
    tool: Tool,
    ink: Ink,
    width: f64,
    opening: bool,
    naming: bool,
    refused: Option<String>,
}

thread_local! {
    static STATE: RefCell<Option<Shared<Paint>>> = const { RefCell::new(None) };
    /// The changes so far: the last one of a run is kept.
    static CHANGES: Cell<u64> = const { Cell::new(0) };
}

fn state() -> Shared<Paint> {
    STATE.with_borrow_mut(|s| {
        s.get_or_insert_with(|| {
            let page = last().unwrap_or_else(|| paint::blank(PAGE.0, PAGE.1));
            let step = Step {
                picture: Arc::new(page),
                file: None,
            };
            Shared::new(Paint {
                image: shown(&step.picture),
                saved: Some(step.picture.clone()),
                history: History::new(step),
                tool: Tool::Brush,
                ink: INKS[0].0,
                width: 6.0,
                opening: false,
                naming: false,
                refused: None,
            })
        })
        .clone()
    })
}

fn shown(picture: &Icon) -> Option<ImageData> {
    image(picture.clone())
}

// What stays for the next start

fn kept_in() -> Option<PathBuf> {
    Some(veka::ui::app_data_dir()?.join("paint.png"))
}

fn last() -> Option<Icon> {
    let (picture, _) = system::read_picture(&kept_in()?).ok()?;
    Some(paint::on_white(picture))
}

/// Keeps the drawing once the user pauses.
fn changed() {
    let mine = CHANGES.get() + 1;
    CHANGES.set(mine);
    thread::spawn(move || {
        thread::sleep(PAUSE);
        run_on_main_thread(move || {
            if CHANGES.get() == mine {
                let picture = state().with(|p| p.history.now().picture.clone());
                // Only this thread knows the folder.
                let Some(file) = kept_in() else {
                    return;
                };
                thread::spawn(move || {
                    if let Err(why) = system::png(&picture).and_then(|png| write(&file, &png)) {
                        eprintln!("AzOS: the drawing is not kept: {why}");
                    }
                });
            }
        });
    });
}

/// Writes beside it first: a power cut leaves the one before.
fn write(file: &Path, bytes: &[u8]) -> Result<(), String> {
    let beside = file.with_extension("png.new");
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|e| system::why(&e))?;
    }
    std::fs::write(&beside, bytes)
        .and_then(|()| std::fs::rename(&beside, file))
        .map_err(|e| system::why(&e))
}

/// Declares its window, which opens when it is asked for.
pub fn declare(app: App) -> App {
    let window = Window::new("Paint")
        .size(Size::new(1040.0, 740.0))
        .min_size(Size::new(900.0, 480.0));
    app.window_group(WINDOW, window, || window_view(state()))
}

/// Its icon in the Dock.
pub fn start(desktop: &Shared<Desktop>) {
    let drawn = ImageRenderer::new(symbol("paintpalette", 0x12A594, 64.0))
        .is_opaque(false)
        .scale(2.0)
        .rgba();
    match drawn {
        Ok((width, height, rgba)) => desktop.update(|d| {
            d.add_icon(PAINT.into(), Icon { width, height, rgba });
        }),
        Err(e) => eprintln!("AzOS: no icon for Paint: {e}"),
    }
}

pub fn open() {
    open_window(WINDOW);
}

/// On this picture.
pub fn open_on(path: &Path) {
    let path = path.to_path_buf();
    thread::spawn(move || {
        let read = system::read_picture(&path);
        run_on_main_thread(move || match read {
            Ok((picture, size)) => {
                // Only a PNG read whole is written again in its file: nothing is lost there.
                let whole = (picture.width, picture.height) == size;
                let png = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
                let picture = Arc::new(paint::on_white(picture));
                let paint = state();
                paint.update(|p| p.saved = Some(picture.clone()));
                push(
                    &paint,
                    Step {
                        picture,
                        file: (whole && png).then_some(path),
                    },
                );
            }
            Err(why) => {
                state().update(|p| {
                    p.refused = Some(format!("“{}” does not open. {why}", name_of(&path)));
                });
            }
        });
    });
    open_window(WINDOW);
}

// What the user does

fn push(paint: &Shared<Paint>, step: Step) {
    paint.update(|p| {
        p.image = shown(&step.picture);
        p.history.push(step);
        p.refused = None;
    });
    changed();
}

fn travel(paint: &Shared<Paint>, by: fn(&mut History)) {
    paint.update(|p| {
        by(&mut p.history);
        p.image = shown(&p.history.now().picture);
    });
    changed();
}

fn new(paint: &Shared<Paint>) {
    let step = Step {
        picture: Arc::new(paint::blank(PAGE.0, PAGE.1)),
        file: None,
    };
    paint.update(|p| p.saved = Some(step.picture.clone()));
    push(paint, step);
}

/// The pointer went there, in pixels of the picture, and was let go.
fn done(paint: &Shared<Paint>, went: &[Dot]) {
    let Some(&at) = went.last() else {
        return;
    };
    let (now, tool, ink, width) = paint.with(|p| (p.history.now().clone(), p.tool, p.ink, p.width));
    let ink = if tool == Tool::Eraser { WHITE } else { ink };
    if tool == Tool::Pick {
        if let Some(taken) = paint::color_at(&now.picture, at) {
            paint.update(|p| {
                p.ink = taken;
                p.tool = Tool::Brush;
            });
        }
        return;
    }
    let mut picture = Icon::clone(&now.picture);
    if tool == Tool::Fill {
        if !paint::fill(&mut picture, at, ink) {
            return;
        }
    } else {
        paint::draw(&mut picture, &tool.line(went), width as f32, ink);
    }
    push(
        paint,
        Step {
            picture: Arc::new(picture),
            file: now.file,
        },
    );
}

fn save(paint: &Shared<Paint>) {
    let Step { picture, file } = paint.with(|p| p.history.now().clone());
    let Some(file) = file else {
        paint.update(|p| p.naming = true);
        return;
    };
    thread::spawn(move || {
        let done = system::png(&picture).and_then(|png| write(&file, &png));
        run_on_main_thread(move || {
            state().update(|p| match done {
                Ok(()) => {
                    p.saved = Some(picture);
                    p.refused = None;
                }
                Err(why) => p.refused = Some(format!("The picture is not saved. {why}")),
            });
        });
    });
}

fn copy(paint: &Shared<Paint>) {
    let picture = paint.with(|p| p.history.now().picture.clone());
    // Only this thread knows its window.
    let owner = system::owner(WINDOW);
    thread::spawn(move || {
        if let Err(why) = system::copy_picture(&picture, owner) {
            run_on_main_thread(move || {
                state().update(|p| p.refused = Some(format!("The picture is not copied. {why}")));
            });
        }
    });
}

// The window

fn color([r, g, b]: Ink) -> Color {
    Color::hex(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))
}

fn window_view(paint: Shared<Paint>) -> Element {
    component(move || {
        let (undo, redo, refused) =
            paint.with(|p| (p.history.can_undo(), p.history.can_redo(), p.refused.clone()));
        let act = |action: fn(&Shared<Paint>)| {
            let paint = paint.clone();
            move || action(&paint)
        };
        let tools = vec![
            round("plus", "New", true, act(new)),
            round("folder", "Open", true, act(|p| p.update(|p| p.opening = true))),
            round("square.and.arrow.down", "Save", true, act(save)),
            round("doc.on.doc", "Copy", true, act(copy)),
            round(
                "arrow.uturn.backward",
                "Undo",
                undo,
                act(|p| travel(p, History::undo)),
            ),
            round(
                "arrow.uturn.forward",
                "Redo",
                redo,
                act(|p| travel(p, History::redo)),
            ),
        ];
        let mut parts = vec![choices(&paint)];
        parts.extend(refused.map(|why| note("exclamationmark.triangle", &why).padding(Spacing::Small)));
        let drawn = paint.clone();
        parts.push(
            GeometryReader(move |proxy| page(&drawn, proxy.size()))
                .frame_flex(fill(), fill())
                .clipped(),
        );
        parts.push(footer(&paint));
        let view = stack(Axis::Vertical, 0, parts).toolbar(tools);
        let keys = paint.clone();
        dialogs(&paint, view)
            .focusable()
            .on_any_key_press(move |press| {
                let Press::Character(key) = press.key else {
                    return KeyPressResult::Ignored;
                };
                let again = press.modifiers == Modifiers::CONTROL | Modifiers::SHIFT;
                match (key.to_ascii_lowercase(), press.modifiers == Modifiers::CONTROL) {
                    ('z', true) => travel(&keys, History::undo),
                    ('y', true) => travel(&keys, History::redo),
                    ('z', false) if again => travel(&keys, History::redo),
                    ('n', true) => new(&keys),
                    ('o', true) => keys.update(|p| p.opening = true),
                    ('s', true) => save(&keys),
                    ('c', true) => copy(&keys),
                    _ => return KeyPressResult::Ignored,
                }
                KeyPressResult::Handled
            })
            .background(Token::WindowBackground)
            .theme(theme::theme())
    })
}

/// The tools, the colors and the width.
fn choices(paint: &Shared<Paint>) -> Element {
    let (tool, ink, width) = paint.with(|p| (p.tool, p.ink, p.width));
    let tools = TOOLS.map(|(of, symbol, name)| {
        let paint = paint.clone();
        let button = round(symbol, name, true, move || paint.update(|p| p.tool = of));
        if of == tool {
            button.button_style(ButtonStyle::Prominent)
        } else {
            button
        }
    });
    let inks = INKS.map(|(of, name)| {
        let paint = paint.clone();
        let edge = if of == ink {
            (Token::Tint.into(), 3.0)
        } else {
            (Token::Foreground.opacity(0.25), 1.0)
        };
        let dot = ZStack![
            Circle().fill(color(of)),
            Circle().fill(Color::Clear).stroke(edge.0, edge.1),
        ]
        .frame(22, 22);
        ButtonWith(dot, move || {
            paint.update(|p| {
                p.ink = of;
                // The eraser has no color.
                if matches!(p.tool, Tool::Eraser | Tool::Pick) {
                    p.tool = Tool::Brush;
                }
            });
        })
        .button_style(ButtonStyle::Plain)
        .accessibility_label(name)
        .help(name)
    });
    let (any, wide) = (paint.clone(), paint.clone());
    let chosen = Bind::new(
        move || color(ink),
        move |c: Color| {
            let part = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            any.update(|p| p.ink = [part(c.r), part(c.g), part(c.b)]);
        },
    );
    let width = Bind::new(move || width, move |to: f64| wide.update(|p| p.width = to));
    HStack![spacing: Spacing::Large;
        stack(Axis::Horizontal, Spacing::Xs, tools.into()),
        stack(Axis::Horizontal, 0, inks.into()),
        ColorPicker("", chosen).supports_opacity(false).into_element().accessibility_label("Another color"),
        Spacer(),
        Slider(width, 1.0..=60.0).accessibility_label("Width").help("Width").frame_width(120),
    ]
    .padding_hv(Spacing::Medium, Spacing::Small)
}

/// The picture, whole in the room there is, never larger than itself.
fn page(paint: &Shared<Paint>, room: Size) -> Element {
    let paint = paint.clone();
    component(move || {
        // Where the pointer went since it was pressed, in pixels of the picture.
        let went = State::new(Rc::new(Vec::<Dot>::new()));
        let (image, (w, h)) = paint.with(|p| {
            let picture = &p.history.now().picture;
            (p.image.clone(), (picture.width as f32, picture.height as f32))
        });
        let Some(image) = image else {
            return Spacer();
        };
        let fits = |room: f32, side: f32| (room - 2.0 * AROUND).max(1.0) / side;
        let scale = fits(room.width, w).min(fits(room.height, h)).min(1.0);
        let size = Size::new(w * scale, h * scale);
        let dot = move |at: veka::foundation::Point| (at.x / scale, at.y / scale);
        let over = {
            let paint = paint.clone();
            component(move || {
                let (tool, ink, width) = paint.with(|p| (p.tool, p.ink, p.width as f32));
                let mut line = tool.line(&went.get());
                if let [only] = line[..] {
                    // A line without a length has no ends to draw.
                    line.push((only.0 + 0.01, only.1));
                }
                let ink = color(if tool == Tool::Eraser { WHITE } else { ink });
                Canvas(move |canvas, _| {
                    if line.is_empty() {
                        return;
                    }
                    let points: Vec<_> = line
                        .iter()
                        .map(|p| veka::foundation::Point::new(p.0 * scale, p.1 * scale))
                        .collect();
                    let style = StrokeStyle {
                        cap: LineCap::Round,
                        join: LineJoin::Round,
                        ..StrokeStyle::new(width * scale)
                    };
                    canvas.stroke_with(Drawn::polyline(&points), ink, style);
                })
            })
        };
        let let_go = paint.clone();
        ZStack![
            Image(image).resizable().frame(size.width, size.height),
            over.frame(size.width, size.height)
                .clipped()
                .allows_hit_testing(false),
        ]
        .frame(size.width, size.height)
        .content_shape(Shape::Rectangle)
        .gesture(
            DragGesture::new()
                .minimum_distance(0.0)
                .on_changed(move |drag| {
                    let mut line = Rc::unwrap_or_clone(went.get());
                    if line.is_empty() {
                        line.push(dot(drag.start_location));
                    }
                    let at = dot(drag.location);
                    if line.last() != Some(&at) {
                        line.push(at);
                    }
                    went.set(Rc::new(line));
                })
                .on_ended(move |drag| {
                    let mut line = Rc::unwrap_or_clone(went.get());
                    line.push(dot(drag.location));
                    went.set(Rc::default());
                    done(&let_go, &line);
                }),
        )
        .cursor(Cursor::Crosshair)
        .accessibility_label("Page")
        .frame(room.width, room.height)
    })
}

fn footer(paint: &Shared<Paint>) -> Element {
    let (name, size, width) = paint.with(|p| {
        let Step { picture, file } = p.history.now();
        let name = file.as_deref().map_or("Not in a file yet".into(), name_of);
        let changed = !p.saved.as_ref().is_some_and(|s| Arc::ptr_eq(s, picture));
        let dot = if changed { " •" } else { "" };
        (
            format!("{name}{dot}"),
            format!("{} × {}", picture.width, picture.height),
            format!("Width {:.0}", p.width),
        )
    });
    HStack![spacing: Spacing::Large; quiet(name).line_limit(1), quiet(size), Spacer(), quiet(width)]
        .padding_hv(Spacing::Large, Spacing::Small)
        .frame_flex(fill(), Flex::new())
}

/// The dialogs of Windows that choose a file.
fn dialogs(paint: &Shared<Paint>, view: Element) -> Element {
    let (opening, naming) = paint.with(|p| (p.opening, p.naming));
    let picture = paint.with(|p| p.history.now().picture.clone());
    let (opens, names, named) = (paint.clone(), paint.clone(), paint.clone());
    let written = picture.clone();
    let kinds = ["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff", "heic"];
    view.file_importer(
        Bind::new(move || opening, move |on| opens.update(|p| p.opening = on)),
        vec![ContentType::new("Pictures", &kinds)],
        false,
        |paths| {
            if let Some(path) = paths.ok().and_then(|p| p.into_iter().next()) {
                open_on(&path);
            }
        },
    )
    .file_exporter_bytes(
        Bind::new(move || naming, move |on| names.update(|p| p.naming = on)),
        move || system::png(&written),
        ContentType::new("PNG", &["png"]),
        "Drawing.png",
        move |saved| {
            named.update(|p| match saved {
                Ok(path) => {
                    p.history.saved_in(path);
                    p.saved = Some(picture.clone());
                    p.refused = None;
                }
                Err(why) => p.refused = Some(format!("The picture is not saved. {why}")),
            });
        },
    )
}
