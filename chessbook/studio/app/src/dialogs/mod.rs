//! The questions that take a window of their own: the metadata, the table of
//! contents and the others about the book as a whole.

mod contents;
mod cover;
mod headings;
mod index;
mod meaning;
mod metadata;

use eframe::egui::{Context, Id, Modal, Response, ScrollArea, TextEdit, Ui};
use studio_book::Book;

use crate::Studio;
use crate::lang::Words;

pub use contents::Contents;
pub use cover::Cover;
pub use headings::Headings;
pub use index::{Index, Mark};
pub use meaning::Meaning;
pub use metadata::Metadata;

/// One of them, with what the user has answered so far.
pub trait Dialog {
    /// In English.
    fn title(&self) -> &'static str;

    fn show(&mut self, ui: &mut Ui, words: &Words, book: &Book);

    /// Does what can only be done once it is drawn, such as to ask for a file.
    fn follow_up(&mut self, _: &mut Studio, _: &Context) -> Result<(), String> {
        Ok(())
    }

    /// Does what was asked, or says why not. It then stays open.
    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String>;
}

/// A dialog that is open.
pub struct Opened {
    dialog: Box<dyn Dialog>,
    refusal: Option<String>,
}

impl Opened {
    pub fn new(dialog: impl Dialog + 'static) -> Opened {
        Opened { dialog: Box::new(dialog), refusal: None }
    }
}

impl Studio {
    pub(crate) fn show_dialog(&mut self, ctx: &Context) {
        let Some(mut opened) = self.dialog.take() else { return };
        let Some(open) = &self.open else { return };
        let words = &self.words;
        let (mut accepted, mut cancelled) = (false, false);
        let modal = Modal::new(Id::unique("dialog")).show(ctx, |ui| {
            ui.set_width(WIDTH.min(ctx.content_rect().width() - 80.0));
            ui.strong(words.get(opened.dialog.title()));
            ui.separator();
            opened.dialog.show(ui, words, &open.book);
            ui.add_space(8.0);
            if let Some(refusal) = &opened.refusal {
                ui.colored_label(ui.visuals().error_fg_color, refusal);
            }
            ui.horizontal(|ui| {
                accepted = ui.button(words.get("OK")).clicked();
                cancelled = ui.button(words.get("Cancel")).clicked();
            });
        });
        let done = opened.dialog.follow_up(self, ctx);
        let done = if accepted { done.and(opened.dialog.accept(self, ctx)) } else { done };
        let is_done = accepted && done.is_ok();
        if accepted || done.is_err() {
            opened.refusal = done.err();
        }
        if is_done || cancelled || modal.should_close() {
            self.back_to_text = true;
            ctx.request_repaint();
        } else {
            self.dialog = Some(opened);
        }
    }
}

const WIDTH: f32 = 760.0;

/// A list with as much height as the window has to spare, of rows of one line.
fn list(ui: &mut Ui, name: &str, count: usize, mut row: impl FnMut(&mut Ui, usize)) {
    let height = (ui.ctx().content_rect().height() - 300.0).max(120.0);
    let line = ui.spacing().interact_size.y;
    ScrollArea::vertical()
        .id_salt(name)
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, true])
        .show_rows(ui, line, count, |ui, rows| rows.for_each(|place| row(ui, place)));
}

/// A field on one line, whose name is for screen readers.
fn field(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    text: &mut String,
    width: f32,
) -> Response {
    let field = TextEdit::singleline(text).id(Id::unique(("field", id))).desired_width(width);
    ui.add(field).accessible_name(name)
}
