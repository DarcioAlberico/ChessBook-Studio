//! The user's own words, in the lists that Sigil has too. Nothing is written
//! before the user says so.

use std::path::{Path, PathBuf};

use eframe::egui::{Button, Ui};
use studio_book::check_name;

use crate::dialogs::field;
use crate::lang::Words;
use crate::prefs::{FIRST_LIST, Preferences};
use crate::spelling::{LISTS, read_list};
use crate::table;

struct List {
    name: String,
    /// Its name on disk, if it is there.
    file: Option<String>,
    words: Vec<String>,
    is_changed: bool,
}

pub struct Lists {
    folder: PathBuf,
    all: Vec<List>,
    /// The files of the ones the user removed.
    gone: Vec<String>,
    chosen: usize,
    name: String,
    filter: String,
    word: String,
    /// The word that is chosen.
    present: Option<usize>,
    said: String,
}

impl Lists {
    pub fn new(folder: &Path) -> Lists {
        let files = std::fs::read_dir(folder.join(LISTS)).into_iter().flatten().flatten();
        let files = files.filter(|file| file.path().is_file());
        let mut names: Vec<String> =
            files.filter_map(|file| file.file_name().into_string().ok()).collect();
        names.sort_by_key(|name| name.to_lowercase());
        let mut all: Vec<List> = names
            .into_iter()
            .map(|name| List {
                words: read_list(folder, &name),
                file: Some(name.clone()),
                name,
                is_changed: false,
            })
            .collect();
        if all.is_empty() {
            all.push(List {
                name: FIRST_LIST.into(),
                file: None,
                words: Vec::new(),
                is_changed: false,
            });
        }
        Lists {
            folder: folder.to_path_buf(),
            all,
            gone: Vec::new(),
            chosen: 0,
            name: String::new(),
            filter: String::new(),
            word: String::new(),
            present: None,
            said: String::new(),
        }
    }

    /// The new name, if it can be one of a list.
    fn new_name(&mut self, words: &Words) -> Option<String> {
        let name = self.name.trim().to_string();
        let is_taken = |list: &List| list.name.to_lowercase() == name.to_lowercase();
        self.said = match check_name(&name) {
            Err(refusal) => words.with(refusal.message(), &refusal.value()),
            Ok(()) if self.all.iter().any(is_taken) => {
                words.with("The filename \"%1\" is already in use.", &name)
            }
            Ok(()) => {
                self.name.clear();
                return Some(name);
            }
        };
        None
    }

    fn choose(&mut self, place: usize) {
        (self.chosen, self.present) = (place, None);
        self.word.clear();
        self.said.clear();
    }

    pub fn show(&mut self, ui: &mut Ui, words: &Words, own: &mut Preferences) {
        ui.columns(2, |columns| {
            // The rows of both are numbered alike.
            columns[0].push_id("lists", |ui| self.names(ui, words, own));
            columns[1].push_id("words", |ui| self.words(ui, words));
        });
        ui.label(&self.said);
        if !self.gone.is_empty() {
            let gone = self.gone.join(", ");
            let said = "These lists will be deleted when you press OK: %1";
            ui.colored_label(ui.visuals().warn_fg_color, words.with(said, &gone));
        }
    }

    fn names(&mut self, ui: &mut Ui, words: &Words, own: &mut Preferences) {
        ui.strong(words.get("Lists of your words"));
        let mut chosen = None;
        table::rows(ui, "lists", 130.0, self.all.len(), |ui, index| {
            let name = &self.all[index].name;
            let is_first = *name == own.first_list;
            // New words go to it, and are heeded.
            let mut is_on = is_first || own.lists.contains(name);
            let note = if is_first { words.get("new words go here") } else { "" };
            let texts = [name.as_str(), note];
            let columns = [("Name", 1.0), ("", 1.0)];
            let row = table::row(ui, &columns, &texts, self.chosen == index, Some(&mut is_on));
            if row.clicked() {
                chosen = Some(index);
            }
            if is_on {
                own.lists.insert(name.clone());
            } else {
                own.lists.remove(name);
            }
        });
        if let Some(chosen) = chosen {
            self.choose(chosen);
        }
        let label = words.get("Name of the list");
        ui.horizontal(|ui| {
            ui.label(label);
            field(ui, "name of list", label, &mut self.name, f32::INFINITY);
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(words.get("Add List")).clicked()
                && let Some(name) = self.new_name(words)
            {
                own.lists.insert(name.clone());
                self.all.push(List { name, file: None, words: Vec::new(), is_changed: true });
                self.choose(self.all.len() - 1);
            }
            if ui.button(words.get("Rename")).clicked()
                && let Some(name) = self.new_name(words)
            {
                let list = &mut self.all[self.chosen];
                let old = std::mem::replace(&mut list.name, name.clone());
                if own.lists.remove(&old) {
                    own.lists.insert(name.clone());
                }
                if own.first_list == old {
                    own.first_list = name;
                }
            }
            if ui.button(words.get("Copy")).clicked()
                && let Some(name) = self.new_name(words)
            {
                let words = self.all[self.chosen].words.clone();
                self.all.push(List { name, file: None, words, is_changed: true });
                self.choose(self.all.len() - 1);
            }
            let is_first = self.all[self.chosen].name == own.first_list;
            let can_go = !is_first && self.all.len() > 1;
            if ui.add_enabled(can_go, Button::new(words.get("Remove List"))).clicked() {
                let list = self.all.remove(self.chosen);
                own.lists.remove(&list.name);
                self.gone.extend(list.file);
                self.choose(0);
            }
            let button = Button::new(words.get("Teach new words to it"));
            if ui.add_enabled(!is_first, button).clicked() {
                own.first_list.clone_from(&self.all[self.chosen].name);
            }
        });
    }

    fn words(&mut self, ui: &mut Ui, words: &Words) {
        let list = &mut self.all[self.chosen];
        ui.strong(&list.name);
        let label = words.get("Filter");
        ui.horizontal(|ui| {
            ui.label(label);
            field(ui, "filter of words", label, &mut self.filter, f32::INFINITY);
        });
        let wanted = self.filter.trim().to_lowercase();
        let shown: Vec<usize> = (0..list.words.len())
            .filter(|place| list.words[*place].to_lowercase().contains(&wanted))
            .collect();
        table::rows(ui, "words of list", 100.0, shown.len(), |ui, index| {
            let word = &list.words[shown[index]];
            let is_chosen = self.present == Some(shown[index]);
            if table::row(ui, &[("Word", 1.0)], &[word], is_chosen, None).clicked() {
                self.present = Some(shown[index]);
                self.word.clone_from(word);
            }
        });
        let label = words.get("Word");
        ui.horizontal(|ui| {
            ui.label(label);
            field(ui, "word", label, &mut self.word, f32::INFINITY);
        });
        let word = self.word.trim().to_string();
        let is_new = !word.is_empty() && !list.words.contains(&word);
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(is_new, Button::new(words.get("Add Word"))).clicked() {
                list.words.push(word.clone());
                (list.is_changed, self.present) = (true, None);
                self.word.clear();
            }
            let can_change = is_new && self.present.is_some();
            if ui.add_enabled(can_change, Button::new(words.get("Change Word"))).clicked()
                && let Some(present) = self.present
            {
                list.words[present] = word;
                list.is_changed = true;
            }
            let button = Button::new(words.get("Remove Word"));
            if ui.add_enabled(self.present.is_some(), button).clicked()
                && let Some(present) = self.present.take()
            {
                list.words.remove(present);
                list.is_changed = true;
                self.word.clear();
            }
        });
    }

    /// Writes what changed, and only then takes away what has no place anymore.
    pub fn write(&mut self) -> Result<(), String> {
        let folder = self.folder.join(LISTS);
        let explain = |path: &Path, error: std::io::Error| format!("{}: {error}", path.display());
        for list in &mut self.all {
            let path = folder.join(&list.name);
            if let Some(file) = &list.file
                && *file != list.name
            {
                std::fs::rename(folder.join(file), &path).map_err(|error| explain(&path, error))?;
                list.file = Some(list.name.clone());
            }
            if list.is_changed {
                std::fs::create_dir_all(&folder).map_err(|error| explain(&folder, error))?;
                let text: String = list.words.iter().map(|word| format!("{word}\n")).collect();
                std::fs::write(&path, text).map_err(|error| explain(&path, error))?;
                (list.file, list.is_changed) = (Some(list.name.clone()), false);
            }
        }
        while let Some(gone) = self.gone.last() {
            // One that is there again under the same name was written over it.
            let is_back = self.all.iter().any(|list| list.file.as_ref() == Some(gone));
            let path = folder.join(gone);
            if !is_back && path.exists() {
                std::fs::remove_file(&path).map_err(|error| explain(&path, error))?;
            }
            self.gone.pop();
        }
        Ok(())
    }
}
