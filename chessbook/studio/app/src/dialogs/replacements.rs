//! What replacing everything would do, place by place, to see it or to choose.

use std::ops::Range;

use eframe::egui::{Checkbox, Context, DragValue, Ui};
use studio_book::{Book, path};

use super::{Dialog, field};
use crate::Studio;
use crate::editor::Cursor;
use crate::find::Message;
use crate::lang::Words;
use crate::search::Change;
use crate::table::{self, Column};

const COLUMNS: [Column; 4] = [("Book Path", 1.2), ("Line", 0.4), ("Before", 3.0), ("After", 3.0)];

pub struct Replacements {
    files: Vec<File>,
    /// Which change of which file each row is.
    rows: Vec<Row>,
    /// The rows in sight.
    shown: Vec<usize>,
    /// Whether they are to be chosen, and not only seen.
    is_choice: bool,
    chosen: Option<usize>,
    filter: String,
    /// How many letters are shown around each.
    context: usize,
    is_going: bool,
}

struct File {
    path: String,
    text: String,
    changes: Vec<Change>,
}

struct Row {
    file: usize,
    change: usize,
    line: usize,
    before: String,
    after: String,
    is_ticked: bool,
}

impl Replacements {
    /// `files` has the text of each file and the changes in it.
    pub fn new(files: Vec<(String, String, Vec<Change>)>, is_choice: bool) -> Replacements {
        let file = |(path, text, changes)| File { path, text, changes };
        let files: Vec<File> = files.into_iter().map(file).collect();
        let mut rows = Vec::new();
        for (index, File { text, changes, .. }) in files.iter().enumerate() {
            let (mut line, mut counted) = (1, 0);
            for (change, (range, _)) in changes.iter().enumerate() {
                line += text[counted..range.start].matches('\n').count();
                counted = range.start;
                let (before, after) = (String::new(), String::new());
                rows.push(Row { file: index, change, line, before, after, is_ticked: is_choice });
            }
        }
        let mut dialog = Replacements {
            files,
            rows,
            shown: Vec::new(),
            is_choice,
            chosen: None,
            filter: String::new(),
            context: 20,
            is_going: false,
        };
        dialog.surround();
        dialog
    }

    /// Writes each row again with as much around it as there is to be.
    fn surround(&mut self) {
        for row in &mut self.rows {
            let File { text, changes, .. } = &self.files[row.file];
            let (range, new) = &changes[row.change];
            let (left, right) = around(text, range, self.context);
            row.before = one_line(&format!("{left}{}{right}", &text[range.clone()]));
            row.after = one_line(&format!("{left}{new}{right}"));
        }
        self.arrange();
    }

    fn arrange(&mut self) {
        let filter = self.filter.to_lowercase();
        let is_shown = |row: &Row| {
            [&self.files[row.file].path, &row.before, &row.after]
                .iter()
                .any(|text| text.to_lowercase().contains(&filter))
        };
        self.shown = (0..self.rows.len()).filter(|index| is_shown(&self.rows[*index])).collect();
    }

    /// The changes with a tick.
    fn picked(&self) -> Vec<(String, Vec<Change>)> {
        let mut picked: Vec<(String, Vec<Change>)> = Vec::new();
        for row in self.rows.iter().filter(|row| row.is_ticked) {
            let File { path, changes, .. } = &self.files[row.file];
            let change = changes[row.change].clone();
            match picked.last_mut() {
                Some((last, changes)) if last == path => changes.push(change),
                _ => picked.push((path.clone(), vec![change])),
            }
        }
        picked
    }
}

/// Up to `length` letters of each side of a stretch, without half of a word.
fn around<'a>(text: &'a str, range: &Range<usize>, length: usize) -> (&'a str, &'a str) {
    let (before, after) = (&text[..range.start], &text[range.end..]);
    let start = before.char_indices().rev().take(length).last().map_or(before.len(), |(at, _)| at);
    let end = after.char_indices().nth(length).map_or(after.len(), |(at, _)| at);
    let (mut left, mut right) = (&before[start..], &after[..end]);
    if start > 0
        && !before[..start].ends_with(char::is_whitespace)
        && let Some(blank) = left.find(char::is_whitespace)
    {
        left = &left[blank..];
    }
    if end < after.len()
        && !after[end..].starts_with(char::is_whitespace)
        && let Some(blank) = right.rfind(char::is_whitespace)
    {
        right = &right[..blank];
    }
    (left, right)
}

fn one_line(text: &str) -> String {
    text.replace(['\n', '\t'], " ")
}

impl Dialog for Replacements {
    fn title(&self) -> &'static str {
        if self.is_choice { "Filter Replacements" } else { "Dry Run Replace All" }
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some(if self.is_choice { "Replace" } else { "Go" })
    }

    fn can_accept(&self) -> bool {
        if self.is_choice {
            self.rows.iter().any(|row| row.is_ticked)
        } else {
            self.chosen.is_some()
        }
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        std::mem::take(&mut self.is_going) && self.can_accept()
    }

    fn width(&self) -> f32 {
        1000.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        ui.horizontal(|ui| {
            let name = words.get("Filter");
            ui.label(name);
            if field(ui, "replacements filter", name, &mut self.filter, 240.0).changed() {
                self.arrange();
            }
            let label = words.get("Letters around each");
            ui.label(label);
            let context = DragValue::new(&mut self.context).range(10..=50);
            if ui.add(context).accessible_name(label).changed() {
                self.surround();
            }
        });
        if self.is_choice {
            let mut is_every = !self.shown.is_empty()
                && self.shown.iter().all(|index| self.rows[*index].is_ticked);
            if ui.add(Checkbox::new(&mut is_every, words.get("Every one in the list"))).changed() {
                for index in &self.shown {
                    self.rows[*index].is_ticked = is_every;
                }
            }
        }
        table::head(ui, words, &COLUMNS);
        let height = (ui.ctx().content_rect().height() - 360.0).max(120.0);
        table::rows(ui, "replacements", height, self.shown.len(), |ui, place| {
            let index = self.shown[place];
            let row = &mut self.rows[index];
            let path = &self.files[row.file].path;
            let line = row.line.to_string();
            let texts = [path::name(path), &line, &row.before, &row.after];
            let is_chosen = self.chosen == Some(index);
            let tick = self.is_choice.then_some(&mut row.is_ticked);
            let response = table::row(ui, &COLUMNS, &texts, is_chosen, tick);
            if response.clicked() {
                self.chosen = Some(index);
            }
            self.is_going |= response.double_clicked() && !self.is_choice;
        });
        // The columns have room for less.
        if let Some(row) = self.chosen.map(|index| &self.rows[index]) {
            ui.weak(&self.files[row.file].path);
            ui.label(&row.before);
            ui.label(&row.after);
        }
        let count = if self.is_choice {
            let ticked = self.rows.iter().filter(|row| row.is_ticked).count();
            words.with("Chosen: %1 of %2", &ticked.to_string())
        } else {
            words.with("Matches found: %1", "%2")
        };
        ui.weak(count.replace("%2", &self.rows.len().to_string()));
    }

    /// Makes the chosen changes, or goes to the one of the row.
    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let Some(open) = &mut studio.open else { return Ok(()) };
        if self.is_choice {
            let count = open.apply(&self.picked());
            studio.settle(ctx);
            let said = studio.words.with("Replacements made: %1", &count.to_string());
            studio.tell(Message::Note(said));
        } else if let Some(row) = self.chosen.map(|index| &self.rows[index]) {
            let File { path, changes, .. } = &self.files[row.file];
            let range = &changes[row.change].0;
            open.show_file(ctx, path);
            if let Some(editor) = open.editor() {
                editor.go(Cursor { anchor: range.start, head: range.end });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> Vec<(String, String, Vec<Change>)> {
        let change = |range, new: &str| (range, new.to_string());
        vec![
            ("a".into(), "um\nrei só".into(), vec![change(3..6, "dama")]),
            ("b".into(), "xx".into(), vec![change(0..1, "y"), change(1..2, "z")]),
        ]
    }

    #[test]
    fn each_place_is_shown_before_and_after() {
        let dialog = Replacements::new(files(), false);
        let rows: Vec<_> =
            dialog.rows.iter().map(|it| (it.line, &*it.before, &*it.after)).collect();
        assert_eq!(rows, [(2, "um rei só", "um dama só"), (1, "xx", "yx"), (1, "xx", "xz")]);
        assert!(!dialog.can_accept());
    }

    #[test]
    fn only_the_chosen_ones_are_picked() {
        let mut dialog = Replacements::new(files(), true);
        dialog.rows[1].is_ticked = false;
        let picked = dialog.picked();
        assert_eq!(picked.len(), 2);
        assert_eq!(picked[1], ("b".into(), vec![(1..2, "z".into())]));
        // What is out of sight is still chosen.
        dialog.filter = "DAMA".into();
        dialog.arrange();
        assert_eq!((dialog.shown.len(), dialog.picked().len()), (1, 2));
    }

    #[test]
    fn no_word_is_cut_in_what_is_around() {
        let text = "primeira segunda X terceira quarta";
        assert_eq!(around(text, &(17..18), 10), (" segunda ", " terceira"));
        assert_eq!(around(text, &(17..18), 90), ("primeira segunda ", " terceira quarta"));
        assert_eq!(around("éXé", &(2..3), 1), ("é", "é"));
        assert_eq!(around("X", &(0..1), 9), ("", ""));
    }
}
