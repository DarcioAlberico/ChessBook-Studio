//! What the user has new files and new books begin with, in the same files of
//! the folder of the settings that Sigil reads.

use studio_book::{Kind, Layout, mend, text};

use crate::{Studio, ini};

/// Where the design of every new book is, and what it is called there.
pub const DESIGN: &str = "sigil_empty_epub.ini";
/// What the user has the page wear over the styles of the book, which is one or
/// the other.
pub const PAGE_SHEETS: [&str; 2] = ["custom_preview_style.css", "custom_preview_style_alt.css"];

const SECTION: &str = "bookpaths";
const PATHS: &str = "empty_epub_bookpaths";

/// The layout that a file of settings says, if it says any.
pub fn read_design(source: &str) -> Option<Layout> {
    let mut paths = ini::list(source, PATHS);
    for path in &mut paths {
        *path = path.trim_start_matches('/').to_string();
    }
    paths.retain(|path| !path.is_empty());
    (!paths.is_empty()).then_some(Layout(paths))
}

pub fn write_design(layout: &Layout) -> String {
    ini::write_list(SECTION, PATHS, &layout.0)
}

impl Studio {
    /// The text of one of the user's files, if there is one.
    pub(crate) fn template(&self, name: &str) -> Option<String> {
        let data = std::fs::read(self.plugins.user.join(name)).ok()?;
        text::decode(&data).filter(|text| !text.trim().is_empty())
    }

    /// What a blank file of a kind has, if the user says.
    pub(crate) fn blank_text(&self, kind: Kind, is_epub3: bool) -> Option<String> {
        let version = if is_epub3 { 3 } else { 2 };
        match kind {
            Kind::Chapter => {
                let text = self.template(&format!("user-template{version}.xhtml"))?;
                Some(mend(&text, is_epub3))
            }
            Kind::Style => self.template(&format!("user-template{version}.css")),
            _ => None,
        }
    }

    /// The page of the cover, with Sigil's words where the image goes.
    pub(crate) fn cover_text(&self, is_epub3: bool) -> Option<String> {
        self.template(&format!("cover-template{}.xhtml", if is_epub3 { 3 } else { 2 }))
    }

    /// The style sheets there are for the page, with their names.
    pub(crate) fn page_sheets(&self) -> Vec<(&'static str, String)> {
        let sheets = PAGE_SHEETS.into_iter();
        sheets.filter_map(|name| Some((name, self.template(name)?))).collect()
    }

    /// How the user has every new book laid out.
    pub(crate) fn design(&self) -> Option<Layout> {
        read_design(&self.template(DESIGN)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_design_comes_back_as_it_was() {
        let layout = Layout(["Meu livro/a, b.opf", "é/marker.xhtml"].map(String::from).into());
        assert_eq!(read_design(&write_design(&layout)), Some(layout));
        assert_eq!(
            read_design("[bookpaths]\nempty_epub_bookpaths=/content.opf, Text/marker.xhtml\n"),
            Some(Layout(["content.opf", "Text/marker.xhtml"].map(String::from).into()))
        );
        assert_eq!(read_design("[outra]\na=b\n"), None);
    }
}
