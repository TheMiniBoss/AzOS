//! The Photos app: the pictures of a folder, and one of them in large.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;

use azos_core::apps::{Icon, PHOTOS};
use azos_core::files::{Entry, Job, in_order, name_of, size};
use azos_core::photos::{Framing, Place, is_picture};
use veka::foundation::{Key as Press, Modifiers, Point};
use veka::prelude::*;
use veka::ui::run_on_main_thread;
use veka::ui::views::{
    ContentUnavailableView, DragGesture, GeometryReader, KeyPressResult, MagnifyGesture, SpatialTapGesture,
    stack,
};

use crate::desktop::{Desktop, image};
use crate::files::round;
use crate::settings::{note, quiet, symbol};
use crate::views::fill;
use crate::{files, paint, pictures, system, theme};

/// The name of its window.
pub const WINDOW: &str = "photos";

/// A picture ready to draw, and its own size in pixels.
type Ready = Result<(ImageData, (u32, u32)), String>;

#[derive(Default)]
struct Photos {
    folder: Option<PathBuf>,
    /// The pictures of the folder; `None` until it is read.
    all: Option<Result<Rc<Vec<Entry>>, String>>,
    /// The one in large, or else all of them.
    open: Option<PathBuf>,
    /// The one before stays until the next one is ready.
    ready: Option<Ready>,
    framing: Framing,
    /// Where a drag or a pinch started.
    from: Option<Framing>,
    refused: Option<String>,
}

thread_local! {
    static STATE: RefCell<Option<Shared<Photos>>> = const { RefCell::new(None) };
}

fn state() -> Shared<Photos> {
    STATE.with_borrow_mut(|s| s.get_or_insert_with(|| Shared::new(Photos::default())).clone())
}

/// Declares its window, which opens when it is asked for.
pub fn declare(app: App) -> App {
    let window = Window::new("Photos")
        .size(Size::new(1000.0, 700.0))
        .min_size(Size::new(560.0, 400.0));
    app.window_group(WINDOW, window, || {
        window_view(state()).on_appear(appeared).on_close_request(|| {
            // A large picture takes much memory.
            close(&state());
            dismiss_window();
        })
    })
}

/// Its icon in the Dock.
pub fn start(desktop: &Shared<Desktop>) {
    let drawn = ImageRenderer::new(symbol("photo", 0xF2762E, 64.0))
        .is_opaque(false)
        .scale(2.0)
        .rgba();
    match drawn {
        Ok((width, height, rgba)) => desktop.update(|d| {
            d.add_icon(PHOTOS.into(), Icon { width, height, rgba });
        }),
        Err(e) => eprintln!("AzOS: no icon for the photos: {e}"),
    }
}

/// On the pictures of the user.
pub fn open() {
    open_window(WINDOW);
}

/// On this one, among those of its folder.
pub fn open_on(path: &Path) {
    let photos = state();
    look(&photos, path);
    photos.update(|p| {
        p.folder = path.parent().map(Path::to_path_buf);
        p.all = None;
    });
    read(&photos);
    open_window(WINDOW);
}

fn appeared() {
    let photos = state();
    if photos.with(|p| p.folder.is_none()) {
        let [_, _, _, _, pictures, ..] = system::places();
        photos.update(|p| p.folder = pictures);
    }
    read(&photos);
}

/// Reads the folder, on another thread.
fn read(photos: &Shared<Photos>) {
    let Some(folder) = photos.with(|p| p.folder.clone()) else {
        return;
    };
    thread::spawn(move || {
        let all = system::read_folder(&folder).map(|mut all| {
            all.retain(|e| is_picture(e) && !e.hidden);
            all.sort_by(in_order);
            all
        });
        run_on_main_thread(move || {
            let photos = state();
            if photos.with(|p| p.folder.as_ref() == Some(&folder)) {
                photos.update(|p| p.all = Some(all.map(Rc::new)));
            }
        });
    });
}

/// Shows one in large.
fn look(photos: &Shared<Photos>, path: &Path) {
    photos.update(|p| {
        p.open = Some(path.to_path_buf());
        p.refused = None;
    });
    let path = path.to_path_buf();
    thread::spawn(move || {
        let read = system::read_picture(&path);
        run_on_main_thread(move || {
            let photos = state();
            // The user may be at another one by now.
            if photos.with(|p| p.open.as_ref() != Some(&path)) {
                return;
            }
            let ready = read.and_then(|(picture, size)| {
                let picture = image(picture).ok_or("The picture is empty.")?;
                Ok((picture, size))
            });
            photos.update(|p| {
                p.ready = Some(ready);
                p.framing = Framing::default();
                p.from = None;
            });
        });
    });
}

fn close(photos: &Shared<Photos>) {
    photos.update(|p| {
        p.open = None;
        p.ready = None;
        p.refused = None;
    });
}

impl Photos {
    fn all(&self) -> &[Entry] {
        match &self.all {
            Some(Ok(all)) => all,
            _ => &[],
        }
    }

    /// The place of the open one.
    fn at(&self) -> Option<usize> {
        let open = self.open.as_ref()?;
        self.all().iter().position(|e| e.path == *open)
    }

    fn beside(&self, step: isize) -> Option<PathBuf> {
        let at = self.at()?.checked_add_signed(step)?;
        Some(self.all().get(at)?.path.clone())
    }

    fn size(&self) -> Option<(u32, u32)> {
        Some(self.ready.as_ref()?.as_ref().ok()?.1)
    }

    fn place(&self, window: Size) -> Option<Place> {
        let (w, h) = self.size()?;
        let scale = screens().iter().find(|s| s.primary).map_or(1.0, |s| s.scale);
        Some(Place {
            picture: (w as f32, h as f32),
            window: (window.width, window.height),
            actual: 1.0 / scale,
        })
    }
}

fn step(photos: &Shared<Photos>, by: isize) {
    if let Some(beside) = photos.with(|p| p.beside(by)) {
        look(photos, &beside);
    }
}

fn recycle(photos: &Shared<Photos>) {
    if let Some(path) = photos.with(|p| p.open.clone()) {
        system::work(Job::Recycle(vec![path]), WINDOW, done);
    }
}

/// What `system` says once the open picture went to the bin, or not.
fn done(result: Result<(), String>) {
    let photos = state();
    if let Err(why) = result {
        photos.update(|p| p.refused = Some(why));
        return;
    }
    // The next one takes its place, or else the one before. The user may also have said no to Windows.
    let gone = photos.with(|p| p.open.as_ref().is_some_and(|path| !path.exists()));
    if gone {
        match photos.with(|p| p.beside(1).or_else(|| p.beside(-1))) {
            Some(next) => look(&photos, &next),
            None => close(&photos),
        }
    }
    read(&photos);
}

// The window

fn window_view(photos: Shared<Photos>) -> Element {
    component(move || {
        let open = photos.with(|p| p.open.is_some());
        let view = if open { one(&photos) } else { all(&photos) };
        view.background(Token::WindowBackground).theme(theme::theme())
    })
}

fn all(photos: &Shared<Photos>) -> Element {
    let (folder, all) = photos.with(|p| (p.folder.clone(), p.all.clone()));
    let content = match all {
        None => ProgressView().frame_flex(fill(), fill()),
        Some(Err(why)) => ContentUnavailableView::new("This folder does not open", "lock")
            .description(why)
            .into_element(),
        Some(Ok(all)) if all.is_empty() => ContentUnavailableView::new("No pictures here", "photo")
            .description("Open one from Files, and the others of its folder come with it.")
            .into_element(),
        Some(Ok(all)) => {
            let photos = photos.clone();
            let cells = ForEach(all.to_vec(), move |entry: &Entry| {
                let (photos, path) = (photos.clone(), entry.path.clone());
                ButtonWith(pictures::view(entry, 148.0), move || look(&photos, &path))
                    .button_style(ButtonStyle::Plain)
                    .accessibility_label(entry.name.clone())
                    .help(entry.name.clone())
                    .id(entry.name.clone())
            });
            let cells = LazyVGrid(vec![GridItem::adaptive(156.0)], cells).spacing(Spacing::Small);
            ScrollView![cells.into_element().padding(Spacing::Medium)]
        }
    };
    let shows = folder.clone();
    let name = folder.as_deref().map(name_of).unwrap_or_default();
    stack(
        Axis::Vertical,
        0,
        vec![
            Text(name)
                .font(Font::Title2)
                .font_weight(Weight::SemiBold)
                .padding(Spacing::Medium)
                .frame_flex(fill(), Flex::new())
                .frame_alignment(Alignment2D::LEADING),
            content.frame_flex(fill(), fill()),
        ],
    )
    .toolbar(vec![round(
        "folder",
        "Show in Files",
        folder.is_some(),
        move || {
            if let Some(folder) = &shows {
                files::open_on(folder.clone());
            }
        },
    )])
}

fn one(photos: &Shared<Photos>) -> Element {
    let (before, after, refused) =
        photos.with(|p| (p.beside(-1).is_some(), p.beside(1).is_some(), p.refused.clone()));
    let act = |action: fn(&Shared<Photos>)| {
        let photos = photos.clone();
        move || action(&photos)
    };
    let mut parts = Vec::new();
    parts.extend(refused.map(|why| {
        note(
            "exclamationmark.triangle",
            &format!("The picture is still there. {why}"),
        )
        .padding(Spacing::Small)
    }));
    let drawn = photos.clone();
    parts.push(
        GeometryReader(move |proxy| picture(&drawn, proxy.size()))
            .frame_flex(fill(), fill())
            .clipped()
            .context_menu(menu(photos)),
    );
    parts.push(footer(photos));
    let view = stack(Axis::Vertical, 0, parts).toolbar(vec![
        ToolbarItem(
            ToolbarItemPlacement::Navigation,
            round("square.grid.2x2", "All the pictures", true, act(close)),
        ),
        ToolbarItem(
            ToolbarItemPlacement::Navigation,
            round("chevron.left", "Previous", before, act(|p| step(p, -1))),
        ),
        ToolbarItem(
            ToolbarItemPlacement::Navigation,
            round("chevron.right", "Next", after, act(|p| step(p, 1))),
        ),
        round("trash", "Move to Recycle Bin", true, act(recycle)),
    ]);
    let photos = photos.clone();
    view.focusable().on_any_key_press(move |press| {
        if press.modifiers != Modifiers::NONE {
            return KeyPressResult::Ignored;
        }
        match press.key {
            Press::ArrowLeft => step(&photos, -1),
            Press::ArrowRight | Press::Character(' ') => step(&photos, 1),
            Press::Escape => close(&photos),
            Press::Delete => recycle(&photos),
            _ => return KeyPressResult::Ignored,
        }
        KeyPressResult::Handled
    })
}

/// The open picture in a window of this size, where the wheel, a pinch and a double click zoom, and a drag moves it.
fn picture(photos: &Shared<Photos>, window: Size) -> Element {
    let ready = photos.with(|p| p.ready.clone());
    let image = match ready {
        None => return ProgressView().frame_flex(fill(), fill()),
        Some(Err(why)) => {
            return ContentUnavailableView::new("This picture does not open", "photo")
                .description(why)
                .into_element();
        }
        Some(Ok((image, _))) => image,
    };
    let (place, framing) = photos.with(|p| (p.place(window), p.framing));
    let Some(place) = place else {
        return Spacer();
    };
    // The window may have changed since.
    let framing = framing.held(&place);
    let scale = framing.scale(&place);
    let (w, h) = (place.picture.0 * scale, place.picture.1 * scale);
    let drawn = Image(image)
        .resizable()
        .frame(w, h)
        .offset(framing.middle.0, framing.middle.1);
    let from_middle = move |at: Point| (at.x - window.width / 2.0, at.y - window.height / 2.0);
    let (wheel, click, drag, dropped) = (photos.clone(), photos.clone(), photos.clone(), photos.clone());
    let (pinch, lifted) = (photos.clone(), photos.clone());
    drawn
        .frame(window.width, window.height)
        .gesture(
            DragGesture::new()
                .minimum_distance(3.0)
                .on_changed(move |moved| {
                    drag.update(|p| {
                        let from = *p.from.get_or_insert(p.framing.held(&place));
                        p.framing = from.moved(&place, (moved.translation.x, moved.translation.y));
                    });
                })
                .on_ended(move |_| dropped.update(|p| p.from = None)),
        )
        .simultaneous_gesture(
            MagnifyGesture::new()
                .on_changed(move |pinched| {
                    pinch.update(|p| {
                        let from = *p.from.get_or_insert(p.framing.held(&place));
                        p.framing =
                            from.zoom(&place, pinched.magnification, from_middle(pinched.start_location));
                    });
                })
                .on_ended(move |_| lifted.update(|p| p.from = None)),
        )
        .simultaneous_gesture(SpatialTapGesture::new().count(2).on_ended(move |tap| {
            click.update(|p| p.framing = p.framing.held(&place).toggle(&place, from_middle(tap.location)));
        }))
        // Around the gestures, which would hide it.
        .on_scroll_wheel(move |turned| {
            let by = (-turned.delta.y / 300.0).exp();
            wheel.update(|p| {
                p.framing = p
                    .framing
                    .held(&place)
                    .zoom(&place, by, from_middle(turned.location))
            });
        })
}

fn footer(photos: &Shared<Photos>) -> Element {
    let words = photos.with(|p| {
        let name = p.open.as_deref().map(name_of).unwrap_or_default();
        let mut about = Vec::new();
        about.extend(p.size().map(|(w, h)| format!("{w} × {h}")));
        if let Some(entry) = p.at().map(|at| &p.all()[at]) {
            about.extend(entry.size.map(size));
            about.extend(entry.changed.map(|m| m.to_string()));
        }
        let place = p.at().map(|at| format!("{} of {}", at + 1, p.all().len()));
        (name, about.join("   "), place.unwrap_or_default())
    });
    let (name, about, place) = words;
    HStack![spacing: Spacing::Medium;
        Text(name).font(Font::Footnote).line_limit(1),
        quiet(about).line_limit(1),
        Spacer(),
        quiet(place),
    ]
    .padding_hv(Spacing::Large, Spacing::Small)
    .frame_flex(fill(), Flex::new())
}

fn menu(photos: &Shared<Photos>) -> Vec<Element> {
    let Some(path) = photos.with(|p| p.open.clone()) else {
        return Vec::new();
    };
    let (with, shown, drawn) = (path.clone(), path.clone(), path.clone());
    let (copied, bin) = (path, photos.clone());
    vec![
        Button("Open with…", move || system::open_file_with(with.clone())),
        Button("Draw on it", move || paint::open_on(&drawn)),
        Button("Show in Files", move || files::reveal(shown.clone())),
        Button("Copy", move || {
            system::copy_files(std::slice::from_ref(&copied), false, WINDOW);
        }),
        Divider(),
        Button("Move to Recycle Bin", move || recycle(&bin)).role(ButtonRole::Destructive),
    ]
}
