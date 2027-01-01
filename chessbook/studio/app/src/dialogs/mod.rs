//! The questions that take a window of their own: the metadata, the table of
//! contents and the others about the book as a whole.

mod anchor;
mod aria;
mod attach;
mod automation;
mod checkpoints;
mod clipboard;
mod comparison;
mod contents;
mod cover;
mod flaws;
mod functions;
mod headings;
mod index;
mod info;
mod insert;
mod layout;
mod look;
mod meaning;
mod metadata;
mod plugins;
mod preferences;
mod rename;
mod replacements;
mod reports;
mod shelf;
mod spelling;

use eframe::egui::{Button, Context, Id, Modal, Response, ScrollArea, TextEdit, Ui};
use studio_book::Book;

use crate::Studio;
use crate::lang::Words;

pub use anchor::Anchor;
pub use aria::{Clips, Roles};
pub use attach::Attach;
pub use automation::Lists;
pub use checkpoints::{Checkpoints, Log, REPOSITORY, Repositories};
pub use clipboard::Clipboard;
pub use comparison::Comparison;
pub use contents::Contents;
pub use cover::Cover;
pub use flaws::Flaws;
pub use functions::Functions;
pub use headings::Headings;
pub use index::{Index, Mark};
pub use info::Info;
pub use insert::Insert;
pub use layout::EmptyBook;
pub use meaning::Meaning;
pub use metadata::Metadata;
pub use plugins::{Plugins, Runner};
pub use preferences::Preferences;
pub use rename::Rename;
pub use replacements::Replacements;
pub use reports::Reports;
pub use shelf::Keeper;
pub use spelling::Spelling;

/// One of them, with what the user has answered so far.
pub trait Dialog {
    /// In English.
    fn title(&self) -> &'static str;

    /// What the button that accepts it says, in English. One without it is
    /// only to be read.
    fn accept_label(&self) -> Option<&'static str> {
        Some("OK")
    }

    fn can_accept(&self) -> bool {
        true
    }

    /// Whether it is accepted without the button, as by a double click.
    fn wants_to_be_accepted(&mut self) -> bool {
        false
    }

    /// Whether what was accepted is still being done.
    fn goes_on(&self) -> bool {
        false
    }

    fn width(&self) -> f32 {
        760.0
    }

    /// `book` is the open one, if there is one.
    fn show(&mut self, ui: &mut Ui, words: &Words, book: Option<&Book>);

    /// Does what can only be done once it is drawn, such as to ask for a file
    /// or to take what was being done beside it.
    fn follow_up(&mut self, _: &mut Studio, _: &Context) -> Result<(), String> {
        Ok(())
    }

    /// Does what was asked, or begins to, or says why not. It then stays open.
    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String>;

    /// It is over, accepted or not, and may have another open in its place.
    fn closed(&mut self, _: &mut Studio, _: &Context) {}
}

/// A dialog that is open.
pub struct Opened {
    dialog: Box<dyn Dialog>,
    refusal: Option<String>,
    /// Whether it was accepted and only waits for what that takes.
    is_busy: bool,
}

impl Opened {
    pub fn new(dialog: impl Dialog + 'static) -> Opened {
        Opened { dialog: Box::new(dialog), refusal: None, is_busy: false }
    }
}

impl Studio {
    pub(crate) fn show_dialog(&mut self, ctx: &Context) {
        let Some(mut opened) = self.dialog.take() else { return };
        let words = &self.words;
        let dialog = &mut opened.dialog;
        let (mut accepted, mut cancelled) = (false, false);
        let modal = Modal::new(Id::unique("dialog")).show(ctx, |ui| {
            ui.set_width(dialog.width().min(ctx.content_rect().width() - 80.0));
            // Some are called as the entry of the menu is.
            ui.strong(words.get(dialog.title()).trim_end_matches("..."));
            ui.separator();
            dialog.show(ui, words, self.open.as_ref().map(|open| &open.book));
            ui.add_space(8.0);
            if let Some(refusal) = &opened.refusal {
                ui.colored_label(ui.visuals().error_fg_color, refusal);
            }
            ui.horizontal(|ui| {
                let label = dialog.accept_label();
                if let Some(label) = label {
                    let can_accept = dialog.can_accept() && !opened.is_busy;
                    let button = Button::new(words.get(label));
                    accepted = ui.add_enabled(can_accept, button).clicked();
                }
                let label = if label.is_some() { "Cancel" } else { "Close" };
                cancelled = ui.button(words.get(label)).clicked();
            });
        });
        let mut done = opened.dialog.follow_up(self, ctx);
        let was_busy = std::mem::take(&mut opened.is_busy);
        accepted |= opened.dialog.wants_to_be_accepted();
        if accepted && done.is_ok() {
            done = opened.dialog.accept(self, ctx);
        }
        let is_settled = accepted || was_busy;
        if is_settled || done.is_err() {
            opened.is_busy = opened.dialog.goes_on();
        }
        let is_done = is_settled && !opened.is_busy && done.is_ok();
        if is_settled || done.is_err() {
            opened.refusal = done.err();
        }
        // A click beside it is no answer: there may be much to lose.
        let escaped = modal.should_close() && !modal.backdrop_response.clicked();
        self.was_accepted = is_done;
        // One dialog may have opened another.
        if self.dialog.is_some() {
            return;
        }
        if is_done || cancelled || escaped {
            self.back_to_text = true;
            opened.dialog.closed(self, ctx);
            ctx.request_repaint();
        } else {
            self.dialog = Some(opened);
        }
    }
}

/// A list with as much height as the window has to spare, of rows of one line.
fn list(ui: &mut Ui, name: &str, count: usize, row: impl FnMut(&mut Ui, usize)) {
    list_beside(ui, 300.0, name, count, row);
}

/// The same where the rest of the dialog and what is around it are this high.
pub fn list_beside(
    ui: &mut Ui,
    rest: f32,
    name: &str,
    count: usize,
    mut row: impl FnMut(&mut Ui, usize),
) {
    let height = (ui.ctx().content_rect().height() - rest).max(120.0);
    let line = ui.spacing().interact_size.y;
    ScrollArea::vertical()
        .id_salt(name)
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, true])
        .show_rows(ui, line, count, |ui, rows| rows.for_each(|place| row(ui, place)));
}

/// A field on one line, whose name is for screen readers.
pub fn field(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    text: &mut String,
    width: f32,
) -> Response {
    let field = TextEdit::singleline(text).id(Id::unique(("field", id))).desired_width(width);
    ui.add(field).accessible_name(name)
}
