//! A picture of the book in a window of its own, to see it without leaving the
//! chapter that shows it.

use eframe::egui::{Context, Id, Image, Rect, Sense, Window, vec2};
use studio_book::{Kind, format, path};

use crate::Studio;
use crate::format::link;
use crate::open::Open;
use crate::pages::Link;
use crate::picture::Shown;

/// The picture in the window, if it is open.
#[derive(Default)]
pub struct Viewer(Option<Viewed>);

struct Viewed {
    path: String,
    /// The book as it was when the picture was read.
    revision: u64,
    shown: Option<Shown>,
}

/// The picture that the tag the cursor is in shows, if the book has it.
pub fn image_here(open: &mut Open) -> Option<String> {
    let from = open.active_path()?.to_string();
    let editor = open.editor()?;
    let pointer = format::pointer(editor.text(), editor.cursor().head)?;
    let format::Pointer::Link(address) = pointer else { return None };
    let Link::File(file, _) = link(&from, &address) else { return None };
    let is_picture = matches!(open.book.kind(&file), Kind::Image | Kind::Drawing);
    (is_picture && open.book.contains(&file)).then_some(file)
}

impl Studio {
    pub(crate) fn view_image(&mut self, path: &str) {
        self.viewer.0 = Some(Viewed { path: path.into(), revision: u64::MAX, shown: None });
    }

    /// Shows the picture at the cursor, or opens it in a tab.
    pub(crate) fn view_image_here(&mut self, ctx: &Context, in_tab: bool) {
        let Some(open) = &mut self.open else { return };
        match image_here(open) {
            Some(path) if in_tab => open.show_file(ctx, &path),
            Some(path) => self.view_image(&path),
            None => self.say("The cursor is not in the tag of an image of the book."),
        }
    }

    pub(crate) fn show_viewer(&mut self, ctx: &Context) {
        let Some(viewed) = &mut self.viewer.0 else { return };
        let Some(book) = self.open.as_ref().map(|open| &open.book) else {
            self.viewer.0 = None;
            return;
        };
        if viewed.revision != book.revision() {
            viewed.revision = book.revision();
            viewed.shown = Shown::new(ctx, book, &viewed.path);
        }
        let mut is_open = true;
        let title = format!("{} — {}", self.words.get("View Image"), path::name(&viewed.path));
        let window = Window::new(title).id(Id::unique("viewer")).open(&mut is_open);
        let size = ctx.content_rect().size() * 0.5;
        window.default_size(size).show(ctx, |ui| match &viewed.shown {
            Some(Shown { texture, size: [width, height], .. }) => {
                if book.kind(&viewed.path) == Kind::Image {
                    ui.weak(format!("{width} × {height}"));
                }
                let room = ui.available_size().max(vec2(80.0, 80.0));
                let own = vec2(*width as f32, *height as f32);
                let scale = (room / own).min_elem().min(1.0);
                let image = Image::new(texture).alt_text(&viewed.path);
                // The window is as large as the user made it, not the picture.
                let (place, _) = ui.allocate_exact_size(room, Sense::hover());
                ui.put(Rect::from_center_size(place.center(), own * scale), image);
            }
            None => {
                ui.label(self.words.get("The image cannot be read."));
            }
        });
        if !is_open {
            self.viewer.0 = None;
        }
    }
}
