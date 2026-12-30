//! The tables that say what the book is made of.

use std::collections::HashMap;
use std::io::Cursor;
use std::thread;

use eframe::egui::Context;
use image::{ColorType, DynamicImage, ImageReader};
use serde::{Deserialize, Serialize};
use sigil_chess::json::{Get, Value, json};
use studio_book::{Book, Kind, SelectorUse, User, check, path};

use crate::characters;
use crate::chess::{Job, ask, texts};
use crate::find::Search;
use crate::lang::Words;
use crate::picture::drawing_options;
use crate::saved::{Shelf, named};
use crate::spelling::language;
use crate::table::Column;
use crate::{Question, Studio};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Which {
    #[default]
    Files,
    Chapters,
    Images,
    Styles,
    Classes,
    Selectors,
    Links,
    Characters,
    Games,
    Diagrams,
    Notation,
    Fonts,
    Searches,
}

/// In the order of Sigil, with what they are called in English.
pub const REPORTS: [(Which, &str); 13] = [
    (Which::Files, "All Files"),
    (Which::Chapters, "HTML Files"),
    (Which::Images, "Image Files"),
    (Which::Styles, "CSS Files"),
    (Which::Classes, "Classes in HTML Files"),
    (Which::Selectors, "Styles in CSS Files"),
    (Which::Links, "Links in HTML Files"),
    (Which::Characters, "Characters in HTML Files"),
    (Which::Games, "Chess: Games"),
    (Which::Diagrams, "Chess: Diagrams"),
    (Which::Notation, "Chess: Notation"),
    (Which::Fonts, "Chess: Fonts"),
    (Which::Searches, "Saved Searches"),
];

impl Which {
    pub fn columns(self) -> &'static [Column] {
        match self {
            Which::Files => &[
                ("Directory", 2.0),
                ("Name", 2.5),
                ("File Size (KB)", 1.7),
                ("Type", 2.2),
                ("Semantics", 1.3),
                ("Properties", 1.2),
            ],
            Which::Chapters => &[
                ("Name", 3.0),
                ("File Size (KB)", 1.7),
                ("All Words", 1.0),
                ("Misspelled Words", 1.2),
                ("Images", 0.8),
                ("Video", 0.7),
                ("Audio", 0.7),
                ("Stylesheets", 0.8),
                ("Well Formed", 1.0),
            ],
            Which::Images => &[
                ("Name", 3.0),
                ("File Size (KB)", 1.7),
                ("Times Used", 1.0),
                ("Width", 0.7),
                ("Height", 0.7),
                ("Pixels", 0.9),
                ("Color", 1.0),
            ],
            Which::Styles => &[("Name", 3.0), ("File Size (KB)", 1.7), ("Times Used", 1.0)],
            Which::Classes => &[
                ("HTML File", 2.0),
                ("Element", 0.8),
                ("Class", 1.3),
                ("Matched Selector", 1.8),
                ("Found In", 1.5),
            ],
            Which::Selectors => {
                &[("CSS File", 1.5), ("CSS Selector", 3.0), ("Used In HTML File", 2.0)]
            }
            Which::Links => &[
                ("File", 1.5),
                ("Line", 0.5),
                ("ID", 0.8),
                ("Text", 1.5),
                ("Target File", 1.5),
                ("Target ID", 0.9),
                ("Target Exists?", 0.8),
                ("Target Text", 1.1),
                ("Target's Target File", 1.2),
                ("Target's Target ID", 0.9),
                ("Match?", 0.7),
            ],
            Which::Characters => &[
                ("Character", 0.8),
                ("Decimal", 0.8),
                ("Hexadecimal", 1.0),
                ("Entity Name", 1.2),
                ("Entity Description", 3.0),
                ("Count", 0.8),
            ],
            Which::Games => &[
                ("#", 0.4),
                ("White", 1.8),
                ("Black", 1.8),
                ("Result", 0.8),
                ("ECO", 0.6),
                ("Event", 1.8),
                ("Moves", 0.7),
                ("Diagrams", 0.8),
                ("File", 1.5),
            ],
            Which::Diagrams => &[
                ("Position", 4.0),
                ("Mode", 0.8),
                ("Uses", 0.6),
                ("File Size (KB)", 1.7),
                ("File", 2.0),
            ],
            Which::Notation => &[("Symbol", 1.0), ("NAG", 1.0), ("Count", 1.0)],
            Which::Fonts => &[
                ("Font", 2.0),
                ("Used", 0.7),
                ("Embedded", 0.9),
                ("File Size (KB)", 1.7),
                ("File", 2.0),
            ],
            Which::Searches => &[("Name", 3.0), ("Find", 2.5), ("Target", 1.5), ("Count", 0.8)],
        }
    }

    /// Whether what is in the rows can be taken out of the book.
    pub fn can_delete(self) -> bool {
        matches!(self, Which::Chapters | Which::Images | Which::Styles | Which::Selectors)
    }

    fn is_chess(self) -> bool {
        matches!(self, Which::Games | Which::Diagrams | Which::Notation | Which::Fonts)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Text(String),
    /// Something to say in the language of the user, in English here.
    Word(&'static str),
    Number(u64),
    /// A number that makes sense to add to the others of its column.
    Count(u64),
    /// In bytes.
    Size(u64),
    Nothing,
}

/// Where a row leads.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    File,
    /// A byte of the text of the file.
    At(usize),
    /// A letter to look for.
    Letter(char),
    /// A search to make again.
    Search(Search),
    Nowhere,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub cells: Vec<Cell>,
    pub path: String,
    pub place: Place,
}

pub type Rows = Vec<Row>;

impl Cell {
    pub fn show(&self, words: &Words) -> String {
        match self {
            Cell::Text(text) => text.clone(),
            Cell::Word(word) => words.get(word).to_string(),
            Cell::Number(number) | Cell::Count(number) => number.to_string(),
            Cell::Size(bytes) => format!("{:.2}", *bytes as f64 / 1024.0),
            Cell::Nothing => String::new(),
        }
    }

    pub fn number(&self) -> Option<u64> {
        match self {
            Cell::Number(number) | Cell::Count(number) | Cell::Size(number) => Some(*number),
            _ => None,
        }
    }
}

fn text(text: &str) -> Cell {
    Cell::Text(text.to_string())
}

fn said(is_so: bool) -> Cell {
    Cell::Word(if is_so { "yes" } else { "no" })
}

fn count(count: usize) -> Cell {
    Cell::Count(count as u64)
}

fn name(path: &str) -> Cell {
    text(path::name(path))
}

fn size(book: &Book, path: &str) -> Cell {
    Cell::Size(book.bytes(path).map_or(0, |data| data.len() as u64))
}

fn row(path: &str, place: Place, cells: impl Into<Vec<Cell>>) -> Row {
    Row { cells: cells.into(), path: path.to_string(), place }
}

/// What a report takes that only the window has.
#[derive(Default)]
struct Around {
    /// How many words each chapter has, and how many of them are wrong.
    words: HashMap<String, [usize; 2]>,
}

fn files_of(book: &Book, kinds: &[Kind]) -> Vec<String> {
    let listing = book.listing().into_iter().filter(|(kind, _)| kinds.contains(kind));
    listing.flat_map(|(_, files)| files).map(str::to_string).collect()
}

fn files(book: &Book) -> Rows {
    let known = book.meanings_known();
    let mut meanings: HashMap<String, &str> = HashMap::new();
    for meaning in book.meanings().into_iter().filter(|it| it.target.id.is_empty()) {
        if let Some((_, name)) = known.iter().find(|(code, _)| *code == meaning.code) {
            meanings.entry(meaning.target.path).or_insert(name);
        }
    }
    let listing = book.listing().into_iter().flat_map(|(_, files)| files);
    listing
        .map(|path| {
            let properties = book.package().item(path).map_or("", |item| &item.properties);
            let cells = [
                text(path::folder(path).trim_end_matches('/')),
                name(path),
                size(book, path),
                text(book.media_type(path)),
                meanings.get(path).map_or(Cell::Nothing, |name| Cell::Word(name)),
                text(properties),
            ];
            row(path, Place::File, cells)
        })
        .collect()
}

fn chapters(book: &Book, around: &Around) -> Rows {
    let chapter = |path: String| {
        let linked = book.linked(&path);
        let shows =
            |kinds: &[Kind]| count(linked.iter().filter(|(kind, _)| kinds.contains(kind)).count());
        let [words, wrong] = around.words.get(&path).copied().unwrap_or_default();
        let is_well = book.text(&path).is_some_and(|text| check(&text).is_empty());
        let cells = [
            name(&path),
            size(book, &path),
            count(words),
            count(wrong),
            shows(&[Kind::Image, Kind::Drawing]),
            shows(&[Kind::Video]),
            shows(&[Kind::Audio]),
            shows(&[Kind::Style]),
            said(is_well),
        ];
        row(&path, Place::File, cells)
    };
    book.all_chapters().into_iter().map(chapter).collect()
}

/// How big an image is, and whether it has colours.
pub(crate) type Measure = Option<(u32, u32, &'static str)>;

fn is_grey(picture: &DynamicImage) -> bool {
    use ColorType::{L8, L16, La8, La16};
    matches!(picture.color(), L8 | L16 | La8 | La16)
        || picture.to_rgb8().pixels().all(|it| it.0[0] == it.0[1] && it.0[1] == it.0[2])
}

pub(crate) fn measure(book: &Book, path: &str) -> Measure {
    let data = book.bytes(path)?;
    if book.kind(path) == Kind::Drawing {
        let drawing = resvg::usvg::Tree::from_data(&data, &drawing_options(book, path)).ok()?;
        let size = drawing.size().to_int_size();
        return Some((size.width(), size.height(), ""));
    }
    let picture =
        ImageReader::new(Cursor::new(&*data)).with_guessed_format().ok()?.decode().ok()?;
    let colours = if is_grey(&picture) { "Grayscale" } else { "Color" };
    Some((picture.width(), picture.height(), colours))
}

fn images(book: &Book) -> Rows {
    let files = files_of(book, &[Kind::Image, Kind::Drawing]);
    // Each has to be read whole, which takes its time.
    let hands = thread::available_parallelism().map_or(1, usize::from).min(8);
    let share = files.len().div_ceil(hands).max(1);
    let measures: Vec<Measure> = thread::scope(|scope| {
        let work = |files: &[String]| files.iter().map(|path| measure(book, path)).collect();
        let shares: Vec<_> = files
            .chunks(share)
            .map(|files| (files.len(), scope.spawn(move || work(files))))
            .collect();
        let done = |(length, hand): (usize, thread::ScopedJoinHandle<Vec<Measure>>)| {
            hand.join().unwrap_or_else(|_| vec![None; length])
        };
        shares.into_iter().flat_map(done).collect()
    });
    let uses = book.uses();
    let image = |(path, measure): (&String, Measure)| {
        let mut cells =
            vec![name(path), size(book, path), count(uses.get(path).copied().unwrap_or(0))];
        cells.extend(match measure {
            Some((width, height, colours)) => {
                let pixels = u64::from(width) * u64::from(height);
                let colours = if colours.is_empty() { Cell::Nothing } else { Cell::Word(colours) };
                [
                    Cell::Number(width.into()),
                    Cell::Number(height.into()),
                    Cell::Number(pixels),
                    colours,
                ]
            }
            None => [const { Cell::Nothing }; 4],
        });
        row(path, Place::File, cells)
    };
    files.iter().zip(measures).map(image).collect()
}

fn styles(book: &Book) -> Rows {
    let uses = book.uses();
    let style = |path: String| {
        let cells = [name(&path), size(book, &path), count(uses.get(&path).copied().unwrap_or(0))];
        row(&path, Place::File, cells)
    };
    files_of(book, &[Kind::Style]).into_iter().map(style).collect()
}

fn classes(book: &Book) -> Rows {
    let class = |it: studio_book::ClassUse| {
        let (selector, found) = match &it.style {
            Some((path, selector)) => (text(selector), name(path)),
            None => (Cell::Nothing, Cell::Nothing),
        };
        let cells = [name(&it.path), text(&it.element), text(&it.class), selector, found];
        row(&it.path, Place::At(it.at), cells)
    };
    book.classes().into_iter().map(class).collect()
}

fn selectors(book: &Book) -> Rows {
    let selector = |it: studio_book::SelectorUse| {
        let user = match &it.user {
            User::Nobody => Cell::Nothing,
            User::File(path) => name(path),
            User::Unknown => Cell::Word("*** Selector Parse Error ***"),
        };
        row(&it.path, Place::At(it.at), [name(&it.path), text(&it.selector), user])
    };
    book.selectors().into_iter().map(selector).collect()
}

fn links(book: &Book) -> Rows {
    let link = |it: studio_book::Anchor| {
        let shown = |path: &str| {
            if book.contains(path) { name(path) } else { text(path) }
        };
        let mut cells = vec![
            name(&it.path),
            Cell::Number(it.line as u64),
            text(&it.id),
            text(&it.text),
            shown(&it.target.path),
            text(&it.target.id),
            it.is_whole.map_or(Cell::Word("n/a"), said),
        ];
        cells.extend(match &it.back {
            Some(back) => [
                text(&back.text),
                shown(&back.target.path),
                text(&back.target.id),
                said(back.is_match),
            ],
            None => [const { Cell::Nothing }; 4],
        });
        row(&it.path, Place::At(it.at), cells)
    };
    book.anchors().into_iter().map(link).collect()
}

fn letters(book: &Book) -> Rows {
    let letter = |(letter, times): (char, usize)| {
        let code = letter as u32;
        let (entity, name) = characters::named(letter).unwrap_or_default();
        let cells = [
            text(&letter.to_string()),
            Cell::Number(code.into()),
            text(&format!("{code:X}")),
            text(entity),
            if name.is_empty() { Cell::Nothing } else { Cell::Word(name) },
            count(times),
        ];
        row("", Place::Letter(letter), cells)
    };
    book.characters().into_iter().map(letter).collect()
}

/// What the core is asked to say of the chess of the book.
fn chess_request(book: &Book) -> Value {
    let size = |path: &str| book.bytes(path).map_or(0, |data| data.len());
    let files = book.paths().map(|path| json!({"bookpath": path, "bytes": size(path)}));
    json!({
        "documents": texts(book, Kind::Chapter),
        "stylesheets": texts(book, Kind::Style),
        "files": files.collect::<Vec<_>>(),
    })
}

/// The four tables of what the core says, and a line that sums it up.
pub fn read_chess(reply: &Value, words: &Words) -> (Vec<(Which, Rows)>, String) {
    let number =
        |value: &Value, key: &str| Cell::Number(value.integer(key, 0).try_into().unwrap_or(0));
    let counted =
        |value: &Value, key: &str| Cell::Count(value.integer(key, 0).try_into().unwrap_or(0));
    let sized =
        |value: &Value, key: &str| Cell::Size(value.integer(key, 0).try_into().unwrap_or(0));
    let own = |value: &Value, key: &str| Cell::Text(value.text(key));
    let games = reply.list("games").iter().map(|it| {
        let path = it.text("bookpath");
        let texts = ["white", "black", "result", "eco", "event"].map(|key| own(it, key));
        let mut cells = vec![number(it, "number")];
        cells.extend(texts);
        cells.extend([counted(it, "moves"), counted(it, "diagrams"), name(&path)]);
        row(&path, Place::File, cells)
    });
    let diagrams = reply.list("diagrams").iter().map(|it| {
        let user = it.texts("used_in").into_iter().next().unwrap_or_default();
        let cells = [
            own(it, "fen"),
            own(it, "mode"),
            counted(it, "uses"),
            sized(it, "bytes"),
            own(it, "href"),
        ];
        row(&user, if user.is_empty() { Place::Nowhere } else { Place::File }, cells)
    });
    let notation = reply.list("notation").iter().map(|it| {
        let nag = it.field("nag");
        let nag =
            if nag.is_null() { "—".to_string() } else { format!("${}", it.integer("nag", 0)) };
        row("", Place::Nowhere, [own(it, "symbol"), Cell::Text(nag), counted(it, "count")])
    });
    let fonts = reply.list("fonts").iter().map(|it| {
        let path = it.text("href");
        let cells = [
            own(it, "family"),
            said(it.flag("used")),
            said(it.flag("embedded")),
            sized(it, "bytes"),
            text(&path),
        ];
        row(&path, if path.is_empty() { Place::Nowhere } else { Place::File }, cells)
    });
    let tables = vec![
        (Which::Games, games.collect()),
        (Which::Diagrams, diagrams.collect()),
        (Which::Notation, notation.collect()),
        (Which::Fonts, fonts.collect()),
    ];
    let languages = reply.texts("notation_languages").join(", ");
    let size = Cell::Size(reply.integer("total_diagram_bytes", 0).try_into().unwrap_or(0));
    let said = words
        .with(
            "%1 game(s), %2 distinct diagram(s) totalling %3. Notation: %4.",
            &reply.list("games").len().to_string(),
        )
        .replace("%2", &reply.list("diagrams").len().to_string())
        .replace("%3", &format!("{} KB", size.show(words)))
        .replace(
            "%4",
            if languages.is_empty() { words.get("mixed languages") } else { &languages },
        );
    (tables, said)
}

/// What the work on a report comes to.
pub enum Done {
    Rows(Rows),
    Chess(Value),
}

pub type Work = Job<Result<Done, String>>;

fn build(which: Which, book: &Book, around: &Around) -> Rows {
    match which {
        Which::Files => files(book),
        Which::Chapters => chapters(book, around),
        Which::Images => images(book),
        Which::Styles => styles(book),
        Which::Classes => classes(book),
        Which::Selectors => selectors(book),
        Which::Links => links(book),
        Which::Characters => letters(book),
        // The core makes these, and the window the last.
        Which::Games | Which::Diagrams | Which::Notation | Which::Fonts | Which::Searches => {
            Rows::new()
        }
    }
}

/// What a report begins with: its rows, or the work that will give them.
pub enum Begun {
    Rows(Rows),
    Work(Work),
}

impl Studio {
    pub(crate) fn begin_report(&mut self, ctx: &Context, which: Which) -> Result<Begun, String> {
        if which == Which::Searches {
            return self.count_searches().map(Begun::Rows);
        }
        let Some(book) = self.book().cloned() else { return Ok(Begun::Rows(Rows::new())) };
        if which.is_chess() {
            let work = Job::start(ctx, move |teller| {
                teller.tell(ask("book_report", &chess_request(&book)).map(Done::Chess));
            });
            return Ok(Begun::Work(work));
        }
        let mut around = Around::default();
        if which == Which::Chapters {
            let language = language(&book);
            for path in book.all_chapters() {
                let text = book.text(&path).unwrap_or_default();
                let words = self.speller.words(&text, &language).len();
                let wrong = self.speller.wrong(&text, &language).len();
                around.words.insert(path, [words, wrong]);
            }
        }
        Ok(Begun::Work(Job::start(ctx, move |teller| {
            teller.tell(Ok(Done::Rows(build(which, &book, &around))));
        })))
    }

    /// How many times each saved search finds something, each where it looks.
    fn count_searches(&mut self) -> Result<Rows, String> {
        let present = self.find.search();
        let rows = self.saved.of(Shelf::Searches).rows()?.clone();
        let entries = named(&rows).into_iter().filter(|(_, saved)| !saved.is_group);
        Ok(entries
            .map(|(name, saved)| {
                let [find, replacement, options] = &saved.texts;
                let mut search = present.clone();
                search.read_options(options);
                search.query.text.clone_from(find);
                search.replacement.clone_from(replacement);
                // One that cannot be read finds nothing, and does not hide the
                // others.
                let found = if find.is_empty() { Ok(0) } else { self.count_every(&search) };
                let found = found.map_or_else(Cell::Text, count);
                let cells = [text(&name), text(find), Cell::Word(search.scope.name()), found];
                row("", Place::Search(search), cells)
            })
            .collect())
    }

    /// Asks whether to take these selectors out, by their files and places.
    pub(crate) fn ask_to_drop(&mut self, selectors: Vec<(String, usize)>, names: &[String]) {
        let text = self.words.get("Are you sure you want to delete the styles listed below?");
        let text = format!("{text}{}", crate::browser::list(names));
        self.question = Some(Question::Drop { selectors, text });
    }

    pub(crate) fn drop_selectors(&mut self, ctx: &Context, selectors: &[(String, usize)]) {
        self.settle(ctx);
        let Some(open) = &mut self.open else { return };
        for (path, new) in open.book.without_selectors(selectors) {
            open.rewrite(&path, &new);
        }
        self.settle(ctx);
        self.status = self.words.with("Styles deleted: %1", &selectors.len().to_string());
    }

    /// Why what is not used cannot be told, if it cannot.
    fn hides_uses(&self) -> Option<String> {
        let broken = self.book().map_or(0, Book::broken);
        let said = "Chapters with mistakes in their code: %1. See Tools, Well-Formed Check EPUB.";
        (broken > 0).then(|| self.words.with(said, &broken.to_string()))
    }

    pub(crate) fn unused_media(&self) -> Result<Vec<String>, String> {
        match self.hides_uses() {
            Some(reason) => Err(reason),
            None => Ok(self.book().map(Book::unused_media).unwrap_or_default()),
        }
    }

    pub(crate) fn unused_selectors(&self) -> Result<Vec<SelectorUse>, String> {
        match self.hides_uses() {
            Some(reason) => Err(reason),
            None => Ok(self.book().map(Book::unused_selectors).unwrap_or_default()),
        }
    }

    pub(crate) fn delete_unused_media(&mut self) -> Result<(), String> {
        let unused = self.unused_media()?;
        if unused.is_empty() {
            return Err(self.words.get("There are no unused image, video or audio files.").into());
        }
        self.ask_to_delete(unused);
        Ok(())
    }

    pub(crate) fn delete_unused_selectors(&mut self) -> Result<(), String> {
        let unused = self.unused_selectors()?;
        if unused.is_empty() {
            return Err(self.words.get("There are no unused stylesheet selectors.").into());
        }
        let names: Vec<String> =
            unused.iter().map(|it| format!("{}: {}", path::name(&it.path), it.selector)).collect();
        self.ask_to_drop(unused.into_iter().map(|it| (it.path, it.at)).collect(), &names);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPF: &str = r#"<package version="3.0"><metadata/><manifest>
        <item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>
        <item id="n" href="n.xhtml" media-type="application/xhtml+xml" properties="nav"/>
        <item id="f" href="F/f.png" media-type="image/png"/>
        <item id="s" href="F/s.svg" media-type="image/svg+xml"/></manifest>
        <spine><itemref idref="a"/></spine></package>"#;

    fn book() -> Book {
        let mut png = Vec::new();
        let picture = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(3, 2, [9, 9, 9].into()));
        picture.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let nav = "<html><body><nav epub:type='landmarks'><ol><li>\
            <a epub:type='cover' href='a.xhtml'>c</a></li></ol></nav></body></html>";
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='4'/>";
        let files: [(&str, &[u8]); 5] = [
            ("livro.opf", OPF.as_bytes()),
            ("a.xhtml", b"<html><body><img src='F/f.png'/>\xc3\xa9</body></html>"),
            ("n.xhtml", nav.as_bytes()),
            ("F/f.png", &png),
            ("F/s.svg", svg.as_bytes()),
        ];
        Book::new(files.map(|(path, data)| (path.into(), data.into())).into())
    }

    fn show(which: Which) -> Vec<String> {
        let rows = build(which, &book(), &Around::default());
        assert!(rows.iter().all(|row| row.cells.len() == which.columns().len()));
        let words = Words::default();
        let show = |row: &Row| row.cells.iter().map(|it| it.show(&words)).collect::<Vec<_>>();
        rows.iter().map(|row| show(row).join("|")).collect()
    }

    #[test]
    fn the_files_are_told_with_what_they_are() {
        let files = show(Which::Files);
        assert!(
            files.contains(&"|a.xhtml|0.05|application/xhtml+xml|Cover|".to_string()),
            "{files:?}"
        );
        assert!(files.iter().any(|it| it.starts_with("F|s.svg|0.06|image/svg+xml||")));
        assert_eq!(show(Which::Chapters)[0], "a.xhtml|0.05|0|0|1|0|0|0|no");
    }

    #[test]
    fn the_images_are_measured() {
        let images = show(Which::Images);
        assert!(images[0].starts_with("f.png|") && images[0].ends_with("|1|3|2|6|Grayscale"));
        assert!(images[1].starts_with("s.svg|") && images[1].ends_with("|0|8|4|32|"));
    }

    #[test]
    fn a_letter_has_the_name_of_its_entity() {
        let letters = show(Which::Characters);
        assert!(letters.iter().any(|it| it.starts_with("é|233|E9|&eacute;|")), "{letters:?}");
    }

    #[test]
    fn the_chess_of_the_book_is_told_by_the_core() {
        let reply = ask("book_report", &chess_request(&book())).unwrap();
        let (tables, said) = read_chess(&reply, &Words::default());
        assert_eq!(tables.len(), 4);
        for (which, rows) in &tables {
            assert!(rows.iter().all(|row| row.cells.len() == which.columns().len()), "{which:?}");
        }
        assert!(said.starts_with("0 game(s), 0 distinct"), "{said}");
    }
}
