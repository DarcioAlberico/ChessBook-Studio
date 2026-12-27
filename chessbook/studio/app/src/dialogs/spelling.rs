//! Every word of the book, with the wrong ones to be put right at once.

use std::collections::{BTreeMap, HashSet};

use eframe::egui::{Checkbox, Context, Ui};
use studio_book::{Book, respell};

use super::{Dialog, field};
use crate::editor::Cursor;
use crate::lang::Words;
use crate::spelling::{Speller, language};
use crate::table::{self, Column};
use crate::{Ask, Studio};

const COLUMNS: [Column; 4] =
    [("Word", 3.0), ("Count", 1.0), ("Language", 1.0), ("Misspelled?", 1.2)];

struct Row {
    word: String,
    language: String,
    count: usize,
    is_right: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Asked {
    Change,
    Ignore,
    Learn,
    /// For a dictionary.
    Add,
}

pub struct Spelling {
    rows: Vec<Row>,
    /// The rows in sight, in their order.
    shown: Vec<usize>,
    ticked: HashSet<usize>,
    chosen: Option<usize>,
    filter: String,
    shows_all: bool,
    /// The column the list is sorted by, and whether backwards.
    sorted: (usize, bool),
    /// What the words are to become.
    new: String,
    suggestions: Vec<String>,
    /// The row they are for.
    suggested: Option<usize>,
    missing: Vec<String>,
    asked: Option<Asked>,
    said: String,
    is_going: bool,
}

impl Spelling {
    pub fn new(speller: &Speller, book: &Book, shows_all: bool) -> Spelling {
        let mut dialog = Spelling {
            rows: Vec::new(),
            shown: Vec::new(),
            ticked: HashSet::new(),
            chosen: None,
            filter: String::new(),
            shows_all,
            sorted: (0, false),
            new: String::new(),
            suggestions: Vec::new(),
            suggested: None,
            missing: Vec::new(),
            asked: None,
            said: String::new(),
            is_going: false,
        };
        dialog.read(speller, book);
        dialog
    }

    /// Counts the words of the book as it is now.
    fn read(&mut self, speller: &Speller, book: &Book) {
        let default = language(book);
        let mut counts: BTreeMap<(String, String), usize> = BTreeMap::new();
        for path in book.all_chapters() {
            let text = book.text(&path).unwrap_or_default();
            for word in speller.words(&text, &default) {
                let key = (text[word.range].to_string(), word.language.to_string());
                *counts.entry(key).or_default() += 1;
            }
        }
        let row = |((word, language), count): ((String, String), usize)| {
            let is_right = speller.is_right(&word, &language);
            Row { word, language, count, is_right }
        };
        self.rows = counts.into_iter().map(row).collect();
        let languages: HashSet<&str> = self.rows.iter().map(|row| row.language.as_str()).collect();
        let missing = languages.into_iter().filter(|language| !speller.knows(language));
        self.missing = missing.map(str::to_string).collect();
        self.missing.sort();
        self.suggested = None;
        self.arrange();
    }

    /// Chooses the rows in sight and their order.
    fn arrange(&mut self) {
        let filter = self.filter.to_lowercase();
        let is_shown = |row: &Row| {
            (self.shows_all || !row.is_right) && row.word.to_lowercase().contains(&filter)
        };
        self.shown = (0..self.rows.len()).filter(|index| is_shown(&self.rows[*index])).collect();
        let (column, backwards) = self.sorted;
        self.shown.sort_by_cached_key(|index| {
            let row = &self.rows[*index];
            let word = (row.word.to_lowercase(), row.word.clone());
            match column {
                1 => (row.count, String::new(), word),
                2 => (0, row.language.clone(), word),
                3 => (usize::from(row.is_right), String::new(), word),
                _ => (0, String::new(), word),
            }
        });
        if backwards {
            self.shown.reverse();
        }
        self.ticked.clear();
        self.chosen = None;
    }

    /// The words to do something with: the ticked ones, or the one chosen.
    fn picked(&self) -> Vec<usize> {
        if self.ticked.is_empty() {
            return self.chosen.into_iter().collect();
        }
        self.shown.iter().filter(|index| self.ticked.contains(index)).copied().collect()
    }

    /// Puts the new word in place of the picked ones all over the book.
    fn change(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let new = self.new.trim();
        if new.is_empty() {
            return Ok(());
        }
        if new.contains(['<', '>', '&']) {
            let said = "The new word cannot contain \"<\", \">\", or \"&\".";
            return Err(studio.words.get(said).into());
        }
        let picked: HashSet<(&str, &str)> = self
            .picked()
            .into_iter()
            .map(|index| (self.rows[index].word.as_str(), self.rows[index].language.as_str()))
            .collect();
        let Some(open) = &mut studio.open else { return Ok(()) };
        let default = language(&open.book);
        for path in open.book.all_chapters() {
            let text = open.book.text(&path).unwrap_or_default();
            let words = studio.speller.words(&text, &default);
            let is_it = |word: &str, language: &str| picked.contains(&(word, language));
            if let Some(changed) = respell(&text, &words, new, is_it) {
                open.rewrite(&path, &changed);
            }
        }
        open.settle(ctx.input(|input| input.time));
        self.said = studio.words.get("Word updated.").to_string();
        Ok(())
    }
}

impl Dialog for Spelling {
    fn title(&self) -> &'static str {
        "Spellcheck Editor"
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some("Go")
    }

    fn can_accept(&self) -> bool {
        self.chosen.is_some()
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        std::mem::take(&mut self.is_going) && self.can_accept()
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        let mut is_other = false;
        ui.horizontal(|ui| {
            ui.label(words.get("Filter"));
            let name = words.get("Filter");
            is_other |= field(ui, "spelling filter", name, &mut self.filter, 200.0).changed();
            let all = Checkbox::new(&mut self.shows_all, words.get("Show All Words"));
            is_other |= ui.add(all).changed();
            if ui.button(words.get("Add Dictionary...")).clicked() {
                self.asked = Some(Asked::Add);
            }
        });
        if !self.missing.is_empty() {
            let missing = words.with("No dictionary for: %1", &self.missing.join(", "));
            ui.colored_label(ui.visuals().warn_fg_color, missing);
        }
        if let Some(column) = table::head(ui, words, &COLUMNS) {
            self.sorted = (column, self.sorted == (column, false));
            is_other = true;
        }
        if is_other {
            self.arrange();
        }
        let height = (ui.ctx().content_rect().height() - 340.0).max(120.0);
        table::rows(ui, "words", height, self.shown.len(), |ui, place| {
            let index = self.shown[place];
            let row = &self.rows[index];
            let count = row.count.to_string();
            let is_wrong = words.get(if row.is_right { "No" } else { "Yes" });
            let texts = [row.word.as_str(), &count, &row.language, is_wrong];
            let mut is_ticked = self.ticked.contains(&index);
            let is_chosen = self.chosen == Some(index);
            let response = table::row(ui, &COLUMNS, &texts, is_chosen, Some(&mut is_ticked));
            if is_ticked {
                self.ticked.insert(index);
            } else {
                self.ticked.remove(&index);
            }
            if response.clicked() {
                self.chosen = Some(index);
            }
            self.is_going |= response.double_clicked();
        });
        let wrong = self.rows.iter().filter(|row| !row.is_right).count();
        let count = words.with("Misspelled words: %1 of %2", &wrong.to_string());
        ui.weak(count.replace("%2", &self.rows.len().to_string()));
        let has_picked = !self.picked().is_empty();
        ui.horizontal(|ui| {
            let name = words.get("Change Selected Word To:");
            ui.label(name);
            field(ui, "new spelling", name, &mut self.new, 180.0);
            ui.add_enabled_ui(has_picked, |ui| {
                let entries = [
                    ("Change All", Asked::Change),
                    ("Ignore", Asked::Ignore),
                    ("Add to Dictionary", Asked::Learn),
                ];
                for (label, asked) in entries {
                    if ui.button(words.get(label)).clicked() {
                        self.asked = Some(asked);
                    }
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            for suggestion in &self.suggestions {
                if ui.small_button(suggestion).clicked() {
                    self.new.clone_from(suggestion);
                }
            }
        });
        ui.label(&self.said);
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        studio.shows_every_word = self.shows_all;
        if let Some(asked) = self.asked.take() {
            self.said.clear();
            match asked {
                Asked::Change => self.change(studio, ctx)?,
                Asked::Ignore | Asked::Learn => {
                    for index in self.picked() {
                        studio.settle_word(&self.rows[index].word, asked == Asked::Learn);
                    }
                    self.said.clone_from(&studio.status);
                }
                Asked::Add => {
                    let ask = (studio.ask)(&studio.words, Ask::Dictionary).pop();
                    let Some(path) = ask else { return Ok(()) };
                    let added = studio.speller.add(&path)?.join(", ");
                    self.said = studio.words.with("Dictionaries added: %1", &added);
                }
            }
            if let Some(open) = &studio.open {
                self.read(&studio.speller, &open.book);
            }
            ctx.request_repaint();
        }
        if self.suggested != self.chosen {
            self.suggested = self.chosen;
            self.suggestions = match self.chosen.map(|index| &self.rows[index]) {
                Some(row) if !row.is_right => studio.speller.suggest(&row.word, &row.language),
                _ => Vec::new(),
            };
            self.new = match self.chosen {
                Some(index) => self.suggestions.first().unwrap_or(&self.rows[index].word).clone(),
                None => String::new(),
            };
            ctx.request_repaint();
        }
        Ok(())
    }

    /// Goes to the first place the word is in.
    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let (Some(index), Some(open)) = (self.chosen, &mut studio.open) else { return Ok(()) };
        let row = &self.rows[index];
        let default = language(&open.book);
        let found = open.book.all_chapters().into_iter().find_map(|path| {
            let text = open.book.text(&path)?;
            let words = studio.speller.words(&text, &default).into_iter();
            let mut same = words.filter(|word| {
                text[word.range.clone()] == row.word && word.language == row.language
            });
            let range = same.next()?.range;
            Some((path, range))
        });
        if let Some((path, range)) = found {
            open.show_file(ctx, &path);
            if let Some(editor) = open.editor() {
                editor.go(Cursor { anchor: range.start, head: range.end });
            }
        }
        Ok(())
    }
}
