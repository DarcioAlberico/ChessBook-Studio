//! What the book is made of, in tables.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};

use eframe::egui::{Button, ComboBox, Context, Ui};
use studio_book::{Book, path};

use super::look::Look;
use super::{Dialog, field};
use crate::chess::News;
use crate::editor::Cursor;
use crate::lang::Words;
use crate::reports::{Begun, Cell, Done, Place, REPORTS, Row, Rows, Which, Work, read_chess};
use crate::table;
use crate::{Ask, Command, Studio, find};

/// The room beside the list for an image.
const ASIDE: f32 = 300.0;

/// A report that is ready, with what is shown of it.
struct Sheet {
    rows: Rows,
    /// The cells as they are read, row by row.
    texts: Vec<Vec<String>>,
}

pub struct Reports {
    which: Which,
    sheets: HashMap<Which, Sheet>,
    work: Option<Work>,
    /// Which one the work is on.
    working: Which,
    /// Whether the one that is asked for was shown to be on its way.
    is_seen: bool,
    /// What there is to say of the chess as a whole.
    chess: String,
    /// The book the reports are of, as it was then.
    revision: Option<u64>,
    filter: String,
    sorted: Option<(usize, bool)>,
    /// The rows that are listed, in their order.
    shown: Vec<usize>,
    /// Which of the rows, wherever it is listed.
    chosen: Option<usize>,
    ticked: BTreeSet<usize>,
    look: Look,
    is_going: bool,
    is_exporting: bool,
    is_deleting: bool,
}

/// `text` as a cell of a table for other programs.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

fn compare(one: &Cell, other: &Cell, texts: [&str; 2]) -> Ordering {
    // What has no number comes first.
    match (one.number(), other.number()) {
        (None, None) => texts[0].to_lowercase().cmp(&texts[1].to_lowercase()),
        (one, other) => one.cmp(&other),
    }
}

impl Reports {
    pub fn new(which: Which) -> Reports {
        Reports {
            which,
            sheets: HashMap::new(),
            work: None,
            working: which,
            is_seen: false,
            chess: String::new(),
            revision: None,
            filter: String::new(),
            sorted: None,
            shown: Vec::new(),
            chosen: None,
            ticked: BTreeSet::new(),
            look: Look::default(),
            is_going: false,
            is_exporting: false,
            is_deleting: false,
        }
    }

    fn keep(&mut self, which: Which, rows: Rows, words: &Words) {
        let texts = rows.iter().map(|row| row.cells.iter().map(|it| it.show(words)).collect());
        self.sheets.insert(which, Sheet { texts: texts.collect(), rows });
        self.arrange();
    }

    /// Lists what the filter lets through, in the order that is asked for.
    fn arrange(&mut self) {
        let Some(Sheet { rows, texts }) = self.sheets.get(&self.which) else {
            self.shown.clear();
            return;
        };
        let wanted = self.filter.to_lowercase();
        let has =
            |row: &usize| texts[*row].iter().any(|text| text.to_lowercase().contains(&wanted));
        self.shown = (0..rows.len()).filter(has).collect();
        if let Some((column, is_backwards)) = self.sorted {
            self.shown.sort_by(|one, other| {
                let cells = [one, other].map(|row| &rows[*row].cells[column]);
                let texts = [one, other].map(|row| texts[*row][column].as_str());
                let order = compare(cells[0], cells[1], texts);
                if is_backwards { order.reverse() } else { order }
            });
        }
        self.chosen = self.chosen.filter(|row| self.shown.contains(row));
        // What is out of sight is not to be deleted.
        let shown = &self.shown;
        self.ticked.retain(|row| shown.contains(row));
    }

    fn turn_to(&mut self, which: Which) {
        self.which = which;
        self.filter.clear();
        self.ticked.clear();
        (self.sorted, self.chosen, self.is_seen) = (None, None, false);
        self.arrange();
    }

    /// What the columns of the rows shown come to.
    fn totals(&self, words: &Words) -> Vec<String> {
        let Some(Sheet { rows, .. }) = self.sheets.get(&self.which) else { return Vec::new() };
        let total = |column: usize| {
            let mut sum = None;
            for row in &self.shown {
                match (&rows[*row].cells[column], &mut sum) {
                    (Cell::Count(one), None) => sum = Some(Cell::Count(*one)),
                    (Cell::Size(one), None) => sum = Some(Cell::Size(*one)),
                    (Cell::Count(one), Some(Cell::Count(sum)))
                    | (Cell::Size(one), Some(Cell::Size(sum))) => *sum += one,
                    _ => {}
                }
            }
            sum.map(|sum| sum.show(words)).unwrap_or_default()
        };
        let mut totals: Vec<String> = (0..self.which.columns().len()).map(total).collect();
        totals[0] = words.with("Total: %1", &self.shown.len().to_string());
        totals
    }

    /// The rows shown, as a table for other programs.
    fn write(&self, words: &Words) -> String {
        let columns = self.which.columns().iter();
        let line = |cells: Vec<String>| cells.join(",") + "\n";
        let mut table = line(columns.map(|(name, _)| quoted(words.get(name))).collect());
        if let Some(Sheet { texts, .. }) = self.sheets.get(&self.which) {
            for row in &self.shown {
                table.push_str(&line(texts[*row].iter().map(|text| quoted(text)).collect()));
            }
        }
        table
    }

    fn show_list(&mut self, ui: &mut Ui, words: &Words) {
        let columns = self.which.columns();
        let height = (ui.ctx().content_rect().height() - 300.0).max(120.0);
        if let Some(column) = table::head(ui, words, columns) {
            self.sorted = Some((column, self.sorted == Some((column, false))));
            self.arrange();
        }
        let Some(Sheet { texts, .. }) = self.sheets.get(&self.which) else { return };
        table::rows(ui, "report", height, self.shown.len(), |ui, index| {
            let row = self.shown[index];
            let texts: Vec<&str> = texts[row].iter().map(String::as_str).collect();
            let mut is_ticked = self.ticked.contains(&row);
            let tick = self.which.can_delete().then_some(&mut is_ticked);
            let response = table::row(ui, columns, &texts, self.chosen == Some(row), tick);
            if is_ticked {
                self.ticked.insert(row);
            } else {
                self.ticked.remove(&row);
            }
            if response.clicked() {
                self.chosen = Some(row);
            }
            self.is_going |= response.double_clicked();
        });
        table::foot(ui, columns, &self.totals(words));
    }

    /// Asks about the ticked ones, in front of this.
    fn delete(&self, studio: &mut Studio) {
        let Some(Sheet { rows, texts }) = self.sheets.get(&self.which) else { return };
        let ticked = || self.ticked.iter().map(|row| (&rows[*row], &texts[*row]));
        if self.which != Which::Selectors {
            return studio.ask_to_delete(ticked().map(|(row, _)| row.path.clone()).collect());
        }
        let names: Vec<String> = ticked()
            .map(|(row, texts)| format!("{}: {}", path::name(&row.path), texts[1]))
            .collect();
        let place = |row: &Row| match row.place {
            Place::At(at) => Some((row.path.clone(), at)),
            _ => None,
        };
        studio.ask_to_drop(ticked().filter_map(|(row, _)| place(row)).collect(), &names);
    }

    fn row(&self) -> Option<&Row> {
        self.sheets.get(&self.which)?.rows.get(self.chosen?)
    }
}

impl Dialog for Reports {
    fn title(&self) -> &'static str {
        "Reports"
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some("Go")
    }

    fn can_accept(&self) -> bool {
        self.row().is_some_and(|row| row.place != Place::Nowhere)
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        std::mem::take(&mut self.is_going) && self.can_accept()
    }

    fn width(&self) -> f32 {
        1100.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, book: Option<&Book>) {
        ui.horizontal(|ui| {
            let name = |which| REPORTS.iter().find(|(it, _)| *it == which).map_or("", |it| it.1);
            let mut which = self.which;
            let list = ComboBox::from_id_salt("which report")
                .width(230.0)
                .height(400.0)
                .selected_text(words.get(name(which)))
                .show_ui(ui, |ui| {
                    for (choice, name) in REPORTS {
                        ui.selectable_value(&mut which, choice, words.get(name));
                    }
                });
            list.response.accessible_name(words.get("Reports"));
            if which != self.which {
                self.turn_to(which);
            }
            let label = words.get("Filter");
            ui.label(label);
            if field(ui, "report filter", label, &mut self.filter, 220.0).changed() {
                self.arrange();
            }
            let has_rows = !self.shown.is_empty();
            let export = Button::new(words.get("Save Report..."));
            self.is_exporting = ui.add_enabled(has_rows, export).clicked();
            if self.which.can_delete() {
                let delete = Button::new(words.get("Delete From Book"));
                self.is_deleting = ui.add_enabled(!self.ticked.is_empty(), delete).clicked();
            }
            if !self.sheets.contains_key(&self.which) {
                ui.spinner();
            }
        });
        ui.separator();
        if self.which == Which::Images {
            ui.horizontal_top(|ui| {
                let width = ui.available_width() - ASIDE;
                ui.vertical(|ui| {
                    ui.set_width(width);
                    self.show_list(ui, words);
                });
                let path = self.row().map(|row| row.path.clone());
                if let (Some(path), Some(book)) = (path, book) {
                    ui.vertical(|ui| self.look.show(ui, words, book, &path));
                }
            });
        } else {
            self.show_list(ui, words);
        }
        // The columns have room for only the start of what is long.
        let chosen = self.chosen.and_then(|row| self.sheets.get(&self.which)?.texts.get(row));
        let chosen = chosen.map(|texts| {
            let texts = texts.iter().filter(|text| !text.trim().is_empty());
            texts.map(String::as_str).collect::<Vec<_>>().join("  ·  ")
        });
        let is_chess =
            matches!(self.which, Which::Games | Which::Diagrams | Which::Notation | Which::Fonts);
        if is_chess {
            ui.label(&self.chess);
        }
        ui.weak(chosen.unwrap_or_default());
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        studio.report = self.which;
        let revision = studio.book().map(Book::revision);
        if self.revision != revision {
            self.revision = revision;
            (self.work, self.is_seen) = (None, false);
            self.sheets.clear();
            self.ticked.clear();
            self.arrange();
        }
        if !self.sheets.contains_key(&self.which) && self.work.is_none() {
            // The window says it is coming before it is too busy to.
            if !std::mem::replace(&mut self.is_seen, true) {
                ctx.request_repaint();
                return Ok(());
            }
            match studio.begin_report(ctx, self.which) {
                Ok(Begun::Rows(rows)) => self.keep(self.which, rows, &studio.words),
                Ok(Begun::Work(work)) => self.work = Some(work),
                Err(reason) => {
                    self.keep(self.which, Rows::new(), &studio.words);
                    return Err(reason);
                }
            }
            self.working = self.which;
            ctx.request_repaint();
        }
        if let Some(work) = &self.work {
            let done = match work.news() {
                News::Waiting => return Ok(()),
                News::Some(done) => done,
                News::Done => Err(String::new()),
            };
            self.work = None;
            ctx.request_repaint();
            match done {
                Ok(Done::Rows(rows)) => self.keep(self.working, rows, &studio.words),
                Ok(Done::Chess(reply)) => {
                    let (tables, said) = read_chess(&reply, &studio.words);
                    self.chess = said;
                    for (which, rows) in tables {
                        self.keep(which, rows, &studio.words);
                    }
                }
                Err(reason) => {
                    self.keep(self.working, Rows::new(), &studio.words);
                    return Err(reason);
                }
            }
        }
        if std::mem::take(&mut self.is_deleting) {
            self.delete(studio);
        }
        if std::mem::take(&mut self.is_exporting) {
            let present = studio.present_path().with_file_name("report.csv");
            if let Some(path) = (studio.ask)(&studio.words, Ask::Export(&present)).pop() {
                std::fs::write(&path, self.write(&studio.words))
                    .map_err(|error| format!("{}: {error}", path.display()))?;
            }
        }
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let Some(Row { path, place, .. }) = self.row() else { return Ok(()) };
        match place {
            Place::Letter(letter) => {
                studio.find.open("");
                studio.find.look_for(&letter.to_string());
                studio.run(ctx, Command::Search(find::Act::Next));
            }
            Place::Search(search) => {
                studio.find.take(search.clone());
                studio.find.show_again();
                studio.run(ctx, Command::Search(find::Act::Next));
            }
            Place::Nowhere => {}
            _ => {
                let Some(open) = &mut studio.open else { return Ok(()) };
                if !open.book.contains(path) {
                    return Err(studio.words.with("The book has no file %1", path));
                }
                open.show_file(ctx, path);
                if let (Place::At(at), Some(editor)) = (place, open.editor()) {
                    editor.go(Cursor::at(*at));
                }
            }
        }
        Ok(())
    }
}
