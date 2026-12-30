//! The image on the cover.

use std::collections::BTreeMap;

use eframe::egui::{Button, Context, Ui};
use studio_book::{Book, Kind, Page, path};

use super::look::Look;
use super::{Dialog, list};
use crate::lang::Words;
use crate::{Ask, Studio};

pub struct Cover {
    images: Vec<String>,
    chosen: Option<String>,
    look: Look,
    /// Whether the user wants one that is not in the book.
    is_browsing: bool,
}

impl Cover {
    pub fn new(book: &Book) -> Cover {
        let chosen = book.cover_image().map(str::to_string);
        Cover { images: images(book), chosen, look: Look::default(), is_browsing: false }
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
            if let Some(path) = &self.chosen {
                self.look.show(ui, words, book, path);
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
            Some(book) => self.look.size(ctx, book, &image),
            None => None,
        };
        let size = size.ok_or_else(|| studio.words.get("The image cannot be read.").to_string())?;
        let is_epub3 = studio.book().is_some_and(|book| book.package().is_epub3());
        let own = studio.cover_text(is_epub3);
        studio.make(ctx, Page::Cover, |book, titles| {
            book.make_cover(&image, size, titles, own.as_deref()).map(Some)
        })
    }
}
