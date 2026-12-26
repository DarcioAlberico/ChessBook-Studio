//! The image on the cover.

use std::collections::BTreeMap;

use eframe::egui::{Button, ColorImage, Context, Image, TextureHandle, TextureOptions, Ui, vec2};
use studio_book::{Book, Kind, Page, path};

use super::{Dialog, list};
use crate::lang::Words;
use crate::{Ask, Studio};

pub struct Cover {
    images: Vec<String>,
    chosen: Option<String>,
    /// The picture last looked at, unless it could not be read.
    picture: Option<(String, Option<Picture>)>,
    /// Whether the user wants one that is not in the book.
    is_browsing: bool,
}

struct Picture {
    size: (u32, u32),
    texture: TextureHandle,
}

/// The side of the picture shown.
const SIDE: f32 = 280.0;

impl Cover {
    pub fn new(book: &Book) -> Cover {
        let chosen = book.cover_image().map(str::to_string);
        Cover { images: images(book), chosen, picture: None, is_browsing: false }
    }

    fn look(&mut self, ctx: &Context, book: &Book) -> Option<&Picture> {
        let path = self.chosen.as_ref()?;
        if self.picture.as_ref().is_none_or(|(present, _)| present != path) {
            let picture = book.bytes(path).and_then(|data| image::load_from_memory(&data).ok());
            let picture = picture.map(|picture| {
                let size = (picture.width(), picture.height());
                let small = picture.thumbnail(SIDE as u32 * 2, SIDE as u32 * 2).to_rgba8();
                let shape = [small.width() as usize, small.height() as usize];
                let pixels = ColorImage::from_rgba_unmultiplied(shape, &small);
                let texture = ctx.load_texture("cover", pixels, TextureOptions::LINEAR);
                Picture { size, texture }
            });
            self.picture = Some((path.clone(), picture));
        }
        self.picture.as_ref()?.1.as_ref()
    }
}

fn images(book: &Book) -> Vec<String> {
    let listing = book.listing().into_iter().filter(|(kind, _)| *kind == Kind::Image);
    listing.flat_map(|(_, files)| files).map(str::to_string).collect()
}

impl Dialog for Cover {
    fn title(&self) -> &'static str {
        "Add Cover"
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, book: Option<&Book>) {
        let Some(book) = book else { return };
        ui.columns(2, |columns| {
            let ui = &mut columns[0];
            list(ui, "covers", self.images.len(), |ui, place| {
                let path = &self.images[place];
                let is_chosen = self.chosen.as_ref() == Some(path);
                let row = ui.add(Button::selectable(is_chosen, path::name(path)));
                if row.on_hover_text(path).clicked() {
                    self.chosen = Some(path.clone());
                }
            });
            self.is_browsing = ui.button(words.get("Other File...")).clicked();
            let ui = &mut columns[1];
            let name = self.chosen.clone().unwrap_or_default();
            if let Some(Picture { size: (width, height), texture }) = self.look(ui.ctx(), book) {
                ui.weak(format!("{width} × {height}"));
                ui.add(Image::new(texture).alt_text(name).max_size(vec2(SIDE, SIDE)));
            } else if self.chosen.is_some() {
                ui.label(words.get("The image cannot be read."));
            }
        });
        if let Some(page) = book.page(Page::Cover) {
            ui.add_space(4.0);
            ui.label(words.with("The file %1 will be replaced.", path::name(&page)));
        }
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if !std::mem::take(&mut self.is_browsing) {
            return Ok(());
        }
        let sources = (studio.ask)(&studio.words, Ask::Image);
        if sources.is_empty() {
            return Ok(());
        }
        let added =
            studio.alter(ctx, &BTreeMap::new(), |book| book.import(&sources, None, false))?;
        self.images = studio.book().map(images).unwrap_or_default();
        self.chosen =
            added.into_iter().find(|path| self.images.contains(path)).or(self.chosen.take());
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let Some(image) = self.chosen.clone() else {
            return Err(studio.words.get("Choose an image first.").into());
        };
        let size = match studio.book() {
            Some(book) => self.look(ctx, book).map(|picture| picture.size),
            None => None,
        };
        let size = size.ok_or_else(|| studio.words.get("The image cannot be read.").to_string())?;
        studio
            .make(ctx, Page::Cover, |book, titles| book.make_cover(&image, size, titles).map(Some))
    }
}
