//! What is wrong in the book, as this program or a plugin has it.

use eframe::egui::{Context, Ui};
use studio_book::plugin::Finding;
use studio_book::{Book, Flaw, path};

use super::Dialog;
use crate::editor::Cursor;
use crate::lang::Words;
use crate::table::{self, Column};
use crate::{Ask, Studio};

const COLUMNS: [Column; 5] =
    [("Severity", 0.9), ("File", 2.0), ("Line", 0.6), ("Offset", 1.1), ("Message", 6.0)];
/// The ones of numbers.
const NUMBERS: [&str; 2] = ["Line", "Offset"];

/// What the list is saved as, unless the user says otherwise.
const FILE: &str = "validation.csv";

enum Place {
    /// A line and a column, from one.
    Line(usize, usize),
    /// So many letters from the start.
    Offset(usize),
    Whole,
}

struct Row {
    path: String,
    place: Place,
    texts: Vec<String>,
}

pub struct Flaws {
    columns: &'static [Column],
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
            let message =
                words.get(flaw.message).replace("%1", &words.told(one)).replace("%2", two);
            let name = path::name(&path).to_string();
            let texts = vec![name, flaw.line.to_string(), flaw.column.to_string(), message];
            Row { path, place: Place::Line(flaw.line, flaw.column), texts }
        };
        // All of them are as serious as each other.
        Flaws::with(&COLUMNS[1..], book.flaws().into_iter().map(row).collect())
    }

    /// What a plugin that checks the book has to say of it.
    pub fn of_plugin(words: &Words, findings: &[Finding]) -> Flaws {
        let number = |number: Option<usize>| {
            number.map_or(words.get("N/A").to_string(), |number| number.to_string())
        };
        let row = |finding: &Finding| Row {
            path: finding.path.clone(),
            place: match (finding.offset, finding.line) {
                (Some(offset), _) => Place::Offset(offset),
                (None, Some(line)) => Place::Line(line, 1),
                (None, None) => Place::Whole,
            },
            texts: vec![
                words.get(finding.severity.name()).to_string(),
                path::name(&finding.path).to_string(),
                number(finding.line),
                number(finding.offset),
                finding.message.clone(),
            ],
        };
        Flaws::with(&COLUMNS, findings.iter().map(row).collect())
    }

    fn with(columns: &'static [Column], rows: Vec<Row>) -> Flaws {
        Flaws { columns, rows, chosen: None, sorted: None, is_going: false, is_exporting: false }
    }

    pub fn count(&self) -> usize {
        self.rows.len()
    }

    /// The list as text.
    pub fn text(&self) -> String {
        self.write(false)
    }

    fn sort(&mut self, column: usize) {
        let backwards = self.sorted == Some((column, false));
        self.sorted = Some((column, backwards));
        self.chosen = None;
        self.rows.sort_by(|one, other| {
            let (one, other) = (&one.texts[column], &other.texts[column]);
            let order = if NUMBERS.contains(&self.columns[column].0) {
                one.parse::<usize>().ok().cmp(&other.parse().ok())
            } else {
                one.cmp(other)
            };
            if backwards { order.reverse() } else { order }
        });
    }

    /// The list as a table for other programs, or as text.
    fn write(&self, is_table: bool) -> String {
        let line = |row: &Row| {
            let is_file = |place: usize| self.columns[place].0 == "File";
            let texts = row.texts.iter().enumerate();
            let cells = texts.map(|(place, text)| if is_file(place) { &row.path } else { text });
            if is_table {
                let cells = cells.map(|cell| format!("\"{}\"", cell.replace('"', "\"\"")));
                cells.collect::<Vec<_>>().join(",") + "\n"
            } else {
                cells.map(String::as_str).collect::<Vec<_>>().join("\t") + "\n"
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
        if let Some(column) = table::head(ui, words, self.columns) {
            self.sort(column);
        }
        ui.weak(words.with("Problems found: %1", &self.rows.len().to_string()));
        let height = (ui.ctx().content_rect().height() - 320.0).max(120.0);
        table::rows(ui, "flaws", height, self.rows.len(), |ui, index| {
            let texts: Vec<&str> = self.rows[index].texts.iter().map(String::as_str).collect();
            let response = table::row(ui, self.columns, &texts, self.chosen == Some(index), None);
            if response.clicked() {
                self.chosen = Some(index);
            }
            self.is_going |= response.double_clicked();
        });
        // The list has room for one line of it.
        if let Some(index) = self.chosen {
            ui.label(self.rows[index].texts.last().map_or("", String::as_str));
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
        let Row { path, place, .. } = &self.rows[index];
        if !open.book.contains(path) {
            return Ok(());
        }
        open.show_file(ctx, path);
        if let Some(editor) = open.editor() {
            match place {
                Place::Line(line, column) => editor.go_to(*line, *column),
                Place::Offset(offset) => {
                    let mut letters = editor.text().char_indices();
                    let at = letters.nth(*offset).map_or(editor.text().len(), |(at, _)| at);
                    editor.go(Cursor::at(at));
                }
                Place::Whole => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_written_as_a_table_and_as_text() {
        let page = "<?xml version='1.0'?>\n<html><head></head><body></body></html>\n<p a=\"1>";
        let files = [("livro.opf", "<package version='3.0'/>"), ("O/a.xhtml", page)];
        let files = files.map(|(path, data)| (path.to_string(), data.as_bytes().to_vec()));
        let flaws = Flaws::new(&Book::new(files.into()), &Words::default());
        let said = "Attribute \"a\" has unmatched quotes on attribute value";
        assert_eq!(flaws.write(false), format!("O/a.xhtml\t3\t1\t{said}\n"));
        let said = said.replace('"', "\"\"");
        assert_eq!(flaws.write(true), format!("\"O/a.xhtml\",\"3\",\"1\",\"{said}\"\n"));
    }

    #[test]
    fn what_a_plugin_found_is_sorted_by_numbers_as_numbers() {
        let finding = |line, message: &str| Finding {
            severity: studio_book::plugin::Severity::Error,
            path: "O/a.xhtml".into(),
            line,
            offset: None,
            message: message.into(),
        };
        let findings = [finding(Some(10), "x"), finding(Some(9), "y"), finding(None, "z")];
        let mut flaws = Flaws::of_plugin(&Words::default(), &findings);
        flaws.sort(2);
        let line = |line, message| format!("Error\tO/a.xhtml\t{line}\tN/A\t{message}\n");
        let lines = [line("N/A", "z"), line("9", "y"), line("10", "x")];
        assert_eq!(flaws.text(), lines.concat());
    }
}
