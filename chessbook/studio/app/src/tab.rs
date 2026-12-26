//! One open file of the book.

use eframe::egui::{Align, ColorImage, Context, Image, Layout, TextureHandle, TextureOptions, Ui};
use studio_book::{Book, Kind};

use crate::lang::Words;

pub struct Tab {
    pub path: String,
    content: Content,
}

enum Content {
    /// Shown by the editor the book keeps for it.
    Source,
    Picture(TextureHandle),
    Nothing,
}

impl Tab {
    pub fn new(ctx: &Context, book: &Book, path: &str) -> Tab {
        let picture = (book.kind(path) == Kind::Image)
            .then(|| image::load_from_memory(&book.bytes(path)?).ok())
            .flatten();
        let content = if let Some(picture) = picture {
            let limit = ctx.input(|input| input.max_texture_side) as u32;
            let picture = if picture.width().max(picture.height()) > limit {
                picture.thumbnail(limit, limit)
            } else {
                picture
            };
            let pixels = picture.to_rgba8();
            let size = [pixels.width() as usize, pixels.height() as usize];
            let pixels = ColorImage::from_rgba_unmultiplied(size, &pixels);
            Content::Picture(ctx.load_texture(path, pixels, TextureOptions::LINEAR))
        } else if book.text(path).is_some() {
            Content::Source
        } else {
            Content::Nothing
        };
        Tab { path: path.to_string(), content }
    }

    pub fn is_source(&self) -> bool {
        matches!(self.content, Content::Source)
    }

    /// Shows what is not source.
    pub fn show(&self, ui: &mut Ui, words: &Words) {
        if let Content::Picture(texture) = &self.content {
            let [width, height] = texture.resolution();
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.weak(format!("{width} × {height}"));
                ui.add(Image::new(texture).alt_text(&self.path).shrink_to_fit());
            });
        } else {
            ui.centered_and_justified(|ui| {
                ui.weak(words.get("This file has no text or image to show."))
            });
        }
    }
}
