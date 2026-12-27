//! What is wrong in the code of the chapters.

use eframe::egui::{Context, Ui};
use studio_book::{Book, Flaw, path};

use super::Dialog;
use crate::lang::Words;
use crate::table::{self, Column};
use crate::{Ask, Studio};

const COLUMNS: [Column; 4] = [("File", 2.0), ("Line", 0.6), ("Offset", 1.1), ("Message", 6.0)];

/// What the list is saved as, unless the user says otherwise.
const FILE: &str = "validation.csv";

struct Row {
    path: String,
    flaw: Flaw,
    texts: [String; 4],
}

pub struct Flaws {
    rows: Vec<Row>,
    chosen: Option<usize>,
    /// The column the list is sorted by, and whether backwards. In the order of
    /// the book at first.
    sorted: Option<(usize, bool)>,
    is_going: bool,
    is_exporting: bool,
}

impl Flaws {
    pub fn new(book: &Book, words: &Words) -> Flaws {
        let row = |(path, flaw): (String, Flaw)| {
            let [one, two] = &flaw.values;
            let message = words.get(flaw.message).replace("%1", one).replace("%2", two);
            let name = path::name(&path).to_string();
            let texts = [name, flaw.line.to_string(), flaw.column.to_string(), message];
            Row { path, flaw, texts }
        };
        let rows = book.flaws().into_iter().map(row).collect();
        Flaws { rows, chosen: None, sorted: None, is_going: false, is_exporting: false }
    }

    fn sort(&mut self, column: usize) {
        let backwards = self.sorted == Some((column, false));
        self.sorted = Some((column, backwards));
        self.chosen = None;
        self.rows.sort_by(|one, other| {
            let order = match column {
                1 => one.flaw.line.cmp(&other.flaw.line),
                2 => one.flaw.column.cmp(&other.flaw.column),
                _ => one.texts[column].cmp(&other.texts[column]),
            };
            if backwards { order.reverse() } else { order }
        });
    }

    /// The list as a table for other programs, or as text.
    fn write(&self, is_table: bool) -> String {
        let line = |row: &Row| {
            let [_, line, column, message] = &row.texts;
            let cells = [&row.path, line, column, message];
            if is_table {
                cells.map(|cell| format!("\"{}\"", cell.replace('"', "\"\""))).join(",") + "\n"
            } else {
                cells.map(String::as_str).join("\t") + "\n"
            }
        };
        self.rows.iter().map(line).collect()
    }
}

impl Dialog for Flaws {
    fn title(&self) -> &'static str {
        "Validation Results"
    }

    fn accept_label(&self) -> Option<&'static str> {
        (!self.rows.is_empty()).then_some("Go")
    }

    fn can_accept(&self) -> bool {
        self.chosen.is_some()
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        std::mem::take(&mut self.is_going) && self.can_accept()
    }

    fn width(&self) -> f32 {
        900.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        if self.rows.is_empty() {
            ui.label(words.get("No problems found!"));
            return;
        }
        if let Some(column) = table::head(ui, words, &COLUMNS) {
            self.sort(column);
        }
        let height = (ui.ctx().content_rect().height() - 300.0).max(120.0);
        table::rows(ui, "flaws", height, self.rows.len(), |ui, index| {
            let texts = self.rows[index].texts.each_ref().map(String::as_str);
            let response = table::row(ui, &COLUMNS, &texts, self.chosen == Some(index), None);
            if response.clicked() {
                self.chosen = Some(index);
            }
            self.is_going |= response.double_clicked();
        });
        // The list has room for one line of it.
        if let Some(index) = self.chosen {
            ui.label(&self.rows[index].texts[3]);
        }
        self.is_exporting = ui.button(words.get("Export All...")).clicked();
    }

    fn follow_up(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        if !std::mem::take(&mut self.is_exporting) {
            return Ok(());
        }
        let present = studio.present_path().with_file_name(FILE);
        let Some(path) = (studio.ask)(&studio.words, Ask::Export(&present)).pop() else {
            return Ok(());
        };
        let is_text = path.extension().is_some_and(|it| it.eq_ignore_ascii_case("txt"));
        std::fs::write(&path, self.write(!is_text))
            .map_err(|error| format!("{}: {error}", path.display()))
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let (Some(index), Some(open)) = (self.chosen, &mut studio.open) else { return Ok(()) };
        let Row { path, flaw, .. } = &self.rows[index];
        open.show_file(ctx, path);
        if let Some(editor) = open.editor() {
            editor.go_to(flaw.line, flaw.column);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_written_as_a_table_and_as_text() {
        let files = [("livro.opf", "<package version='3.0'/>"), ("O/a.xhtml", "<p a=\"1>")];
        let files = files.map(|(path, data)| (path.to_string(), data.as_bytes().to_vec()));
        let flaws = Flaws::new(&Book::new(files.into()), &Words::default());
        let said = "Attribute \"a\" has unmatched quotes on attribute value";
        assert_eq!(flaws.write(false), format!("O/a.xhtml\t1\t1\t{said}\n"));
        let said = said.replace('"', "\"\"");
        assert_eq!(flaws.write(true), format!("\"O/a.xhtml\",\"1\",\"1\",\"{said}\"\n"));
    }
}
