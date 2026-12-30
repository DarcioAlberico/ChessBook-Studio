//! Which checkpoint to go back to, to compare with or to say something of, and
//! the books there are any of.

use std::path::{Path, PathBuf};

use eframe::egui::{Button, Context, ScrollArea, TextEdit, Ui};
use studio_book::Book;
use studio_book::history::{Checkpoint, History, Known, known};

use super::{Dialog, field};
use crate::checkpoints::Act;
use crate::lang::Words;
use crate::table::{self, Column};
use crate::{Question, Studio};

const COLUMNS: [Column; 3] = [("Checkpoint", 1.0), ("Date", 2.2), ("Description", 6.0)];

const BOOKS: [Column; 5] =
    [("File", 2.0), ("Title", 3.0), ("Modified", 1.8), ("Version", 0.8), ("UUID", 3.4)];

pub struct Checkpoints {
    act: Act,
    /// The last first.
    rows: Vec<Checkpoint>,
    chosen: usize,
    description: String,
    is_accepted: bool,
}

impl Checkpoints {
    pub fn new(act: Act, mut rows: Vec<Checkpoint>) -> Checkpoints {
        rows.reverse();
        let description = rows.first().map(|row| row.description.clone()).unwrap_or_default();
        Checkpoints { act, rows, chosen: 0, description, is_accepted: false }
    }
}

impl Dialog for Checkpoints {
    fn title(&self) -> &'static str {
        match self.act {
            Act::Restore => "Restore Epub from previous Checkpoint",
            Act::Compare => "Compare Epub against Previous Checkpoint",
            _ => "Edit Checkpoint Descriptions",
        }
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some(match self.act {
            Act::Restore => "Restore",
            Act::Compare => "Compare",
            _ => "OK",
        })
    }

    fn can_accept(&self) -> bool {
        let is_new = |row: &Checkpoint| row.description != self.description.trim();
        self.rows.get(self.chosen).is_some_and(|row| self.act != Act::Describe || is_new(row))
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        std::mem::take(&mut self.is_accepted) && self.can_accept()
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        let height = (ui.ctx().content_rect().height() - 320.0).clamp(120.0, 360.0);
        table::head(ui, words, &COLUMNS);
        table::rows(ui, "checkpoints", height, self.rows.len(), |ui, index| {
            let Checkpoint { name, description, date } = &self.rows[index];
            let texts = [name.as_str(), date, description];
            let response = table::row(ui, &COLUMNS, &texts, self.chosen == index, None);
            if response.clicked() {
                self.chosen = index;
                self.description.clone_from(description);
            }
            self.is_accepted |= response.double_clicked() && self.act != Act::Describe;
        });
        if self.act == Act::Describe {
            ui.add_space(6.0);
            let label = words.get("Description");
            ui.label(label);
            let width = ui.available_width();
            field(ui, "checkpoint description", label, &mut self.description, width);
        }
    }

    fn accept(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        let Some(row) = self.rows.get(self.chosen) else { return Ok(()) };
        match self.act {
            Act::Restore => {
                studio.ask_to_restore(&row.name);
                Ok(())
            }
            Act::Compare => studio.compare_checkpoint(&row.name),
            _ => {
                let Some(history) = studio.history() else { return Ok(()) };
                history.describe(&row.name, &self.description)?;
                studio.say("Description successfully updated");
                Ok(())
            }
        }
    }
}

/// The title of the log of what was kept of a book.
pub const REPOSITORY: &str = "Repository Log";

/// Something long that is only to be read.
pub struct Log(&'static str, String);

impl Log {
    /// `title` is in English.
    pub fn new(title: &'static str, text: String) -> Log {
        Log(title, text)
    }
}

impl Dialog for Log {
    fn title(&self) -> &'static str {
        self.0
    }

    fn accept_label(&self) -> Option<&'static str> {
        None
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        let height = (ui.ctx().content_rect().height() - 180.0).max(120.0);
        let scroll = ScrollArea::both().max_height(height).auto_shrink([false, true]);
        scroll.show(ui, |ui| {
            let text = &mut self.1.as_str();
            let text = TextEdit::multiline(text).code_editor().desired_width(f32::INFINITY);
            ui.add(text).accessible_name(words.get(self.0));
        });
    }

    fn accept(&mut self, _: &mut Studio, _: &Context) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Asked {
    Log,
    Remove,
    RemoveAll,
}

/// The books there are checkpoints of.
pub struct Repositories {
    folder: PathBuf,
    rows: Vec<Known>,
    chosen: Option<usize>,
    asked: Option<Asked>,
    /// Whether a question about them may have changed what there is.
    is_old: bool,
    /// The log of one, shown in place of the list.
    log: Option<Log>,
}

impl Repositories {
    pub fn new(folder: &Path) -> Repositories {
        Repositories {
            folder: folder.into(),
            rows: known(folder),
            chosen: None,
            asked: None,
            is_old: false,
            log: None,
        }
    }
}

impl Dialog for Repositories {
    fn title(&self) -> &'static str {
        "Manage Checkpoint Repositories"
    }

    fn accept_label(&self) -> Option<&'static str> {
        None
    }

    fn width(&self) -> f32 {
        1100.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, book: Option<&Book>) {
        if let Some(log) = &mut self.log {
            let is_over = ui.button(words.get("Back")).clicked();
            log.show(ui, words, book);
            if is_over {
                self.log = None;
            }
            return;
        }
        let height = (ui.ctx().content_rect().height() - 320.0).clamp(120.0, 360.0);
        table::head(ui, words, &BOOKS);
        table::rows(ui, "repositories", height, self.rows.len(), |ui, index| {
            let Known { id, file, title, modified, last } = &self.rows[index];
            let texts = [file.as_str(), title, modified, last, id];
            let response = table::row(ui, &BOOKS, &texts, self.chosen == Some(index), None);
            if response.clicked() {
                self.chosen = Some(index);
            }
            if response.double_clicked() {
                self.asked = Some(Asked::Log);
            }
        });
        ui.horizontal(|ui| {
            let has_one = self.chosen.is_some();
            for (label, asked, is_usable) in [
                ("Show Log", Asked::Log, has_one),
                ("Remove", Asked::Remove, has_one),
                ("Remove All", Asked::RemoveAll, !self.rows.is_empty()),
            ] {
                if ui.add_enabled(is_usable, Button::new(words.get(label))).clicked() {
                    self.asked = Some(asked);
                }
            }
        });
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if self.is_old && studio.question.is_none() {
            (self.is_old, self.chosen) = (false, None);
            self.rows = known(&self.folder);
            ctx.request_repaint();
        }
        let Some(asked) = self.asked.take() else { return Ok(()) };
        let chosen = self.chosen.and_then(|chosen| self.rows.get(chosen));
        if asked == Asked::Log {
            if let Some(Known { id, .. }) = chosen {
                self.log = Some(Log::new(REPOSITORY, History::new(&self.folder, id).log()?));
            }
            return Ok(());
        }
        let ones: Vec<&Known> = match asked {
            Asked::RemoveAll => self.rows.iter().collect(),
            _ => chosen.into_iter().collect(),
        };
        let names: Vec<String> = ones
            .iter()
            .map(|one| if one.title.is_empty() { one.file.clone() } else { one.title.clone() })
            .collect();
        let text = "Are you sure you want to remove every checkpoint of the books listed below?\n\
                    This action cannot be reversed.";
        let text = format!("{}{}", studio.words.get(text), crate::browser::list(&names));
        let ids = ones.iter().map(|one| one.id.clone()).collect();
        studio.question = Some(Question::Forget { ids, text });
        self.is_old = true;
        Ok(())
    }

    fn accept(&mut self, _: &mut Studio, _: &Context) -> Result<(), String> {
        Ok(())
    }
}
