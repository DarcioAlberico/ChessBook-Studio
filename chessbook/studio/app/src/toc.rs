//! The table of contents in a panel under the files: each entry takes to its
//! place in the book.

use eframe::egui::collapsing_header::CollapsingState;
use eframe::egui::{Button, Id, MenuBar, ScrollArea, Ui};
use studio_book::contents::{Entry, Target};

use crate::Studio;
use crate::browser::open_if_asked;

#[derive(Default)]
pub struct Toc {
    pub is_shown: bool,
    /// Whether the keyboard goes to the first entry.
    pub takes_keyboard: bool,
    entries: Vec<Entry>,
    /// Which book the entries are of, and as it was when.
    read: Option<(u64, u64)>,
}

/// What is done to the entries that have others under them.
#[derive(Clone, Copy)]
struct Manner {
    opens: Option<bool>,
    takes_keyboard: bool,
}

impl Studio {
    /// Gives the place to go to, if an entry was clicked.
    pub(crate) fn contents_pane(&mut self, ui: &mut Ui) -> Option<Target> {
        let open = self.open.as_ref()?;
        let now = Some((self.shelf, open.book.revision()));
        if self.toc.read != now {
            (self.toc.entries, self.toc.read) = (open.book.contents(), now);
        }
        let words = &self.words;
        let mut opens = None;
        MenuBar::new().ui(ui, |ui| {
            ui.strong(words.get("Table of Contents"));
            for (face, label, is_open) in [("⊞", "Expand All", true), ("⊟", "Collapse All", false)]
            {
                let label = words.get(label);
                let button = ui.button(face).on_hover_text(label).accessible_name(label);
                if button.clicked() {
                    opens = Some(is_open);
                }
            }
        });
        ui.separator();
        if self.toc.entries.is_empty() {
            ui.weak(words.get("The book has no table of contents."));
        }
        let takes_keyboard = std::mem::take(&mut self.toc.takes_keyboard);
        let manner = Manner { opens, takes_keyboard };
        let id = Id::unique(("contents", self.shelf));
        ScrollArea::both()
            .auto_shrink(false)
            .show(ui, |ui| branch(ui, id, &self.toc.entries, manner))
            .inner
    }
}

fn branch(ui: &mut Ui, id: Id, entries: &[Entry], manner: Manner) -> Option<Target> {
    let mut chosen = None;
    for (place, entry) in entries.iter().enumerate() {
        let takes_keyboard = manner.takes_keyboard && place == 0;
        if entry.children.is_empty() {
            // Under the names of the ones that have an arrow before them.
            let indent = ui.spacing().indent;
            let line = ui.horizontal(|ui| {
                ui.add_space(indent);
                name(ui, entry, takes_keyboard)
            });
            chosen = line.inner.or(chosen);
            continue;
        }
        let id = id.with(place);
        let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, true);
        if let Some(is_open) = manner.opens {
            state.set_open(is_open);
        }
        let head = state.show_header(ui, |ui| name(ui, entry, takes_keyboard));
        let inside = Manner { takes_keyboard: false, ..manner };
        let (_, head, body) = head.body(|ui| branch(ui, id, &entry.children, inside));
        open_if_asked(ui, id);
        chosen = head.inner.or(body.and_then(|body| body.inner)).or(chosen);
    }
    chosen
}

/// The name of an entry. Gives where it leads if it was clicked.
fn name(ui: &mut Ui, entry: &Entry, takes_keyboard: bool) -> Option<Target> {
    let title = if entry.title.is_empty() { "…" } else { &entry.title };
    let row = ui.add(Button::new(title).frame_when_inactive(false));
    if takes_keyboard {
        row.request_focus();
    }
    let target = entry.target.as_ref()?;
    let mark = if target.id.is_empty() { "" } else { "#" };
    let row = row.on_hover_text(format!("{}{mark}{}", target.path, target.id));
    row.clicked().then(|| target.clone())
}
