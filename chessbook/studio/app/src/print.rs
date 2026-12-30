//! The page of a chapter on paper, or the source of a file, both by the web
//! view.

use eframe::egui::Context;
use studio_book::escape;

use crate::Studio;
use crate::view::Pane;

/// Where the source is for the web view, which no file of a book is.
const PLACE: &str = "chessbook-studio-print/";

pub struct Printing {
    /// The name of the file and its text, or nothing to print the page.
    source: Option<(String, String)>,
    stage: Stage,
    /// What the user was at, for them to go on to something else.
    since: (u64, Option<String>),
}

#[derive(PartialEq)]
enum Stage {
    Asked,
    /// The web view is reading the source.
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
        let since = (open.book.revision(), open.page.clone());
        let source = if is_source {
            let Some(path) = open.active_path() else { return };
            Some((studio_book::path::name(path).to_string(), open.text(path).into_owned()))
        } else {
            if open.page.is_none() {
                return self.say("Open a chapter to see its page.");
            }
            None
        };
        self.printing = Some(Printing { source, stage: Stage::Asked, since });
        // The dialog is in the place of the page.
        self.focus(ctx, Pane::Page);
    }

    /// Goes on with what is being printed, and tells whether the web view is
    /// taken by it.
    pub(crate) fn go_on_printing(&mut self, ctx: &Context, window: &eframe::EmbeddedViews) -> bool {
        let (Some(printing), Some(open)) = (&mut self.printing, &self.open) else { return false };
        let present = (open.book.revision(), open.page.clone());
        if printing.since != present && printing.stage != Stage::Asked {
            self.end_printing();
            return false;
        }
        match (&printing.stage, &printing.source) {
            (Stage::Asked, Some((name, text))) => {
                self.preview.pages.lend(PLACE, "text/html", sheet(name, text));
                let done = self.preview.load(ctx, window, PLACE, "", present.0);
                printing.stage = Stage::Loading;
                if let Err(reason) = done {
                    self.printing = None;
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
            (Stage::Shown, source) => source.is_some(),
        }
    }

    /// Has the web view go back to the page.
    pub(crate) fn end_printing(&mut self) {
        if self.printing.take().is_some_and(|printing| printing.source.is_some()) {
            self.preview.forget();
        }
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
