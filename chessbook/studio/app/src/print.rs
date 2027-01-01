//! The page of a chapter on paper, the source of a file, or the whole book, all
//! by the web view.

use std::path::PathBuf;

use eframe::egui::Context;
use sigil_chess::json::Value;
use studio_book::{Built, escape, media_type};

use crate::chess::write_whole;
use crate::view::Pane;
use crate::{Question, Studio};

/// Where the source is for the web view, which no file of a book is.
const PLACE: &str = "chessbook-studio-print/";

pub struct Printing {
    /// A page of ours and the files it wants beside it, or nothing to print the
    /// one of the chapter.
    sheet: Option<(String, Vec<Built>)>,
    stage: Stage,
    /// The file it goes to, when it is not for the user to print.
    file: Option<Paper>,
    /// What the user was at, for them to go on to something else.
    since: (u64, Option<String>),
}

/// A PDF to be written.
pub struct Paper {
    pub path: PathBuf,
    /// What `Page.printToPDF` takes.
    pub options: Value,
    /// Whether the user is to see it then.
    pub opens: bool,
}

#[derive(PartialEq)]
enum Stage {
    Asked,
    /// The web view is reading the sheet.
    Loading,
    /// The user has the dialog of the web view, or the file is being written.
    Shown,
}

/// The source as a page with nothing else.
fn sheet(name: &str, text: &str) -> String {
    let (name, text) = (escape(name), escape(text));
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"/><title>{name}</title><style>\
         html{{background:white;color:black}}pre{{margin:0;font:10pt monospace;\
         white-space:pre-wrap;overflow-wrap:anywhere}}</style></head><body><pre>\n{text}</pre>\
         </body></html>"
    )
}

impl Studio {
    pub(crate) fn print(&mut self, ctx: &Context, is_source: bool) {
        self.settle(ctx);
        let Some(open) = &self.open else { return };
        let sheet = if is_source {
            let Some(path) = open.active_path() else { return };
            Some((sheet(studio_book::path::name(path), &open.text(path)), Vec::new()))
        } else {
            if open.page.is_none() {
                return self.say("Open a chapter to see its page.");
            }
            None
        };
        self.begin_printing(ctx, sheet, None);
    }

    /// Prints a page that no file of the book is, with what it wants beside it.
    pub(crate) fn print_sheet(&mut self, ctx: &Context, page: String, beside: Vec<Built>) {
        self.begin_printing(ctx, Some((page, beside)), None);
    }

    /// Writes it to a file instead.
    pub(crate) fn write_sheet(
        &mut self,
        ctx: &Context,
        page: String,
        beside: Vec<Built>,
        file: Paper,
    ) {
        self.begin_printing(ctx, Some((page, beside)), Some(file));
    }

    /// Whether a PDF is on its way, which nothing else is to take the web view from.
    pub(crate) fn is_writing_pdf(&self) -> bool {
        self.printing.as_ref().is_some_and(|printing| printing.file.is_some())
    }

    fn begin_printing(
        &mut self,
        ctx: &Context,
        sheet: Option<(String, Vec<Built>)>,
        file: Option<Paper>,
    ) {
        if self.is_writing_pdf() {
            return self.say("A PDF is being written. Wait for it to be ready.");
        }
        let Some(open) = &self.open else { return };
        let since = (open.book.revision(), open.page.clone());
        self.printing = Some(Printing { sheet, stage: Stage::Asked, file, since });
        // The dialog is in the place of the page.
        self.focus(ctx, Pane::Page);
    }

    /// Goes on with what is being printed, and tells whether the web view is
    /// taken by it.
    pub(crate) fn go_on_printing(&mut self, ctx: &Context, window: &eframe::EmbeddedViews) -> bool {
        let (Some(printing), Some(open)) = (&mut self.printing, &self.open) else { return false };
        let present = (open.book.revision(), open.page.clone());
        // Other colours are another web view, which does not have the sheet.
        let is_lost = printing.sheet.is_some() && !self.preview.shows(PLACE);
        // The file is of the book as it was, whatever the user does meanwhile.
        let goes_on = printing.file.is_none() && printing.since != present;
        if printing.stage != Stage::Asked && (is_lost || goes_on) {
            if self.is_writing_pdf() {
                self.say("The PDF was not written. Try again.");
            }
            self.end_printing();
            return false;
        }
        match (&printing.stage, &mut printing.sheet) {
            (Stage::Asked, Some((page, beside))) => {
                let pages = &self.preview.pages;
                pages.lend(PLACE, "text/html", std::mem::take(page).into_bytes());
                for (name, data) in std::mem::take(beside) {
                    pages.lend(&format!("{PLACE}{name}"), media_type(&name), data);
                }
                let done = self.preview.load(ctx, window, PLACE, "", present.0);
                printing.stage = Stage::Loading;
                if let Err(reason) = done {
                    self.end_printing();
                    self.status = self.words.with("The preview is not available: %1", &reason);
                }
                true
            }
            (Stage::Asked, None) => {
                // The page may have to be drawn first.
                let is_there =
                    present.1.is_some_and(|page| !self.preview.is_behind(&page, present.0));
                if is_there && self.preview.print() {
                    printing.stage = Stage::Shown;
                }
                false
            }
            (Stage::Loading, _) => {
                let begun = match &printing.file {
                    Some(file) => self.preview.write_pdf(ctx, &file.options),
                    None => self.preview.print(),
                };
                if begun {
                    printing.stage = Stage::Shown;
                }
                true
            }
            (Stage::Shown, sheet) => sheet.is_some(),
        }
    }

    /// Puts the PDF where it was asked for.
    pub(crate) fn take_pdf(&mut self, written: Result<Vec<u8>, String>) {
        let file = self.printing.as_mut().and_then(|printing| printing.file.take());
        self.end_printing();
        let Some(Paper { path, opens, .. }) = file else { return };
        let name = path.display().to_string();
        let done = written.and_then(|data| {
            let is_whole = data.starts_with(b"%PDF-");
            is_whole.then_some(data).ok_or_else(|| "%PDF-?".to_string())
        });
        let done =
            done.and_then(|data| write_whole(&path, &data).map_err(|error| error.to_string()));
        if let Err(reason) = done {
            let said = self.words.with("Could not write %1.", &name);
            self.question = Some(Question::Notice(format!("{said}\n\n{reason}")));
            return;
        }
        self.status = self.words.with("PDF saved to %1.", &name);
        if opens {
            // One that no program opens is there all the same.
            let _ = crate::outside::show(&path);
        }
    }

    /// Has the web view go back to the page.
    pub(crate) fn end_printing(&mut self) {
        if self.printing.take().is_some_and(|printing| printing.sheet.is_some()) {
            self.preview.forget();
            // It may be a whole book.
            self.preview.pages.take_back(PLACE);
        }
    }

    /// Whether the web view has something of ours to print, chapter or not.
    pub(crate) fn is_printing_sheet(&self) -> bool {
        self.printing.as_ref().is_some_and(|printing| printing.sheet.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window that waits for a PDF of its book.
    fn writing(path: &std::path::Path) -> Studio {
        let mut studio = Studio { words: crate::lang::Words::default(), ..Studio::default() };
        let options = Value::Null;
        let file = Some(Paper { path: path.into(), options, opens: false });
        let sheet = Some((String::new(), Vec::new()));
        let printing = Printing { sheet, stage: Stage::Shown, file, since: (0, None) };
        studio.printing = Some(printing);
        studio
    }

    #[test]
    fn a_pdf_goes_to_its_file_and_only_a_whole_one() {
        let path = std::env::temp_dir().join(format!("studio-{}.pdf", std::process::id()));
        let mut studio = writing(&path);
        assert!(studio.is_writing_pdf());
        studio.take_pdf(Err("parou".into()));
        assert!(!studio.is_writing_pdf() && !path.exists());
        let Some(Question::Notice(text)) = &studio.question else { panic!("it says nothing") };
        assert!(text.contains("Could not write") && text.ends_with("parou"), "{text}");
        writing(&path).take_pdf(Ok(Vec::new()));
        assert!(!path.exists());
        let mut studio = writing(&path);
        studio.take_pdf(Ok(b"%PDF-1.7".to_vec()));
        assert!(studio.question.is_none() && studio.status.starts_with("PDF saved to"));
        assert_eq!(std::fs::read(&path).unwrap(), b"%PDF-1.7");
        std::fs::remove_file(path).unwrap();
        // Nobody asked for this one.
        studio.take_pdf(Ok(b"%PDF-1.7".to_vec()));
    }

    #[test]
    fn a_source_is_a_page_that_shows_its_tags() {
        let page = sheet("a & b.xhtml", "<p>\n  &amp;</p>");
        assert!(page.contains("<title>a &amp; b.xhtml</title>"));
        assert!(page.contains("<pre>\n&lt;p&gt;\n  &amp;amp;&lt;/p&gt;</pre>"), "{page}");
    }
}
