//! The page of a chapter on paper, the source of a file, or the whole book, all
//! by the web view.

use eframe::egui::Context;
use studio_book::{Built, escape, media_type};

use crate::Studio;
use crate::view::Pane;

/// Where the source is for the web view, which no file of a book is.
const PLACE: &str = "chessbook-studio-print/";

pub struct Printing {
    /// A page of ours and the files it wants beside it, or nothing to print the
    /// one of the chapter.
    sheet: Option<(String, Vec<Built>)>,
    stage: Stage,
    /// What the user was at, for them to go on to something else.
    since: (u64, Option<String>),
}

#[derive(PartialEq)]
enum Stage {
    Asked,
    /// The web view is reading the sheet.
    Loading,
    /// The user has the dialog of the web view.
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
        self.begin_printing(ctx, sheet);
    }

    /// Prints a page that no file of the book is, with what it wants beside it.
    pub(crate) fn print_sheet(&mut self, ctx: &Context, page: String, beside: Vec<Built>) {
        self.begin_printing(ctx, Some((page, beside)));
    }

    fn begin_printing(&mut self, ctx: &Context, sheet: Option<(String, Vec<Built>)>) {
        let Some(open) = &self.open else { return };
        let since = (open.book.revision(), open.page.clone());
        self.printing = Some(Printing { sheet, stage: Stage::Asked, since });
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
        if printing.stage != Stage::Asked && (is_lost || printing.since != present) {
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
                if self.preview.print() {
                    printing.stage = Stage::Shown;
                }
                true
            }
            (Stage::Shown, sheet) => sheet.is_some(),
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

    #[test]
    fn a_source_is_a_page_that_shows_its_tags() {
        let page = sheet("a & b.xhtml", "<p>\n  &amp;</p>");
        assert!(page.contains("<title>a &amp; b.xhtml</title>"));
        assert!(page.contains("<pre>\n&lt;p&gt;\n  &amp;amp;&lt;/p&gt;</pre>"), "{page}");
    }
}
