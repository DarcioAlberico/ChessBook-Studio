//! Reading every diagram in a book, the least certain first.
//!
//! The order is the feature: a reviewer should not have to look at two hundred
//! diagrams to find the six that are wrong. So confidence is the sort key, and
//! everything a reading had to work around lowers it.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::array::{Grey, View};
use super::decode;
use super::detect::{FenDetection, Hints, detect_fen};
use super::orient::{Source, facing};
use super::templates::load_sets;
use crate::board::Color;
use crate::error::Result;
use crate::json::{Value, json};
use crate::pystr::round;

/// Extensions worth opening. Most of a book's pictures are no diagrams, but
/// finding that out takes a detection.
const RASTER_SUFFIXES: [&str; 8] =
    [".png", ".jpg", ".jpeg", ".gif", ".bmp", ".tif", ".tiff", ".webp"];

/// One picture of the book.
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub bookpath: String,
    /// The real file; the book is unpacked while it is edited.
    pub path: String,
    pub caption: String,
    /// Size on disk, to say what replacing the picture would save.
    pub bytes: i64,
}

/// A picture, and what was read out of it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub bookpath: String,
    pub bytes: i64,
    pub confidence: f64,
    pub detection: FenDetection,
}

impl Entry {
    pub fn new(bookpath: &str, bytes: i64, detection: FenDetection) -> Entry {
        let confidence = confidence(&detection);
        Entry { bookpath: bookpath.into(), bytes, confidence, detection }
    }

    /// Ascending, the likeliest to be wrong first. A failed reading comes
    /// before every other: it has to be done by hand or dropped.
    pub fn review_rank(&self) -> f64 {
        if self.detection.ok() { self.confidence } else { -1.0 }
    }

    /// Whether someone has to look at this one before it can be trusted.
    pub fn needs_review(&self) -> bool {
        let read = &self.detection;
        !read.ok()
            || !read.uncertain_squares().is_empty()
            || !read.repaired.is_empty()
            || !read.warnings.is_empty()
    }

    /// The entry's fields, with the confidence in full.
    pub fn to_fields(&self) -> Value {
        let read = &self.detection;
        json!({
            "bookpath": self.bookpath,
            "ok": read.ok(),
            "fen": if read.ok() { read.fen() } else { String::new() },
            "placement": read.placement,
            "confidence": self.confidence,
            "orientation": facing(read.orientation),
            "orientation_source": read.orientation_source.name(),
            "side_to_move": read.side_letter(),
            "side_to_move_source": read.side_to_move_source.name(),
            "template_set": read.template_set,
            "uncertain_squares": read.uncertain_squares(),
            "repaired": read.repaired,
            "warnings": read.warnings,
            "bytes": self.bytes,
        })
    }

    /// The shape dialogs read. The rank travels with it, so that nobody has to
    /// work the order out again and get it subtly wrong.
    pub fn to_value(&self) -> Value {
        let mut value = self.to_fields();
        value["confidence"] = json!(round(self.confidence, 4));
        value["needs_review"] = json!(self.needs_review());
        value["review_rank"] = json!(round(self.review_rank(), 6));
        value
    }
}

#[derive(Clone, Debug, Default)]
pub struct BatchResult {
    pub entries: Vec<Entry>,
    /// What is no raster picture.
    pub skipped: Vec<String>,
}

impl BatchResult {
    pub fn to_value(&self) -> Value {
        let recognised = || self.entries.iter().filter(|entry| entry.detection.ok());
        json!({
            "entries": self.entries.iter().map(Entry::to_value).collect::<Vec<_>>(),
            "skipped": self.skipped,
            "cancelled": false,
            "counts": {
                "looked_at": self.entries.len(),
                "recognised": recognised().count(),
                "need_review": self.entries.iter().filter(|entry| entry.needs_review()).count(),
                "skipped": self.skipped.len(),
            },
            // What could not be read cannot be replaced, and saves nothing.
            "raster_bytes": recognised().map(|entry| entry.bytes).sum::<i64>(),
        })
    }
}

/// Reads every picture, several at a time, and returns them worst first.
pub fn scan_images(items: &[Item], orientation: Option<Color>) -> BatchResult {
    let is_diagram = |item: &&Item| {
        let name = if item.bookpath.is_empty() { &item.path } else { &item.bookpath };
        !item.path.is_empty() && is_raster(name)
    };
    let (wanted, skipped): (Vec<&Item>, Vec<&Item>) = items.iter().partition(is_diagram);
    let next = AtomicUsize::new(0);
    let entries = Mutex::new(Vec::with_capacity(wanted.len()));
    let read = || {
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = wanted.get(index) else { break };
            let entry = (index, read_item(item, orientation));
            entries.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(entry);
        }
    };
    let threads = std::thread::available_parallelism().map_or(1, usize::from).min(wanted.len());
    if threads < 2 {
        read();
    } else {
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(read);
            }
        });
    }
    let mut entries = entries.into_inner().unwrap_or_else(|poisoned| poisoned.into_inner());
    // Name and then place break ties, so that an unchanged book gives the same
    // list every time.
    entries.sort_by(|(a_place, a), (b_place, b)| {
        let by_rank = a.review_rank().total_cmp(&b.review_rank());
        by_rank.then_with(|| a.bookpath.cmp(&b.bookpath)).then(a_place.cmp(b_place))
    });
    BatchResult {
        entries: entries.into_iter().map(|(_, entry)| entry).collect(),
        skipped: skipped.into_iter().map(|item| item.bookpath.clone()).collect(),
    }
}

fn read_item(item: &Item, orientation: Option<Color>) -> Entry {
    let hints = Hints { orientation, caption: &item.caption, ..Hints::default() };
    Entry::new(&item.bookpath, item.bytes, read_file(&item.path, hints))
}

/// What reads the diagram in a picture.
pub type Reader = fn(View, Hints) -> FenDetection;

/// Reads a diagram by comparing it with the pieces this program draws and with
/// those of the chess fonts.
pub fn read_by_comparison(view: View, hints: Hints) -> FenDetection {
    detect_fen(view, hints, load_sets(), true)
}

/// Reads the diagram in a file. A bad file is data, not a failure.
pub fn read_file(path: &str, hints: Hints) -> FenDetection {
    read_picture(decode::open(path), hints, read_by_comparison)
}

/// Reads the diagram in a picture, if there is one.
pub fn read_picture(picture: Result<Grey>, hints: Hints, read: Reader) -> FenDetection {
    match picture {
        Ok(grey) => read(grey.view(), hints),
        Err(error) => FenDetection::nothing(Some(format!("the image could not be read: {error}"))),
    }
}

/// How much a reading deserves to be believed, as one number.
///
/// The classifier's average only says that the squares matched their templates.
/// A board with one coin toss in it is a coin toss, so the weakest square
/// counts, and everything that had to be altered or guessed pulls it down.
fn confidence(read: &FenDetection) -> f64 {
    if !read.ok() {
        return 0.0;
    }
    let weakest = read.squares.iter().map(|square| square.confidence);
    let mut score = weakest.fold(read.confidence, f64::min);
    if !read.repaired.is_empty() {
        score *= 0.6;
    }
    if !read.warnings.is_empty() {
        score *= 0.8;
    }
    score *= match read.orientation_source {
        Source::Pieces | Source::Upright => 0.9,
        Source::Default => 0.75,
        _ => 1.0,
    };
    score.clamp(0.0, 1.0)
}

fn is_raster(name: &str) -> bool {
    let name = name.to_lowercase();
    RASTER_SUFFIXES.iter().any(|suffix| name.ends_with(suffix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreadable_pictures_come_first_and_other_files_are_skipped() {
        let item = |name: &str| Item {
            bookpath: format!("Images/{name}"),
            path: format!("/no/such/{name}"),
            ..Item::default()
        };
        let result = scan_images(&[item("b.PNG"), item("c.svg"), item("a.jpg")], None);
        let names: Vec<&str> = result.entries.iter().map(|entry| entry.bookpath.as_str()).collect();
        assert_eq!(names, ["Images/a.jpg", "Images/b.PNG"]);
        assert_eq!(result.skipped, ["Images/c.svg"]);
        let value = result.to_value();
        assert_eq!(value["entries"][0]["review_rank"], json!(-1.0));
        assert_eq!(value["counts"]["need_review"], json!(2));
        assert_eq!(scan_images(&[], None).to_value()["counts"]["looked_at"], json!(0));
    }
}
