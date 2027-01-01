//! What a book gives away: its games, and itself as HTML.

use std::path::{Component, Path, PathBuf};

use eframe::egui::{Context, Grid, Ui};
use serde::{Deserialize, Serialize};
use sigil_chess::core::desk::join_pgn;
use sigil_chess::json::{Value, json};
use sigil_chess::layout::epub::Files;
use sigil_chess::layout::export::{Assets, assemble, count_sections, html_folder};
use studio_book::{Book, Built, escape, path};

use super::game::is_pgn;
use super::settings::{check, choose, row};
use crate::dialogs::{Dialog, Opened};
use crate::lang::Words;
use crate::print::Paper;
use crate::{Ask, Question, Studio};

/// The book as the core takes one: its files under `OEBPS/`, with a package
/// document that says no more than the order of the chapters.
fn files_of(book: &Book) -> Files {
    let root = root(book);
    let mut files = Files::new();
    let is_wanted = |path: &&str| {
        *path != "mimetype" && !path.starts_with("META-INF/") && Some(*path) != book.opf()
    };
    for path in book.paths().filter(is_wanted) {
        if let Some(data) = book.bytes(path) {
            files.insert(place(root, path), data.to_vec());
        }
    }
    let (mut items, mut order) = (String::new(), String::new());
    for (index, path) in book.package().spine.iter().enumerate() {
        let href = path.strip_prefix(root).unwrap_or(path).replace('&', "&amp;");
        items += &format!("<item id=\"c{index}\" href=\"{}\"/>\n", href.replace('"', "&quot;"));
        order += &format!("<itemref idref=\"c{index}\"/>\n");
    }
    let package = format!("<package><manifest>{items}</manifest><spine>{order}</spine></package>");
    files.insert("OEBPS/content.opf".into(), package.into_bytes());
    files
}

/// The folder of the book that goes as `OEBPS/`.
fn root(book: &Book) -> &str {
    let root = path::folder(book.opf().unwrap_or_default());
    // One that keeps files above its package document goes as it is.
    let is_inside = |path: &str| path.starts_with(root) || path.starts_with("META-INF/");
    if book.paths().all(|path| is_inside(path) || path == "mimetype") { root } else { "" }
}

fn place(root: &str, path: &str) -> String {
    format!("OEBPS/{}", path.strip_prefix(root).unwrap_or(path))
}

fn language(book: &Book) -> String {
    let entries = book.metadata().unwrap_or_default();
    let language = entries.into_iter().find(|entry| entry.name == "dc:language");
    language.map_or("en".into(), |entry| entry.value)
}

/// The files of a book as a website, whose first page is `index.html`.
fn site(book: &Book) -> Files {
    let package = book.package();
    let files = files_of(book);
    let mut site = html_folder(&files, &package.title, &language(book));
    if !site.contains_key("index.html") {
        // The contents are not where the books of the core have them.
        let first = package.nav().map(str::to_string).or(package.spine.first().cloned());
        let first = first.and_then(|path| {
            let is_it = |name: &&String| path.ends_with(name.as_str());
            site.keys().filter(is_it).max_by_key(|name| name.len()).cloned()
        });
        if let Some(first) = first {
            let first = path::encode(&first);
            let page = format!(
                "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"/>\
                 <meta http-equiv=\"refresh\" content=\"0; url={first}\"/></head>\
                 <body><p><a href=\"{first}\">{first}</a></p></body></html>\n"
            );
            site.insert("index.html".into(), page.into_bytes());
        }
    }
    site
}

/// A book as one page with everything inside it.
pub fn page_of(book: &Book) -> String {
    assemble(&files_of(book), &book.package().title, &language(book), true, Assets::Inline).0
}

/// The sizes of paper, in millimetres.
const PAPERS: [(&str, &str, [f32; 2]); 6] = [
    ("a4", "A4 (21 × 29.7 cm)", [210.0, 297.0]),
    ("a5", "A5 (14.8 × 21 cm)", [148.0, 210.0]),
    ("b5", "B5 (17.6 × 25 cm)", [176.0, 250.0]),
    ("16x23", "Book (16 × 23 cm)", [160.0, 230.0]),
    ("letter", "Letter (8.5 × 11 in)", [215.9, 279.4]),
    ("6x9", "Book (6 × 9 in)", [152.4, 228.6]),
];

/// What is at the beginning of the chapters that are on a new page.
const APART: &str = "studio-new-page";

/// What a place without a heading has for the table of contents.
const BOOKMARK: &str = "studio-bookmark";

/// How the PDF of a book is.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Sheet {
    paper: String,
    is_numbered: bool,
    /// Whether each chapter begins on a page of its own.
    is_apart: bool,
    opens: bool,
}

impl Default for Sheet {
    fn default() -> Sheet {
        Sheet { paper: "a4".into(), is_numbered: true, is_apart: true, opens: true }
    }
}

impl Sheet {
    fn size(&self) -> [f32; 2] {
        let known = PAPERS.iter().find(|(id, ..)| *id == self.paper);
        known.unwrap_or(&PAPERS[0]).2
    }

    /// Has each chapter but the first begin on a new page, if they are to, and
    /// what is in the table of contents be a bookmark.
    fn prepare(&self, book: &Book, files: &mut Files) {
        let root = root(book);
        let bookmark = |title: &str, depth: usize| {
            // The title of the book is above them all.
            let level = (depth + 2).min(6);
            let title = escape(title);
            format!(
                "<span class=\"{BOOKMARK}\" role=\"heading\" aria-level=\"{level}\">{title}</span>"
            )
        };
        for (path, text) in book.marked(bookmark) {
            files.insert(place(root, &path), text.into_bytes());
        }
        let spine = book.package().spine.iter().skip(1).filter(|_| self.is_apart);
        for path in spine {
            let Some(data) = files.get_mut(&place(root, path)) else { continue };
            let text = String::from_utf8_lossy(data);
            let body = text.find("<body").and_then(|at| Some(at + text[at..].find('>')? + 1));
            if let Some(body) = body {
                let (before, after) = text.split_at(body);
                *data = format!("{before}<div class=\"{APART}\"></div>{after}").into_bytes();
            }
        }
    }

    /// `page` on this paper, whatever the styles of the book say of it.
    fn dress(&self, page: &str) -> String {
        let [width, height] = self.size();
        // As wide as in the styles of our books, and less on a smaller paper.
        let side = if width > 200.0 { 16 } else { 13 };
        let style = format!(
            "<style>@page{{size:{width}mm {height}mm !important;\
             margin:{}mm {side}mm {}mm !important}}\
             h1,h2,h3,h4,h5,h6{{break-after:avoid}}.{APART}{{break-before:page}}\
             .{BOOKMARK}{{position:absolute;font-size:1px;color:transparent}}</style></head>",
            side + 2,
            side + 4,
        );
        page.replacen("</head>", &style, 1)
    }

    /// What `Page.printToPDF` takes.
    fn options(&self) -> Value {
        json!({
            "preferCSSPageSize": true,
            // The squares of a board may be one.
            "printBackground": true,
            "displayHeaderFooter": self.is_numbered,
            "headerTemplate": "<span></span>",
            "footerTemplate": "<div style='width:100%;text-align:center;font:8pt serif'>\
                               <span class='pageNumber'></span></div>",
            "generateTaggedPDF": true,
            "generateDocumentOutline": true,
            "transferMode": "ReturnAsStream",
        })
    }
}

struct Pdf {
    sheet: Sheet,
}

impl Dialog for Pdf {
    fn title(&self) -> &'static str {
        "Save Book as PDF"
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some("Save...")
    }

    fn width(&self) -> f32 {
        420.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        let sheet = &mut self.sheet;
        Grid::new("pdf").num_columns(2).show(ui, |ui| {
            row(ui, words, "Paper:", |ui| {
                let papers = PAPERS.iter().map(|(id, name, _)| (*id, *name));
                choose(ui, words, "paper", &mut sheet.paper, papers)
            });
        });
        check(ui, words, true, &mut sheet.is_numbered, "Number the pages");
        check(ui, words, true, &mut sheet.is_apart, "Begin each chapter on a new page");
        check(ui, words, true, &mut sheet.opens, "Open the PDF when it is ready");
        ui.weak(
            words.get("The headings and the table of contents become the bookmarks of the PDF."),
        );
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if studio.is_writing_pdf() {
            let said = "A PDF is being written. Wait for it to be ready.";
            return Err(studio.words.get(said).into());
        }
        studio.chess.sheet = self.sheet.clone();
        let place = (studio.ask)(&studio.words, Ask::Export(&studio.name_as("pdf"))).pop();
        let (Some(path), Some((page, beside))) = (place, studio.printed(Some(&self.sheet))) else {
            return Ok(());
        };
        let Sheet { opens, .. } = self.sheet;
        let file = Paper { path, options: self.sheet.options(), opens };
        studio.write_sheet(ctx, self.sheet.dress(&page), beside, file);
        studio.say("Writing the PDF...");
        Ok(())
    }
}

/// Writes a file whole or not at all.
pub fn write_whole(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    let part = path.with_file_name(name);
    let done = std::fs::write(&part, data).and_then(|()| std::fs::rename(&part, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

fn write_site(folder: &Path, site: &Files) -> Result<(), String> {
    for (name, data) in site {
        let name = Path::new(name);
        // A name in a book is not to lead out of the folder.
        if !name.components().all(|part| matches!(part, Component::Normal(_))) {
            continue;
        }
        let path = folder.join(name);
        let parent = path.parent().unwrap_or(folder);
        std::fs::create_dir_all(parent)
            .and_then(|()| std::fs::write(&path, data))
            .map_err(|_| path.display().to_string())?;
    }
    Ok(())
}

impl Studio {
    /// The name of the book for a file of another kind.
    fn name_as(&self, extension: &str) -> PathBuf {
        self.present_path().with_extension(extension)
    }

    fn not_written(&mut self, path: &str) {
        self.question = Some(Question::Notice(self.words.with("Could not write %1.", path)));
    }

    /// Whether the book has chapters, which it is told about when it has none.
    fn has_chapters(&mut self) -> bool {
        let has_any = self.book().is_some_and(|book| count_sections(&files_of(book)) > 0);
        if !has_any {
            let said = "This book has nothing in its reading order to save.";
            self.question = Some(Question::Notice(self.words.get(said).to_string()));
        }
        has_any
    }

    pub(crate) fn export_pgn(&mut self) {
        let Some(book) = self.book() else { return };
        let games = book.paths().filter(|path| is_pgn(path));
        let games: Vec<String> =
            games.filter_map(|path| Some(book.text(path)?.to_string())).collect();
        if games.is_empty() {
            self.question = Some(Question::Notice(self.no_games()));
            return;
        }
        let Some(path) = (self.ask)(&self.words, Ask::Export(&self.name_as("pgn"))).pop() else {
            return;
        };
        let name = path.display().to_string();
        if write_whole(&path, join_pgn(&games).as_bytes()).is_ok() {
            let said = self.words.with("Wrote %1 game file(s) to %2.", &games.len().to_string());
            self.status = said.replace("%2", &name);
        } else {
            self.not_written(&name);
        }
    }

    pub(crate) fn export_page(&mut self) {
        if !self.has_chapters() {
            return;
        }
        let Some(path) = (self.ask)(&self.words, Ask::Export(&self.name_as("html"))).pop() else {
            return;
        };
        let Some(book) = self.book() else { return };
        let page = page_of(book);
        let name = path.display().to_string();
        if write_whole(&path, page.as_bytes()).is_ok() {
            let said = "Saved %1. Everything is inside it -- styles and diagrams both.";
            self.status = self.words.with(said, &name);
        } else {
            self.not_written(&name);
        }
    }

    /// The whole book as a page to be printed, or to be a PDF on that `sheet`, and
    /// what it wants beside it.
    fn printed(&self, sheet: Option<&Sheet>) -> Option<(String, Vec<Built>)> {
        let book = self.book()?;
        let package = book.package();
        let mut files = files_of(book);
        if let Some(sheet) = sheet {
            sheet.prepare(book, &mut files);
        }
        let (page, beside) =
            assemble(&files, &package.title, &language(book), true, Assets::Beside);
        Some((page, beside.into_iter().collect()))
    }

    /// Asks how the PDF is to be. Where only the system can write one, has the
    /// user print the whole book.
    pub(crate) fn export_pdf(&mut self, ctx: &Context) {
        if !self.has_chapters() {
            return;
        }
        if cfg!(windows) {
            self.dialog = Some(Opened::new(Pdf { sheet: self.chess.sheet.clone() }));
        } else if let Some((page, beside)) = self.printed(None) {
            self.print_sheet(ctx, page, beside);
            self.say("To have a PDF, choose to save as PDF in the dialog to print.");
        }
    }

    pub(crate) fn export_folder(&mut self) {
        if !self.has_chapters() {
            return;
        }
        let Some(folder) = (self.ask)(&self.words, Ask::Folder).pop() else { return };
        let is_empty = std::fs::read_dir(&folder).map_or(true, |mut files| files.next().is_none());
        if is_empty {
            return self.write_folder(&folder);
        }
        let said = "%1 is not empty.\n\nFiles with the same names will be replaced. Continue?";
        let text = self.words.with(said, &folder.display().to_string());
        self.question = Some(Question::Fill { folder, text });
    }

    pub(crate) fn write_folder(&mut self, folder: &Path) {
        let Some(book) = self.book() else { return };
        match write_site(folder, &site(book)) {
            Ok(()) => {
                let said = "Saved into %1. Open index.html to read it.";
                self.status = self.words.with(said, &folder.display().to_string());
            }
            Err(path) => self.not_written(&path),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A book that is not laid out as those of the core.
    fn book() -> Book {
        let opf = "<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\">\
                   <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
                   <dc:title>L&amp;G</dc:title><dc:language>pt</dc:language></metadata><manifest>\
                   <item media-type=\"application/xhtml+xml\" href=\"b.xhtml\" id=\"b\"/>\
                   <item media-type=\"application/xhtml+xml\" href=\"t/a.xhtml\" id=\"a\"/>\
                   </manifest><spine><itemref idref=\"a\"/><itemref idref=\"b\"/></spine></package>";
        let container = "<container><rootfiles><rootfile full-path=\"ops/p.opf\"/></rootfiles>\
                         </container>";
        Book::of([
            ("META-INF/container.xml".to_string(), container.as_bytes().to_vec()),
            ("ops/p.opf".into(), opf.as_bytes().to_vec()),
            ("ops/b.xhtml".into(), b"<html><body><p>dois</p></body></html>".to_vec()),
            ("ops/t/a.xhtml".into(), b"<html><body><p>um</p></body></html>".to_vec()),
        ])
    }

    #[test]
    fn the_chapters_of_any_book_come_in_their_order() {
        let files = files_of(&book());
        assert_eq!(count_sections(&files), 2);
        let (page, _) = assemble(&files, "x", "pt", true, Assets::Inline);
        assert!(page.find("um").unwrap() < page.find("dois").unwrap());
    }

    #[test]
    fn a_site_always_has_a_first_page() {
        let site = site(&book());
        let index = String::from_utf8(site["index.html"].clone()).unwrap();
        assert!(index.contains("url=t/a.xhtml"), "{index}");
        assert!(site.contains_key("b.xhtml") && !site.keys().any(|name| name.ends_with(".opf")));
    }

    #[test]
    fn a_pdf_is_on_the_paper_that_was_chosen() {
        let sheet = Sheet { paper: "a5".into(), ..Sheet::default() };
        let (page, _) = assemble(&files_of(&book()), "x", "pt", true, Assets::Beside);
        let page = sheet.dress(&page);
        let ours = page.find("size:148mm 210mm").unwrap();
        assert!(ours > page.find("size: A4").unwrap() && ours < page.find("<body").unwrap());
        // One that is no longer there is the usual one.
        assert_eq!(Sheet { paper: "x".into(), ..sheet }.size(), [210.0, 297.0]);
    }

    #[test]
    fn what_only_the_contents_name_is_a_bookmark() {
        let mut book = book();
        let nav = "<html><body><nav epub:type=\"toc\"><ol><li><a href=\"../t/a.xhtml\">A &amp; B</a>\
                   </li></ol></nav></body></html>";
        let opf = book.text("ops/p.opf").unwrap().replace(
            "</manifest>",
            "<item id=\"n\" href=\"n/nav.xhtml\" properties=\"nav\" \
             media-type=\"application/xhtml+xml\"/></manifest>",
        );
        book = Book::of([
            (
                "META-INF/container.xml".to_string(),
                book.bytes("META-INF/container.xml").unwrap().to_vec(),
            ),
            ("ops/p.opf".into(), opf.into_bytes()),
            ("ops/n/nav.xhtml".into(), nav.as_bytes().to_vec()),
            ("ops/b.xhtml".into(), book.bytes("ops/b.xhtml").unwrap().to_vec()),
            ("ops/t/a.xhtml".into(), book.bytes("ops/t/a.xhtml").unwrap().to_vec()),
        ]);
        let mut files = files_of(&book);
        Sheet::default().prepare(&book, &mut files);
        let (page, _) = assemble(&files, "x", "pt", true, Assets::Beside);
        let mark = "role=\"heading\" aria-level=\"2\">A &amp; B</span><p>um</p>";
        assert!(page.contains(mark), "{page}");
        // The page of a website has none.
        assert!(!page_of(&book).contains(BOOKMARK));
    }

    #[test]
    fn each_chapter_but_the_first_begins_on_a_new_page() {
        let book = book();
        let mut files = files_of(&book);
        Sheet::default().prepare(&book, &mut files);
        let (page, _) = assemble(&files, "x", "pt", true, Assets::Beside);
        let mark = format!("<div class=\"{APART}\"></div>");
        assert_eq!(page.matches(&mark).count(), 1);
        assert!(page.contains(&format!("{mark}<p>dois</p>")), "{page}");
    }

    #[test]
    fn no_file_is_written_outside_the_folder() {
        let folder = std::env::temp_dir().join(format!("studio-{}-site", std::process::id()));
        let inside = folder.join("site");
        let files: Files =
            [("../fora.txt", "x"), ("a/b.txt", "y")].map(|(a, b)| (a.into(), b.into())).into();
        write_site(&inside, &files).unwrap();
        assert!(!folder.join("fora.txt").exists());
        assert_eq!(std::fs::read_to_string(inside.join("a/b.txt")).unwrap(), "y");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
