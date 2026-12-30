//! What a part of a chapter is for who listens to the book: the roles, the tags
//! that may have each, and the clips with them already written.

use crate::lang::Words;

/// Sigil's, a line for each: how it is called, the role, the word for
/// `epub:type`, and what it is for.
const ROLES: &str = include_str!("aria_roles.txt");

/// Sigil's too, with "--" between them: the name and the code, and the text
/// after it. One that ends in "~" has no end of line.
const CLIPS: &str = include_str!("aria_clips.txt");

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Role {
    /// In English, as what it is for.
    pub name: &'static str,
    pub meaning: &'static str,
    code: &'static str,
    epub_type: &'static str,
}

pub fn roles() -> impl Iterator<Item = Role> {
    ROLES.lines().filter_map(|line| {
        let mut cells = line.split('\t');
        let mut next = || cells.next();
        Some(Role { name: next()?, code: next()?, epub_type: next()?, meaning: next()? })
    })
}

impl Role {
    /// The attributes that say it. Some roles are only a word of EPUB.
    pub fn attributes(&self) -> Vec<(&'static str, Option<&'static str>)> {
        let is_of_epub = self.code == self.epub_type;
        [("epub:type", self.epub_type), ("role", if is_of_epub { "" } else { self.code })]
            .into_iter()
            .filter(|(_, value)| !value.is_empty())
            .map(|(key, value)| (key, Some(value)))
            .collect()
    }

    /// The tags that may have it. HTML would let many others.
    pub fn tags(&self) -> &'static [&'static str] {
        match self.code {
            "doc-backlink" | "doc-biblioref" | "doc-glossref" | "doc-noteref" => &["a"],
            "doc-index" | "doc-pagelist" | "doc-toc" => &["section", "nav", "div"],
            "doc-dedication" | "doc-example" | "doc-glossary" | "doc-pullquote" => {
                &["section", "div", "aside", "p"]
            }
            "doc-footnote" => &["aside", "header", "footer", "div", "p"],
            "doc-cover" => &["img"],
            "doc-pagebreak" => &["span", "hr"],
            "doc-subtitle" => &["h1", "h2", "h3", "h4", "h5", "h6"],
            "doc-tip" => &["aside", "div", "p"],
            "biblioentry" => &["li", "dt", "dd", "div", "p"],
            "endnote" => &["li", "dt", "dd", "aside", "div", "p"],
            _ => &["section", "div"],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    /// In English.
    pub name: &'static str,
    code: &'static str,
    text: &'static str,
}

pub fn clips() -> impl Iterator<Item = Clip> {
    CLIPS.split_inclusive("\n--\n").filter_map(|clip| {
        let clip = clip.strip_suffix("--\n").unwrap_or(clip);
        let (head, text) = clip.split_once('\n')?;
        let (name, code) = head.split_once('\t')?;
        Some(Clip { name, code, text: text.strip_suffix("\n~\n").unwrap_or(text) })
    })
}

impl Clip {
    /// Whether the user may say what it is, for it says nothing by itself.
    pub fn takes_role(&self) -> bool {
        matches!(self.code, "section" | "aside")
    }

    /// The element of one that takes a role.
    pub fn tag(&self) -> &'static str {
        self.code
    }

    /// What goes in the chapter in place of what is selected, which stays where
    /// the clip says `\1`. The number of a note is the one the selection begins
    /// with, and what the reader hears is in the words of the book.
    pub fn filled(
        &self,
        selected: &str,
        role: Option<Role>,
        of_book: &Words,
        own: &Words,
    ) -> String {
        let mut text = self.text.to_string();
        if let Some(number) = number(selected) {
            text = text.replace("_N_", number);
        }
        if let Some(role) = role.filter(|_| self.takes_role())
            && let Some(end) = text.find('>')
        {
            let said = role.attributes().into_iter();
            let said = said.map(|(key, value)| format!(" {key}=\"{}\"", value.unwrap_or_default()));
            text.insert_str(end, &said.collect::<String>());
        }
        for (mark, english) in [
            ("LABEL_FOR_FOOTNOTES", "Footnotes"),
            ("LABEL_FOR_TIP", "Tip"),
            ("LABEL_FOR_SIDEBAR", "Sidebar"),
            ("LABEL_FOR_PAGE", "Page"),
            ("LABEL_FOR_FOOTNOTE_BACKLINK", "Back to"),
            ("LABEL_FOR_ENDNOTE_BACKLINK", "Back to"),
            ("LABEL_FOR_FOOTNOTE_REFERENCE", "To footnote"),
            ("LABEL_FOR_ENDNOTE_REFERENCE", "To endnote"),
        ] {
            text = text.replace(mark, of_book.written(english));
        }
        // These are for the user to write over.
        for mark in ["CHAPTER_TITLE_HERE", "HREF_TO_ENDNOTE", "HREF_RETURN_FROM_ENDNOTE"] {
            text = text.replace(mark, own.written(mark));
        }
        // Last, or what the user wrote would be read as marks.
        text.replace("\\1", selected)
    }
}

/// The number a note begins with, as in `[3]` or `3.`.
fn number(selected: &str) -> Option<&str> {
    let text = selected.trim_start();
    let text = text.strip_prefix('[').unwrap_or(text);
    let end = text.find(|letter: char| !letter.is_ascii_digit()).unwrap_or(text.len());
    (end > 0).then(|| &text[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(code: &str) -> Clip {
        clips().find(|clip| clip.code == code).unwrap()
    }

    #[test]
    fn the_lists_are_read_whole() {
        assert_eq!((roles().count(), clips().count()), (43, 17));
        assert!(clips().all(|clip| clip.text.starts_with([' ', '<']) && !clip.text.contains('~')));
        assert!(clip("section").text.ends_with("</section>\n"));
        assert!(clip("fn_ref").text.ends_with("</a>"));
        let role = |code: &str| roles().find(|role| role.code == code).unwrap();
        assert_eq!(
            role("doc-cover").attributes(),
            [("epub:type", Some("cover-image")), ("role", Some("doc-cover"))]
        );
        assert_eq!(role("doc-example").attributes(), [("role", Some("doc-example"))]);
        assert_eq!(role("endnote").attributes(), [("epub:type", Some("endnote"))]);
        assert_eq!(role("doc-chapter").tags(), ["section", "div"]);
    }

    #[test]
    fn a_clip_has_the_number_and_the_words_of_the_book() {
        let (of_book, own) = (Words::new("pt-BR"), Words::default());
        let filled = |code, selected, role| clip(code).filled(selected, role, &of_book, &own);
        assert_eq!(
            filled("fn_ref", "[12]", None),
            "<a id=\"ref_fn12\" href=\"#fn12\" epub:type=\"noteref\" role=\"doc-noteref\" \
             aria-label=\"Para nota de rodapé 12\">[12]</a>"
        );
        assert!(filled("fn_backlink", "", None).contains(">Voltar para [_N_]<"));
        let note = filled("endnote_li", "3. A nota.", None);
        assert!(note.contains("id=\"en3\"") && note.contains("<p>3. A nota.\n"), "{note}");
        assert!(note.contains("\"HREF_RETURN_FROM_ENDNOTE#ref_en3\""), "{note}");
        let tip = roles().find(|role| role.name == "Tip");
        assert_eq!(
            filled("aside", "<p>LABEL_FOR_TIP</p>", tip),
            "<aside epub:type=\"tip\" role=\"doc-tip\">\n  <p>LABEL_FOR_TIP</p>\n</aside>\n"
        );
    }
}
