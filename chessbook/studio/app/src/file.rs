//! What the File menu does with a book as a whole, but for opening and saving
//! it: the last ones, a copy, and closing it.

use std::path::{Path, PathBuf};

use eframe::egui::{Context, Ui};

use crate::preview::Preview;
use crate::viewer::Viewer;
use crate::{Ask, Command, Entry, FILE, Question, Studio, show_entries};

/// How many of the last books are offered again, as in Sigil.
pub const RECENT: usize = 9;

/// After which entry of the menu they are.
const OPEN: usize = 5;

impl Studio {
    pub(crate) fn file_menu(
        &self,
        ui: &mut Ui,
        enabled: impl Fn(Command) -> bool,
    ) -> Option<Command> {
        let (words, keys) = (&self.words, &self.keys);
        let show =
            |ui: &mut Ui, entries: &[Entry]| show_entries(ui, words, keys, entries, &enabled);
        let mut chosen = show(ui, &FILE[..OPEN]);
        ui.add_enabled_ui(!self.recent.is_empty(), |ui| {
            ui.menu_button(words.get("Open Recent"), |ui| {
                for (place, path) in self.recent.iter().enumerate() {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let row = ui.button(name).on_hover_text(path.display().to_string());
                    if row.clicked() {
                        chosen = Some(Command::Recent(place));
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button(words.get("Clear List")).clicked() {
                    chosen = Some(Command::ForgetRecent);
                    ui.close();
                }
            });
        });
        show(ui, &FILE[OPEN..]).or(chosen)
    }

    /// Has a book be the first of the last ones.
    pub(crate) fn note_recent(&mut self, path: &Path) {
        let path = std::path::absolute(path).unwrap_or(path.to_path_buf());
        self.recent.retain(|own| *own != path);
        self.recent.insert(0, path);
        self.recent.truncate(RECENT);
    }

    /// The path of one of the last books, or nothing and a word about it if it
    /// is not there any more.
    pub(crate) fn recent_book(&mut self, place: usize) -> Option<PathBuf> {
        let path = self.recent.get(place)?.clone();
        if path.is_file() {
            return Some(path);
        }
        self.recent.remove(place);
        let name = path.display().to_string();
        let said = self.words.with("The file %1 is no longer there.", &name);
        self.question = Some(Question::Notice(said));
        None
    }

    /// Writes the book under another name and goes on with the one it has.
    pub(crate) fn save_copy(&mut self, ctx: &Context) {
        self.mind_outside(ctx, true);
        self.settle(ctx);
        let Some(open) = &self.open else { return };
        let present = self.present_path();
        let name = present.file_stem().unwrap_or_default().to_string_lossy();
        let usual = present.with_file_name(format!("{name}_copy.epub"));
        let Some(path) = (self.ask)(&self.words, Ask::SaveAs(&usual)).pop() else { return };
        if open.path.as_ref() == Some(&path) {
            self.save_book(ctx, None);
            return;
        }
        match open.book.save_copy(&path) {
            Ok(()) => self.status = self.words.with("Saved: %1", &path.display().to_string()),
            Err(error) => self.question = Some(self.unsaved(&error)),
        }
    }

    /// Has no book be open, whose changes are lost.
    pub(crate) fn close_book(&mut self) {
        self.preview = Preview::default();
        self.printing = None;
        self.status.clear();
        self.chess.pane.leave();
        self.origins.clear();
        self.viewer = Viewer::default();
        self.open = None;
    }
}
