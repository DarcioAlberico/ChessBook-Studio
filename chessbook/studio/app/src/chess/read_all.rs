//! Every picture of the book read, worst first, for the ones that were read
//! well to give way to drawings.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use eframe::egui::{Context, ProgressBar, Ui};
use sigil_chess::board::Color;
use sigil_chess::vision::batch::{Entry, read_picture};
use sigil_chess::vision::decode::decode;
use sigil_chess::vision::detect::Hints;
use sigil_chess::vision::orient::Source;
use studio_book::{Book, Kind, path};

use super::core::{Job, News};
use super::read::{Reader, Replaced, Replacing, draw};
use super::table::{self, Column};
use crate::dialogs::{Dialog, Opened};
use crate::lang::Words;
use crate::{Question, Studio};

const COLUMNS: [Column; 4] = [("Image", 2.0), ("Confidence", 1.0), ("Notes", 5.0), ("Size", 1.0)];

struct Row {
    path: String,
    bytes: i64,
    rank: f64,
    /// The position and who is at the bottom of the picture.
    read: Option<(String, Color)>,
    needs_review: bool,
    is_ticked: bool,
    texts: [String; 4],
}

impl Row {
    fn new(words: &Words, entry: &Entry) -> Row {
        let found = &entry.detection;
        let mut notes = Vec::new();
        let uncertain = found.uncertain_squares().len();
        if uncertain > 0 {
            notes.push(words.with("%1 uncertain square(s)", &uncertain.to_string()));
        }
        if !found.repaired.is_empty() {
            notes.push(words.get("corrected to be legal").to_string());
        }
        if found.ok() && found.orientation_source != Source::Coordinates {
            notes.push(words.get("orientation guessed").to_string());
        }
        notes.extend(found.warnings.first().cloned());
        let confidence = if found.ok() {
            format!("{:.0}%", entry.review_rank() * 100.0)
        } else {
            words.get("not read").to_string()
        };
        let size = words.with("%1 KB", &format!("{:.1}", entry.bytes as f64 / 1024.0));
        let name = path::name(&entry.bookpath).to_string();
        Row {
            path: entry.bookpath.clone(),
            bytes: entry.bytes,
            rank: entry.review_rank(),
            read: found.ok().then(|| (found.fen(), found.orientation)),
            needs_review: entry.needs_review(),
            // A doubtful one is not to be put in the book unless someone says
            // so.
            is_ticked: found.ok() && !entry.needs_review(),
            texts: [name, confidence, notes.join("; "), size],
        }
    }
}

enum Told {
    Read(Box<Entry>),
    Replaced(Box<Replaced>),
}

pub struct ReadAll {
    count: usize,
    rows: Vec<Row>,
    job: Option<Job<Told>>,
    is_replacing: bool,
    chosen: Option<usize>,
    /// The one that is looked at closely.
    review: Option<(usize, Reader)>,
    begins: bool,
    opens: Option<usize>,
}

fn pictures(book: &Book) -> Vec<(String, Vec<u8>)> {
    let paths = book.paths().filter(|path| book.kind(path) == Kind::Image);
    paths.filter_map(|path| Some((path.to_string(), book.bytes(path)?.to_vec()))).collect()
}

/// Reads them several at a time, and says each as it has it.
fn read_all(
    pictures: &[(String, Vec<u8>)],
    tell: impl Fn(Entry) + Sync,
    stop: impl Fn() -> bool + Sync,
) {
    let next = AtomicUsize::new(0);
    let read = || {
        while !stop() {
            let Some((path, data)) = pictures.get(next.fetch_add(1, Ordering::Relaxed)) else {
                break;
            };
            let found = read_picture(decode(data, path), Hints { orientation: None, caption: "" });
            tell(Entry::new(path, data.len() as i64, found));
        }
    };
    // One is left for the window.
    let threads = thread::available_parallelism().map_or(1, |count| count.get() - 1);
    thread::scope(|scope| {
        for _ in 0..threads.clamp(1, pictures.len().max(1)) {
            scope.spawn(read);
        }
    });
}

impl ReadAll {
    fn is_reading(&self) -> bool {
        self.job.is_some() && !self.is_replacing
    }

    fn summary(&self, words: &Words) -> String {
        let read = self.rows.iter().filter(|row| row.read.is_some()).count();
        let flagged = self.rows.iter().filter(|row| row.needs_review).count();
        let ticked = self.rows.iter().filter(|row| row.is_ticked);
        let bytes: i64 = ticked.clone().map(|row| row.bytes).sum();
        let said = "%1 of %2 images read, %3 need a look. %4 ticked for replacement, freeing \
                    about %5 KB.";
        let said = words.with(said, &read.to_string()).replace("%2", &self.count.to_string());
        said.replace("%3", &flagged.to_string())
            .replace("%4", &ticked.count().to_string())
            .replace("%5", &format!("{:.0}", bytes as f64 / 1024.0))
    }

    /// Puts a row where the worst come first, also while they are being read.
    fn insert(&mut self, row: Row) {
        let is_before = |other: &Row| {
            other.rank.total_cmp(&row.rank).then_with(|| other.path.cmp(&row.path)).is_le()
        };
        let place = self.rows.partition_point(is_before);
        self.rows.insert(place, row);
        if let Some(chosen) = &mut self.chosen
            && *chosen >= place
        {
            *chosen += 1;
        }
    }

    fn review(&mut self, ui: &mut Ui, words: &Words) {
        let Some((index, reader)) = &mut self.review else { return };
        ui.weak(&self.rows[*index].path);
        reader.show(ui, words);
        let (mut is_over, mut is_right) = (false, false);
        ui.horizontal(|ui| {
            let can_use = reader.fen().is_some();
            let button = eframe::egui::Button::new(words.get("The position is right"));
            is_right = ui.add_enabled(can_use, button).clicked();
            is_over = ui.button(words.get("Back to the list")).clicked();
        });
        if is_right && let Some(fen) = reader.fen() {
            let row = &mut self.rows[*index];
            row.read = Some((fen, reader.side()));
            (row.needs_review, row.is_ticked) = (false, true);
            row.texts[1] = words.get("checked").to_string();
            row.texts[2] = words.get("reviewed").to_string();
        }
        if is_right || is_over {
            self.review = None;
        }
    }
}

impl Dialog for ReadAll {
    fn title(&self) -> &'static str {
        "Read All Diagrams"
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some("Replace Ticked")
    }

    fn can_accept(&self) -> bool {
        self.job.is_none() && self.review.is_none() && self.rows.iter().any(|row| row.is_ticked)
    }

    fn goes_on(&self) -> bool {
        self.is_replacing
    }

    fn width(&self) -> f32 {
        900.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        if self.review.is_some() {
            return self.review(ui, words);
        }
        ui.label(words.get("Least certain first. Double-click a row to review and correct it."));
        ui.horizontal(|ui| {
            if self.is_reading() {
                if ui.button(words.get("Stop")).clicked() {
                    self.job = None;
                }
                let done = self.rows.len() as f32 / self.count.max(1) as f32;
                let text = format!("{} / {}", self.rows.len(), self.count);
                ui.add(ProgressBar::new(done).text(text));
            } else if self.is_replacing {
                ui.spinner();
            } else if self.rows.len() < self.count {
                self.begins |= ui.button(words.get("Read Diagrams")).clicked();
            }
        });
        table::head(ui, words, &COLUMNS);
        let height = (ui.ctx().content_rect().height() - 300.0).max(120.0);
        let (rows, chosen, opens) = (&mut self.rows, &mut self.chosen, &mut self.opens);
        table::rows(ui, "pictures", height, rows.len(), |ui, index| {
            let row = &mut rows[index];
            let texts = row.texts.each_ref().map(String::as_str);
            // What was not read is nothing to put in the book.
            let tick = row.read.is_some().then_some(&mut row.is_ticked);
            let response = table::row(ui, &COLUMNS, &texts, *chosen == Some(index), tick);
            if response.clicked() {
                *chosen = Some(index);
            }
            if response.double_clicked() {
                *opens = Some(index);
            }
        });
        ui.horizontal(|ui| {
            let can_review = self.chosen.is_some();
            let button = eframe::egui::Button::new(words.get("Review..."));
            if ui.add_enabled(can_review, button).clicked() {
                self.opens = self.chosen;
            }
            ui.label(self.summary(words));
        });
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if let Some(index) = self.opens.take().filter(|_| !self.is_replacing) {
            // Rows that come in would move the one that is looked at.
            self.job = None;
            let path = &self.rows[index].path;
            let data = studio.book().and_then(|book| Some(book.bytes(path)?.to_vec()));
            self.review = Some((index, Reader::new(data.unwrap_or_default(), path)));
        }
        if std::mem::take(&mut self.begins)
            && let Some(book) = studio.book()
        {
            let mut left = pictures(book);
            left.retain(|(path, _)| !self.rows.iter().any(|row| row.path == *path));
            self.job = Some(Job::start(ctx, move |teller| {
                let tell = |entry| teller.tell(Told::Read(Box::new(entry)));
                read_all(&left, tell, || teller.is_stopped());
            }));
        }
        while let Some(job) = &self.job {
            match job.news() {
                News::Waiting => break,
                News::Done => self.job = None,
                News::Some(Told::Read(entry)) => self.insert(Row::new(&studio.words, &entry)),
                News::Some(Told::Replaced(done)) => {
                    (self.job, self.is_replacing) = (None, false);
                    return self.finish(studio, ctx, *done);
                }
            }
        }
        if self.is_replacing && self.job.is_none() {
            self.is_replacing = false;
            return Err(String::new());
        }
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let Some(book) = studio.book() else { return Ok(()) };
        let options = studio.chess.diagram.clone();
        let mut ticked: Vec<(String, String, Color)> = Vec::new();
        for row in self.rows.iter().filter(|row| row.is_ticked) {
            if let Some((fen, side)) = &row.read {
                ticked.push((row.path.clone(), fen.clone(), *side));
            }
        }
        // Drawn here, for where a drawing goes depends on the book.
        let drawn =
            ticked.into_iter().map(|(path, fen, side)| Ok((path, draw(&options, &fen, side)?)));
        let replacing = Replacing::of(book, drawn.collect::<Result<_, String>>()?);
        self.is_replacing = true;
        self.job = Some(Job::start(ctx, move |teller| {
            teller.tell(Told::Replaced(Box::new(replacing.run())));
        }));
        Ok(())
    }
}

impl ReadAll {
    fn finish(&mut self, studio: &mut Studio, ctx: &Context, done: Replaced) -> Result<(), String> {
        let (pictures, references) = (done.pictures, done.references);
        if pictures == 0 {
            studio.say("No diagrams were replaced.");
            return Ok(());
        }
        studio.take_replaced(ctx, done)?;
        let said = "%1 diagram(s) replaced across %2 file(s).\n\nThe original images are still in \
                    the book.";
        let said = studio.words.with(said, &pictures.to_string());
        studio.question = Some(Question::Notice(said.replace("%2", &references.to_string())));
        Ok(())
    }
}

impl Studio {
    pub(crate) fn read_all(&mut self) {
        let Some(book) = self.book() else { return };
        let count = book.paths().filter(|path| book.kind(path) == Kind::Image).count();
        if count == 0 {
            let said = self.words.get("This book has no raster images to read.");
            self.question = Some(Question::Notice(said.to_string()));
            return;
        }
        self.dialog = Some(Opened::new(ReadAll {
            count,
            rows: Vec::new(),
            job: None,
            is_replacing: false,
            chosen: None,
            review: None,
            begins: false,
            opens: None,
        }));
    }
}
