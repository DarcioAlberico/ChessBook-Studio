//! The checkpoints of the open book, which are the ones Sigil keeps.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use eframe::egui::Context;
use studio_book::Book;
use studio_book::history::{History, Kept};

use crate::dialogs::{Checkpoints, Comparison, Log, Opened, REPOSITORY, Repositories};
use crate::{Command, Entry, Question, Studio, plain};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Create,
    Restore,
    Compare,
    Repositories,
    Describe,
    Log,
}

pub const CHECKPOINTS: [Entry; 6] = [
    plain("Create Checkpoint for Epub", Command::Checkpoint(Act::Create)),
    plain("Restore Epub from previous Checkpoint", Command::Checkpoint(Act::Restore)),
    plain("Compare Epub against Previous Checkpoint", Command::Checkpoint(Act::Compare)),
    plain("Manage Checkpoint Repositories", Command::Checkpoint(Act::Repositories)),
    plain("Edit Checkpoint Descriptions", Command::Checkpoint(Act::Describe)),
    plain("Show Log of Checkpoints", Command::Checkpoint(Act::Log)),
];

/// Where Sigil keeps them, in a folder of the user.
pub fn folder(user: &Path) -> PathBuf {
    user.join("repo")
}

impl Studio {
    pub(crate) fn do_checkpoint(&mut self, ctx: &Context, act: Act) {
        self.settle(ctx);
        let done = match act {
            Act::Create => self.create_checkpoint(ctx),
            Act::Repositories => {
                self.dialog = Some(Opened::new(Repositories::new(&self.checkpoints)));
                Ok(())
            }
            _ => self.look_back(act),
        };
        if let Err(reason) = done {
            self.question = Some(Question::Notice(reason));
        }
    }

    /// The checkpoints of the open book, if it has an identifier to have any by.
    pub(crate) fn history(&self) -> Option<History> {
        Some(History::new(&self.checkpoints, self.book()?.id()?))
    }

    pub(crate) fn create_checkpoint(&mut self, ctx: &Context) -> Result<(), String> {
        let Some(open) = &mut self.open else { return Ok(()) };
        let had_id = open.book.id().is_some();
        let id = open.change_apart(ctx, &BTreeMap::new(), Book::need_id);
        if !had_id && id.is_ok() {
            // Going back to a book without it would lose its checkpoints.
            open.turns.forget();
        }
        let (id, _) = id.map_err(|refusal| self.refused(&refusal))?;
        let path = self.present_path();
        let file = path.file_stem().unwrap_or_default().to_string_lossy();
        let Some(book) = self.book() else { return Ok(()) };
        match History::new(&self.checkpoints, &id).save(book, &file) {
            Ok(name) => {
                self.status = format!("{} {name}", self.words.get("Checkpoint saved."));
                Ok(())
            }
            Err(reason) => {
                Err(format!("{}\n{reason}", self.words.get("Checkpoint generation failed.")))
            }
        }
    }

    /// Does what is about the checkpoints there are.
    fn look_back(&mut self, act: Act) -> Result<(), String> {
        if self.open.is_none() {
            return Ok(());
        }
        let history = self.history();
        let found = match &history {
            Some(history) => history.checkpoints()?,
            None => Vec::new(),
        };
        let Some(history) = history.filter(|_| !found.is_empty()) else {
            return Err(self.words.get("The book has no checkpoints yet.").into());
        };
        self.dialog = Some(match act {
            Act::Log => Opened::new(Log::new(REPOSITORY, history.log()?)),
            _ => Opened::new(Checkpoints::new(act, found)),
        });
        Ok(())
    }

    /// Asks before having the book be as it was.
    pub(crate) fn ask_to_restore(&mut self, name: &str) {
        let text = "Your current book will be replaced losing any unsaved changes ... \
                    Are you sure you want to proceed?";
        let text = format!("{name}\n{}", self.words.get(text));
        self.question = Some(Question::Restore { name: name.into(), text });
    }

    fn kept(&self, name: &str) -> Result<Kept, String> {
        let history = self.history();
        history.ok_or_else(String::new)?.files(name)
    }

    pub(crate) fn restore_checkpoint(&mut self, ctx: &Context, name: &str) -> Result<(), String> {
        let files = self.kept(name)?;
        self.alter(ctx, &BTreeMap::new(), |book| book.restore(files))?;
        self.status = self.words.with("The book is as it was in %1.", name);
        Ok(())
    }

    pub(crate) fn compare_checkpoint(&mut self, name: &str) -> Result<(), String> {
        let old = self.kept(name)?;
        let Some(book) = self.book() else { return Ok(()) };
        let differences = book.differences(&old);
        if differences == Default::default() {
            return Err(self.words.get("No differences were found.").into());
        }
        self.dialog = Some(Opened::new(Comparison::new(name, old, differences)));
        Ok(())
    }
}
