//! What goes in the index: the words to look for, and the name of what is
//! marked in the text.

use eframe::egui::{Context, Ui};
use studio_book::{Book, Word};

use super::{Dialog, field, list};
use crate::editor::Cursor;
use crate::lang::Words;
use crate::{Ask, Studio};

pub struct Index {
    words: Vec<Word>,
    asked: Option<Asked>,
}

#[derive(Clone, Copy)]
enum Asked {
    Load,
    Save,
}

impl Index {
    pub fn new(words: Vec<Word>) -> Index {
        Index { words, asked: None }
    }
}

impl Dialog for Index {
    fn title(&self) -> &'static str {
        "Index Editor"
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        ui.label(words.get(HELP));
        ui.add_space(4.0);
        let mut gone = None;
        let half = (ui.available_width() - 60.0) / 2.0;
        ui.horizontal(|ui| {
            for name in ["Text to Include", "Index Entries"] {
                ui.allocate_ui(eframe::egui::vec2(half, 18.0), |ui| {
                    ui.set_width(half);
                    ui.weak(words.get(name));
                });
            }
        });
        list(ui, "index", self.words.len(), |ui, place| {
            let Word { pattern, entry } = &mut self.words[place];
            ui.horizontal(|ui| {
                let is_wrong = fancy_regex::Regex::new(pattern).is_err();
                let colour = is_wrong.then_some(ui.visuals().error_fg_color);
                ui.scope(|ui| {
                    ui.visuals_mut().override_text_color = colour;
                    let name = words.get("Text to Include");
                    field(ui, ("pattern", place), name, pattern, half);
                });
                field(ui, ("entry", place), words.get("Index Entries"), entry, half);
                let remove = ui.small_button("×").on_hover_text(words.get("Remove"));
                if remove.accessible_name(words.get("Remove")).clicked() {
                    gone = Some(place);
                }
            });
        });
        if let Some(place) = gone {
            self.words.remove(place);
        }
        ui.horizontal(|ui| {
            if ui.button(words.get("Add Entry")).clicked() {
                self.words.push(Word::default());
            }
            if ui.button(words.get("Open...")).clicked() {
                self.asked = Some(Asked::Load);
            }
            if ui.button(words.get("Save As...")).clicked() {
                self.asked = Some(Asked::Save);
            }
        });
    }

    fn follow_up(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        let (ask, is_load) = match self.asked.take() {
            Some(Asked::Load) => (Ask::Words, true),
            Some(Asked::Save) => (Ask::SaveWords, false),
            None => return Ok(()),
        };
        let Some(path) = (studio.ask)(&studio.words, ask).pop() else { return Ok(()) };
        let explain = |error: std::io::Error| format!("{}: {error}", path.display());
        if is_load {
            let data = std::fs::read(&path).map_err(explain)?;
            let text = studio_book::text::decode(&data);
            self.words = read(&text.unwrap_or_default());
        } else {
            std::fs::write(&path, write(&self.words)).map_err(explain)?;
        }
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        for Word { pattern, .. } in &self.words {
            if let Err(error) = fancy_regex::Regex::new(pattern) {
                let error = format!("{pattern}: {error}");
                return Err(studio.words.with("Error in the regular expression: %1", &error));
            }
        }
        self.words.retain(|word| !word.pattern.trim().is_empty());
        studio.index.clone_from(&self.words);
        Ok(())
    }
}

const HELP: &str = "Each line has a regular expression to look for and the entry it makes, where \
                    \"/\" separates the levels. With no entry the expression itself is used.";

/// One word a line, with a tab before its entry, as Sigil has them.
fn read(text: &str) -> Vec<Word> {
    let word = |line: &str| {
        let (pattern, entry) = line.split_once('\t').unwrap_or((line, ""));
        Word { pattern: pattern.into(), entry: entry.into() }
    };
    text.lines().filter(|line| !line.trim().is_empty()).map(word).collect()
}

fn write(words: &[Word]) -> String {
    let line = |Word { pattern, entry }: &Word| match entry.as_str() {
        "" => format!("{pattern}\n"),
        entry => format!("{pattern}\t{entry}\n"),
    };
    words.iter().map(line).collect()
}

/// The name of the selected text in the index.
pub struct Mark {
    entry: String,
    is_new: bool,
}

impl Mark {
    pub fn new() -> Mark {
        Mark { entry: String::new(), is_new: true }
    }
}

impl Dialog for Mark {
    fn title(&self) -> &'static str {
        "Mark For Index"
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        ui.label(words.get("Enter the index entry to create for the selected text."));
        ui.weak(words.get("Leave it empty to use the text itself."));
        let width = ui.available_width() - 8.0;
        let field = field(ui, "mark", words.get("Index Entry:"), &mut self.entry, width);
        if std::mem::take(&mut self.is_new) {
            field.request_focus();
        }
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let refusal = studio.words.get("You cannot mark an index at this position.").to_string();
        let editor = studio.open.as_mut().and_then(|open| open.editor()).ok_or(refusal.clone())?;
        let range = editor.cursor().range();
        let marked = studio_book::mark_for_index(editor.text(), range.clone(), &self.entry);
        let marked = marked.ok_or(refusal)?;
        let cursor = Cursor { anchor: range.start, head: range.start + marked.len() };
        editor.replace_found(range, &marked, cursor);
        studio.settle(ctx);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_come_back_from_a_file_as_they_went() {
        let word =
            |pattern: &str, entry: &str| Word { pattern: pattern.into(), entry: entry.into() };
        let words = [word("[Tt]orre", "Peças/Torre"), word("xeque", "")];
        assert_eq!(write(&words), "[Tt]orre\tPeças/Torre\nxeque\n");
        assert_eq!(read(&write(&words)), words);
        assert_eq!(read("a\r\n\r\n \nb\tc\td\n"), [word("a", ""), word("b", "c\td")]);
    }
}
