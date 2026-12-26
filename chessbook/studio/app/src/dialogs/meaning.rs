//! What some files of the book are.

use std::collections::BTreeMap;

use eframe::egui::{Context, Ui};
use studio_book::contents::Target;
use studio_book::{Book, path};

use super::contents::pick_id;
use super::{Dialog, list};
use crate::Studio;
use crate::lang::Words;

pub struct Meaning {
    files: Vec<String>,
    /// The place, when it is of one file.
    target: Target,
    code: Option<String>,
    ids: (String, Vec<String>),
}

impl Meaning {
    pub fn new(book: &Book, files: Vec<String>) -> Meaning {
        let target = Target::file(files.first().map_or("", String::as_str));
        let code = meaning(book, &target);
        Meaning { files, target, code, ids: Default::default() }
    }
}

fn meaning(book: &Book, target: &Target) -> Option<String> {
    book.meanings().into_iter().find(|it| it.target == *target).map(|it| it.code)
}

impl Dialog for Meaning {
    fn title(&self) -> &'static str {
        "Semantics"
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, book: Option<&Book>) {
        let Some(book) = book else { return };
        ui.horizontal(|ui| {
            let names: Vec<&str> = self.files.iter().map(|path| path::name(path)).collect();
            ui.label(names.join(", "));
            if self.files.len() == 1 {
                let before = self.target.clone();
                pick_id(ui, words, book, &mut self.target, &mut self.ids);
                if self.target != before {
                    self.code = meaning(book, &self.target);
                }
            }
        });
        ui.add_space(4.0);
        let mut known: Vec<(Option<&str>, &str)> = book
            .meanings_known()
            .iter()
            .map(|(code, name)| (Some(*code), words.get(name)))
            .collect();
        known.sort_by_key(|(_, name)| name.to_lowercase());
        known.insert(0, (None, words.get("None")));
        // One this program has no name for is kept unless another is chosen.
        if let Some(code) = &self.code
            && known.iter().all(|(known, _)| *known != Some(code))
        {
            known.insert(1, (Some(code), code));
        }
        let mut chosen = None;
        list(ui, "meanings", known.len(), |ui, place| {
            let (code, name) = known[place];
            if ui.radio(self.code.as_deref() == code, name).clicked() {
                chosen = Some(code.map(str::to_string));
            }
        });
        if let Some(code) = chosen {
            self.code = code;
        }
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let words = &studio.words;
        let landmarks = words.get("Landmarks").to_string();
        let known = studio.book().map_or(&[][..], |book| book.meanings_known());
        let name = known.iter().find(|(code, _)| Some(*code) == self.code.as_deref());
        let name = name.map(|(_, name)| words.get(name).to_string());
        let targets: Vec<Target> = match &self.files[..] {
            [_] => vec![self.target.clone()],
            files => files.iter().map(|path| Target::file(path)).collect(),
        };
        studio.alter(ctx, &BTreeMap::new(), |book| {
            targets.iter().try_for_each(|target| {
                if meaning(book, target) == self.code {
                    return Ok(());
                }
                let code = self.code.as_deref();
                let meaning = code.map(|code| (code, name.as_deref().unwrap_or(code)));
                book.set_meaning(target, meaning, &landmarks)
            })
        })
    }
}
