//! What puts the code of the book right: the check, the repair, and the page
//! that has the style sheets validated.

use eframe::egui::{Context, OpenUrl};
use studio_book::{Book, Kind, Mending, path};

use crate::Studio;
use crate::dialogs::{Flaws, Opened};
use crate::lang::Words;

/// Who says whether a style sheet is well written.
const VALIDATOR: &str = "https://jigsaw.w3.org/css-validator/validator";

impl Studio {
    pub(crate) fn check_code(&mut self) {
        let dialog = self.book().map(|book| Flaws::new(book, &self.words));
        self.dialog = dialog.map(Opened::new);
    }

    /// Writes the chapters again as what a browser makes of them. Each can be
    /// undone in its editor.
    pub(crate) fn mend(&mut self, ctx: &Context, mending: Mending) {
        let Some(open) = &mut self.open else { return };
        let mended = open.book.mended(mending, &self.preferences.entities);
        for (path, new) in &mended {
            open.rewrite(path, new);
        }
        open.settle(ctx.input(|input| input.time));
        self.status = match mended.len() {
            0 => self.words.get("There was nothing to change in the chapters.").into(),
            count => self.words.with("Chapters changed: %1", &count.to_string()),
        };
    }

    /// Does so with the chapter in sight.
    pub(crate) fn mend_this(&mut self, ctx: &Context, mending: Mending) {
        let Some(open) = &mut self.open else { return };
        let Some(path) = open.active_path().map(str::to_string) else { return };
        let new = open.book.mended_one(&path, mending, &self.preferences.entities);
        if let Some(new) = &new {
            open.rewrite(&path, new);
            open.settle(ctx.input(|input| input.time));
        }
        self.back_to_text = true;
        self.say(match new {
            Some(_) => "The chapter was mended.",
            None => "There was nothing to change in the chapter.",
        });
    }

    /// Does so only with the ones that no reader can show, and says how many
    /// they were.
    pub(crate) fn mend_broken(&mut self) -> usize {
        let Some(open) = &mut self.open else { return 0 };
        let mended = open.book.mended_broken(&self.preferences.entities);
        for (path, new) in &mended {
            open.rewrite(path, new);
        }
        // Nothing is being typed that the page would have to wait for.
        open.settle(0.0);
        mended.len()
    }

    /// Mends them if the user has it done now, and says so.
    pub(crate) fn mend_if(&mut self, is_wanted: bool) {
        let count = if is_wanted { self.mend_broken() } else { 0 };
        if count > 0 {
            let said = self.words.with("Chapters mended: %1", &count.to_string());
            self.status = format!("{} {said}", self.status).trim().to_string();
        }
    }

    /// What is said after something of the chapters no reader can show.
    pub(crate) fn warn_of_broken(&mut self) {
        let broken = self.book().map_or(0, Book::broken);
        if broken > 0 {
            let said =
                "Chapters with mistakes in their code: %1. See Tools, Well-Formed Check EPUB.";
            let said = self.words.with(said, &broken.to_string());
            self.status = format!("{} {said}", self.status).trim().to_string();
        }
    }

    /// Opens a page in the browser from which the user can send each style
    /// sheet to be validated.
    pub(crate) fn validate_styles(&mut self, ctx: &Context) -> Result<(), String> {
        let Some(book) = self.book() else { return Ok(()) };
        let Some(page) = page(book, &self.words, &self.preferences.css_levels) else {
            let nothing = "This EPUB does not contain any CSS stylesheets to validate.";
            return Err(self.words.get(nothing).into());
        };
        let name = format!("chessbook-studio-css-{}.html", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, page).map_err(|error| format!("{}: {error}", path.display()))?;
        ctx.open_url(OpenUrl::new_tab(address(&path.to_string_lossy())));
        Ok(())
    }
}

/// The address of a file of this machine.
pub fn address(path: &str) -> String {
    // The colon of a drive is no escape.
    let path = path::encode(&path.replace('\\', "/")).replacen("%3A", ":", 1);
    format!("file://{}{path}", if path.starts_with('/') { "" } else { "/" })
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The page, with a form for each style sheet, if there is one.
fn page(book: &Book, words: &Words, levels: &[String; 2]) -> Option<String> {
    let profile = &levels[usize::from(book.package().version.starts_with('3'))];
    let form = |path: &str| {
        let text = book.text(path)?;
        Some(format!(
            "<form action=\"{VALIDATOR}\" method=\"post\" enctype=\"multipart/form-data\" \
             target=\"_blank\">\n<input type=\"hidden\" name=\"profile\" value=\"{profile}\">\n\
             <input type=\"hidden\" name=\"warning\" value=\"0\">\n\
             <textarea name=\"text\" hidden>\n{}</textarea>\n\
             <p><button>{}</button></p>\n</form>\n",
            escape(&text),
            escape(path),
        ))
    };
    let sheets = book.paths().filter(|path| book.kind(path) == Kind::Style);
    let forms: String = sheets.filter_map(form).collect();
    let title = escape(words.get("Validate Stylesheets With W3C"));
    let notice = "Each button sends that style sheet to the validator of the W3C, on the internet.";
    let notice = escape(words.get(notice));
    (!forms.is_empty()).then(|| {
        format!(
            "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{title}</title>\n\
             </head>\n<body>\n<h1>{title}</h1>\n<p>{notice}</p>\n{forms}</body>\n</html>\n"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_has_a_form_for_each_style_sheet_and_sends_nothing_by_itself() {
        let book = |version: &str, sheets: &[(&str, &str)]| {
            let opf = format!("<package version='{version}'/>");
            let files = sheets.iter().copied().chain([("livro.opf", opf.as_str())]);
            Book::new(files.map(|(path, data)| (path.into(), data.into())).collect())
        };
        let levels = ["css21", "css3"].map(String::from);
        let sheets = [("a.css", "p{content:'</textarea>'}"), ("O/b&c.css", "")];
        let page = page(&book("3.0", &sheets), &Words::default(), &levels).unwrap();
        assert_eq!(page.matches("<form ").count(), 2);
        assert!(page.contains("\np{content:'&lt;/textarea&gt;'}</textarea>"));
        assert!(page.contains("<button>O/b&amp;c.css</button>") && page.contains("\"css3\""));
        assert!(!page.contains("<script"));
        let old = super::page(&book("2.0", &sheets), &Words::default(), &levels).unwrap();
        assert!(old.contains("\"css21\""));
        assert_eq!(super::page(&book("3.0", &[]), &Words::default(), &levels), None);
    }

    #[test]
    fn a_file_has_an_address() {
        assert_eq!(address("C:\\Meus é\\a#b.html"), "file:///C:/Meus%20%C3%A9/a%23b.html");
        assert_eq!(address("/tmp/a.html"), "file:///tmp/a.html");
    }
}
