//! A picture of the book, small, beside the list it is chosen in.

use eframe::egui::{ColorImage, Context, Image, TextureHandle, TextureOptions, Ui, vec2};
use image::DynamicImage;
use studio_book::Book;

use crate::lang::Words;

/// The picture last looked at, unless it could not be read.
#[derive(Default)]
pub struct Look(Option<(String, Option<Picture>)>);

struct Picture {
    size: (u32, u32),
    texture: TextureHandle,
}

/// The side of the picture shown.
const SIDE: f32 = 280.0;

impl Look {
    fn at(&mut self, ctx: &Context, book: &Book, path: &str) -> Option<&Picture> {
        self.read(ctx, path, || image::load_from_memory(&book.bytes(path)?).ok())
    }

    fn read(
        &mut self,
        ctx: &Context,
        path: &str,
        read: impl FnOnce() -> Option<DynamicImage>,
    ) -> Option<&Picture> {
        if self.0.as_ref().is_none_or(|(present, _)| present != path) {
            let picture = read();
            let picture = picture.map(|picture| {
                let size = (picture.width(), picture.height());
                let small = picture.thumbnail(SIDE as u32 * 2, SIDE as u32 * 2).to_rgba8();
                let shape = [small.width() as usize, small.height() as usize];
                let pixels = ColorImage::from_rgba_unmultiplied(shape, &small);
                let texture = ctx.load_texture("look", pixels, TextureOptions::LINEAR);
                Picture { size, texture }
            });
            self.0 = Some((path.to_string(), picture));
        }
        self.0.as_ref()?.1.as_ref()
    }

    pub fn size(&mut self, ctx: &Context, book: &Book, path: &str) -> Option<(u32, u32)> {
        self.at(ctx, book, path).map(|picture| picture.size)
    }

    pub fn show(&mut self, ui: &mut Ui, words: &Words, book: &Book, path: &str) {
        let picture = self.at(ui.ctx(), book, path);
        show(ui, words, path, picture);
    }

    /// Shows one that is in no book, or is no longer as the book has it.
    pub fn show_data(&mut self, ui: &mut Ui, words: &Words, path: &str, data: &[u8]) {
        let picture = self.read(ui.ctx(), path, || image::load_from_memory(data).ok());
        show(ui, words, path, picture);
    }
}

fn show(ui: &mut Ui, words: &Words, path: &str, picture: Option<&Picture>) {
    if let Some(Picture { size: (width, height), texture }) = picture {
        ui.weak(format!("{width} × {height}"));
        ui.add(Image::new(texture).alt_text(path).max_size(vec2(SIDE, SIDE)));
    } else {
        ui.label(words.get("The image cannot be read."));
    }
}
