//! One open file of the book.

use eframe::egui::{Context, Ui};
use studio_book::{Book, Kind};

use crate::lang::Words;
use crate::picture::Shown;

pub struct Tab {
    pub path: String,
    content: Content,
}

enum Content {
    /// Shown by the editor the book keeps for it.
    Source,
    Picture(Shown),
    Nothing,
}

impl Tab {
    pub fn new(ctx: &Context, book: &Book, path: &str) -> Tab {
        let picture =
            (book.kind(path) == Kind::Image).then(|| Shown::new(ctx, book, path)).flatten();
        let content = if let Some(picture) = picture {
            Content::Picture(picture)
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

    pub fn picture(&self) -> Option<&Shown> {
        match &self.content {
            Content::Picture(shown) => Some(shown),
            _ => None,
        }
    }

    /// Shows that there is nothing to be shown.
    pub fn show_nothing(ui: &mut Ui, words: &Words) {
        ui.centered_and_justified(|ui| {
            ui.weak(words.get("This file has no text or image to show."))
        });
    }
}
