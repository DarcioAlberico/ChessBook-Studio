//! What a book gives away: its games, and itself as HTML.

use std::path::{Component, Path, PathBuf};

use eframe::egui::Context;
use sigil_chess::core::desk::join_pgn;
use sigil_chess::layout::epub::Files;
use sigil_chess::layout::export::{Assets, assemble, count_sections, html_folder};
use studio_book::{Book, path};

use super::game::is_pgn;
use crate::{Ask, Question, Studio};

/// The book as the core takes one: its files under `OEBPS/`, with a package
/// document that says no more than the order of the chapters.
fn files_of(book: &Book) -> Files {
    let root = path::folder(book.opf().unwrap_or_default());
    // One that keeps files above its package document goes as it is.
    let is_inside = |path: &str| path.starts_with(root) || path.starts_with("META-INF/");
    let root =
        if book.paths().all(|path| is_inside(path) || path == "mimetype") { root } else { "" };
    let place = |path: &str| format!("OEBPS/{}", path.strip_prefix(root).unwrap_or(path));

    let mut files = Files::new();
    let is_wanted = |path: &&str| {
        *path != "mimetype" && !path.starts_with("META-INF/") && Some(*path) != book.opf()
    };
    for path in book.paths().filter(is_wanted) {
        if let Some(data) = book.bytes(path) {
            files.insert(place(path), data.to_vec());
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

    /// Has the user print the whole book, which every system also does to a PDF.
    pub(crate) fn export_pdf(&mut self, ctx: &Context) {
        if !self.has_chapters() {
            return;
        }
        let Some(book) = self.book() else { return };
        let title = &book.package().title;
        let (page, beside) =
            assemble(&files_of(book), title, &language(book), true, Assets::Beside);
        self.print_sheet(ctx, page, beside.into_iter().collect());
        self.say("To have a PDF, choose to save as PDF in the dialog to print.");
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
