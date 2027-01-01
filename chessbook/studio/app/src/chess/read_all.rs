//! Every picture of the book read, worst first, for the ones the user has
//! compared with what was read to give way to drawings. None does by itself:
//! also a reading without a doubtful square may be wrong. A page with several
//! boards has each of them read, and keeps all that is beside them.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use eframe::egui::{Button, Context, Key, Modifiers, ProgressBar, Ui};
use sigil_chess::vision::batch::Entry;
use sigil_chess::vision::decode::decode;
use sigil_chess::vision::detect::{FenDetection, Hints};
use sigil_chess::vision::orient::Source;
use sigil_chess::vision::trained::read_each;
use studio_book::{Book, Kind, path};

use super::core::{Job, News};
use super::read::{New, Reader, Replaced, Replacing, draw};
use super::restore::Place;
use crate::dialogs::{Dialog, Opened};
use crate::lang::Words;
use crate::table::{self, Column};
use crate::{Question, Studio};

const COLUMNS: [Column; 4] = [("Image", 2.0), ("Confidence", 1.0), ("Notes", 5.0), ("Size", 1.0)];

/// A picture and which of its boards.
type BoardKey = (String, usize);

struct Row {
    key: BoardKey,
    bytes: i64,
    rank: f64,
    found: FenDetection,
    /// What the user found right.
    approved: Option<Place>,
    needs_review: bool,
    is_ticked: bool,
    texts: [String; 4],
}

impl Row {
    /// One of so many boards of a picture.
    fn new(words: &Words, entry: &Entry, index: usize, count: usize) -> Row {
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
        notes.extend(found.warnings.first().map(|warning| words.get(warning).to_string()));
        let confidence = if found.ok() {
            format!("{:.0}%", entry.review_rank() * 100.0)
        } else {
            words.get("not read").to_string()
        };
        let size = words.with("%1 KB", &format!("{:.1}", entry.bytes as f64 / 1024.0));
        if found.is_part {
            notes.push(words.get("the rest of the image stays").to_string());
        }
        let mut name = path::name(&entry.bookpath).to_string();
        if count > 1 {
            name += &format!(" ({}/{count})", index + 1);
        }
        Row {
            key: (entry.bookpath.clone(), index),
            bytes: entry.bytes,
            rank: entry.review_rank(),
            found: found.clone(),
            approved: None,
            needs_review: entry.needs_review(),
            is_ticked: false,
            texts: [name, confidence, notes.join("; "), size],
        }
    }

    fn approve(&mut self, words: &Words, place: Place, found: FenDetection) {
        (self.approved, self.found) = (Some(place), found);
        (self.needs_review, self.is_ticked) = (false, true);
        self.texts[1] = words.get("checked").to_string();
        self.texts[2] = words.get("reviewed").to_string();
    }

    /// Whether there is something to approve.
    fn waits(&self) -> bool {
        self.found.ok() && self.approved.is_none()
    }
}

enum Told {
    /// The boards of one picture, or the one entry that says there is none.
    Read(Vec<Entry>),
    Replaced(Box<Result<Replaced, String>>),
}

pub struct ReadAll {
    /// The pictures there are, and how many of them were read and had a board.
    pictures: Vec<String>,
    read: usize,
    recognised: usize,
    rows: Vec<Row>,
    job: Option<Job<Told>>,
    is_replacing: bool,
    chosen: Option<usize>,
    /// The board that is looked at closely.
    review: Option<(BoardKey, Reader)>,
    begins: bool,
    /// The one to look at next.
    opens: Option<BoardKey>,
}

/// Reads them several at a time, and says each as it has it.
fn read_all(
    pictures: &[(String, Vec<u8>)],
    tell: impl Fn(Vec<Entry>) + Sync,
    stop: impl Fn() -> bool + Sync,
) {
    let next = AtomicUsize::new(0);
    let read = || {
        while !stop() {
            let Some((path, data)) = pictures.get(next.fetch_add(1, Ordering::Relaxed)) else {
                break;
            };
            let found = match decode(data, path) {
                Ok(grey) => read_each(grey.view(), Hints::default()),
                Err(error) => {
                    let why = format!("the image could not be read: {error}");
                    vec![FenDetection::nothing(Some(why))]
                }
            };
            let entry = |found| Entry::new(path, data.len() as i64, found);
            tell(found.into_iter().map(entry).collect());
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
    /// Of these pictures, which are read at once when `begins`.
    pub fn of(pictures: Vec<String>, begins: bool) -> ReadAll {
        ReadAll {
            pictures,
            read: 0,
            recognised: 0,
            rows: Vec::new(),
            job: None,
            is_replacing: false,
            chosen: None,
            review: None,
            begins,
            opens: None,
        }
    }

    /// Takes in the boards of one more picture.
    fn take(&mut self, words: &Words, entries: &[Entry]) {
        self.read += 1;
        self.recognised += usize::from(entries.iter().any(|entry| entry.detection.ok()));
        for (index, entry) in entries.iter().enumerate() {
            self.insert(Row::new(words, entry, index, entries.len()));
        }
    }

    fn is_reading(&self) -> bool {
        self.job.is_some() && !self.is_replacing
    }

    fn summary(&self, words: &Words) -> String {
        let flagged = self.rows.iter().filter(|row| row.needs_review).count();
        let ticked = self.rows.iter().filter(|row| row.is_ticked);
        // One that keeps the rest of what it shows frees nothing.
        let whole = ticked.clone().filter(|row| !row.found.is_part);
        let bytes: i64 = whole.map(|row| row.bytes).sum();
        let said = "%1 of %2 images read, %3 with something doubtful. %4 approved for \
                    replacement, freeing about %5 KB.";
        let said = words.with(said, &self.recognised.to_string());
        let said = said.replace("%2", &self.pictures.len().to_string());
        said.replace("%3", &flagged.to_string())
            .replace("%4", &ticked.count().to_string())
            .replace("%5", &format!("{:.0}", bytes as f64 / 1024.0))
    }

    /// Puts a row where the worst come first, also while they are being read.
    fn insert(&mut self, row: Row) {
        let is_before = |other: &Row| {
            other.rank.total_cmp(&row.rank).then_with(|| other.key.cmp(&row.key)).is_le()
        };
        let place = self.rows.partition_point(is_before);
        self.rows.insert(place, row);
        if let Some(chosen) = &mut self.chosen
            && *chosen >= place
        {
            *chosen += 1;
        }
    }

    /// The first after this row that waits for the user.
    fn next(&self, from: usize) -> Option<BoardKey> {
        self.rows.iter().skip(from).find(|row| row.waits()).map(|row| row.key.clone())
    }

    fn review(&mut self, ui: &mut Ui, words: &Words) {
        let Some((key, reader)) = &mut self.review else { return };
        ui.weak(key.0.as_str());
        reader.show(ui, words);
        let (mut is_over, mut is_right, mut is_skipped) = (false, false, false);
        ui.horizontal(|ui| {
            let can_use = reader.fen().is_some();
            // For the one who has hundreds of them to go through.
            let is_free = ui.memory(|memory| memory.focused().is_none());
            let is_pressed = can_use
                && is_free
                && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
            let button = Button::new(words.get("The position is right"));
            let button = ui.add_enabled(can_use, button).on_hover_text("Enter");
            is_right = button.clicked() || is_pressed;
            is_skipped = ui.button(words.get("Leave This One")).clicked();
            is_over = ui.button(words.get("Back to the list")).clicked();
        });
        if !(is_right || is_skipped || is_over) {
            return;
        }
        let Some((key, reader)) = self.review.take() else { return };
        let Some(index) = self.rows.iter().position(|row| row.key == key) else { return };
        self.chosen = Some(index);
        if is_right && let (Some(place), Some(found)) = (reader.place(), reader.found()) {
            let found = FenDetection { is_part: reader.is_part(), ..found.clone() };
            self.rows[index].approve(words, place, found);
        }
        if !is_over {
            self.opens = self.next(index + 1);
        }
    }
}

impl Dialog for ReadAll {
    fn title(&self) -> &'static str {
        "Read All Diagrams"
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some("Replace the Approved")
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
        let said = "Least certain first. Compare each with its image and correct it: only what \
                    you approve is replaced.";
        ui.label(words.get(said));
        ui.horizontal(|ui| {
            if self.is_reading() {
                if ui.button(words.get("Stop")).clicked() {
                    self.job = None;
                }
                let (read, count) = (self.read, self.pictures.len());
                let done = read as f32 / count.max(1) as f32;
                let text = format!("{read} / {count}");
                ui.add(ProgressBar::new(done).text(text));
            } else if self.is_replacing {
                ui.spinner();
            } else if self.read < self.pictures.len() {
                self.begins |= ui.button(words.get("Read Diagrams")).clicked();
            }
        });
        table::head(ui, words, &COLUMNS);
        let height = (ui.ctx().content_rect().height() - 300.0).max(120.0);
        let (rows, chosen, opens) = (&mut self.rows, &mut self.chosen, &mut self.opens);
        table::rows(ui, "pictures", height, rows.len(), |ui, index| {
            let row = &mut rows[index];
            let texts = row.texts.each_ref().map(String::as_str);
            // What nobody looked at is nothing to put in the book.
            let tick = row.approved.is_some().then_some(&mut row.is_ticked);
            let response = table::row(ui, &COLUMNS, &texts, *chosen == Some(index), tick);
            if response.clicked() {
                *chosen = Some(index);
            }
            if response.double_clicked() {
                *opens = Some(row.key.clone());
            }
        });
        ui.horizontal(|ui| {
            let chosen = self.chosen.map(|index| self.rows[index].key.clone());
            let next = chosen.or_else(|| self.next(0));
            let button = Button::new(words.get("Review..."));
            if ui.add_enabled(next.is_some(), button).clicked() {
                self.opens = next;
            }
            ui.label(self.summary(words));
        });
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if let Some(key) = self.opens.take().filter(|_| !self.is_replacing)
            && let Some(row) = self.rows.iter().find(|row| row.key == key)
        {
            let data = studio.book().and_then(|book| Some(book.bytes(&key.0)?.to_vec()));
            let reader = Reader::new(data.unwrap_or_default(), &key.0);
            let fen = row.approved.as_ref().map(|place| place.fen.clone());
            self.review = Some((key, reader.knowing(row.found.clone(), fen)));
        }
        if std::mem::take(&mut self.begins)
            && let Some(book) = studio.book()
        {
            let is_left = |path: &&String| !self.rows.iter().any(|row| row.key.0 == **path);
            let left = self.pictures.iter().filter(is_left);
            let left = left.filter_map(|path| Some((path.clone(), book.bytes(path)?.to_vec())));
            let left: Vec<_> = left.collect();
            self.job = Some(Job::start(ctx, move |teller| {
                let tell = |entries| teller.tell(Told::Read(entries));
                read_all(&left, tell, || teller.is_stopped());
            }));
        }
        while let Some(job) = &self.job {
            match job.news() {
                News::Waiting => break,
                News::Done => self.job = None,
                News::Some(Told::Read(entries)) => self.take(&studio.words, &entries),
                News::Some(Told::Replaced(done)) => {
                    (self.job, self.is_replacing) = (None, false);
                    return self.finish(studio, ctx, (*done)?);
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
        // In the order of the list, and those of one picture together.
        let mut ticked: Vec<(&String, Vec<&Row>)> = Vec::new();
        let mut places: BTreeMap<&String, usize> = BTreeMap::new();
        for row in self.rows.iter().filter(|row| row.is_ticked) {
            let place = *places.entry(&row.key.0).or_insert(ticked.len());
            if place == ticked.len() {
                ticked.push((&row.key.0, Vec::new()));
            }
            ticked[place].1.push(row);
        }
        let mut new = Vec::new();
        for (path, rows) in ticked {
            let keeps_rest = rows.iter().any(|row| row.found.is_part);
            let boards: Vec<Place> = rows.iter().filter_map(|row| row.approved.clone()).collect();
            match &boards[..] {
                [] => {}
                // Drawn here, for where a drawing goes depends on the book.
                [board] if !keeps_rest => {
                    let drawn = draw(&options, &board.fen, board.bottom)?;
                    new.push((path.clone(), New::Diagram(drawn)));
                }
                _ => new.push((path.clone(), New::Restored(boards))),
            }
        }
        let replacing = Replacing::of(book, &options, new);
        self.is_replacing = true;
        self.job = Some(Job::start(ctx, move |teller| {
            teller.tell(Told::Replaced(Box::new(replacing.run())));
        }));
        Ok(())
    }
}

impl ReadAll {
    fn finish(&mut self, studio: &mut Studio, ctx: &Context, done: Replaced) -> Result<(), String> {
        let (diagrams, files) = (done.diagrams, done.files);
        if diagrams == 0 {
            studio.say("No diagrams were replaced.");
            return Ok(());
        }
        studio.take_replaced(ctx, done)?;
        let said = "%1 diagram(s) replaced across %2 file(s).\n\nThe original images are still in \
                    the book. Undo in a file puts its images back, one at a time.";
        let said = studio.words.with(said, &diagrams.to_string());
        studio.question = Some(Question::Notice(said.replace("%2", &files.to_string())));
        Ok(())
    }
}

impl Studio {
    pub(crate) fn read_all(&mut self) {
        let Some(book) = self.book() else { return };
        let pictures = book.paths().filter(|path| book.kind(path) == Kind::Image);
        let pictures: Vec<String> = pictures.map(str::to_string).collect();
        if pictures.is_empty() {
            let said = self.words.get("This book has no raster images to read.");
            self.question = Some(Question::Notice(said.to_string()));
            return;
        }
        self.dialog = Some(Opened::new(ReadAll::of(pictures, false)));
    }
}
