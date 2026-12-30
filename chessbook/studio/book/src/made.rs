//! The pages made for the user: the table of contents as a page, the cover,
//! and what they share with the index.

use crate::contents::{Entry, Target};
use crate::escape::escape;
use crate::files::New;
use crate::tree::{Element, Tree};
use crate::{Book, Kind, Refusal, opf, path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Contents,
    Index,
    Cover,
}

/// The words of a page, which are the ones of the reader.
#[derive(Clone, Copy, Debug)]
pub struct Titles<'a> {
    pub page: &'a str,
    /// For the list of landmarks, when there was none.
    pub landmarks: &'a str,
}

/// A page to be written.
pub(crate) struct Draft {
    /// The style sheet it needs, by name, and what that has to say.
    pub style: Option<(&'static str, &'static str)>,
    pub body: String,
}

impl Page {
    fn name(self) -> &'static str {
        match self {
            Page::Contents => "TOC.xhtml",
            Page::Index => "Index.xhtml",
            Page::Cover => "cover.xhtml",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Page::Contents => "toc",
            Page::Index => "index",
            Page::Cover => "cover",
        }
    }
}

impl Book {
    /// The page there is, which making it again writes over.
    pub fn page(&self, page: Page) -> Option<String> {
        let nav = self.package().nav();
        let is_page = |path: &str| self.kind(path) == Kind::Chapter && nav != Some(path);
        let said = self.meanings().into_iter().filter(|it| it.code == page.code());
        said.map(|it| it.target.path).find(|path| is_page(path)).or_else(|| {
            let is_named = |it: &&str| path::name(it).eq_ignore_ascii_case(page.name());
            self.paths().filter(|path| is_page(path)).find(is_named).map(str::to_string)
        })
    }

    /// Makes the table of contents a page of the book and gives its path.
    pub fn make_contents(&mut self, titles: Titles) -> Result<String, Refusal> {
        self.whole(|book| {
            let entries = book.contents();
            book.put(Page::Contents, titles, |book, path| {
                let mut body = title("sgc-toc-title", titles.page);
                book.write_levels(&mut body, path, &entries, 1);
                Draft { style: Some(("sgc-toc.css", CONTENTS_CSS)), body }
            })
        })
    }

    fn write_levels(&self, body: &mut String, from: &str, entries: &[Entry], level: usize) {
        let indent = "  ".repeat(level);
        for Entry { title, target, children } in entries {
            let title = escape(title);
            let label = match target {
                Some(target) => format!("<a href=\"{}\">{title}</a>", self.link(from, target)),
                None => title,
            };
            // The style sheet goes no further.
            let class = level.min(6);
            body.push_str(&format!("{indent}<div class=\"sgc-toc-level-{class}\">\n"));
            body.push_str(&format!("{indent}  {label}\n"));
            self.write_levels(body, from, children, level + 1);
            body.push_str(&format!("{indent}</div>\n"));
        }
    }

    /// Makes an image of the book its cover, with a page that shows it, and
    /// gives the path of the page. `size` is the one of the image, and `own` the
    /// page as the user wants it, with Sigil's words where the image goes.
    pub fn make_cover(
        &mut self,
        image: &str,
        (width, height): (u32, u32),
        titles: Titles,
        own: Option<&str>,
    ) -> Result<String, Refusal> {
        self.whole(|book| {
            let page = book.put(Page::Cover, titles, |book, path| {
                let link = book.link(path, &Target::file(image));
                let body = format!(
                    r#"  <div style="text-align: center; padding: 0pt; margin: 0pt;">
    <svg xmlns="http://www.w3.org/2000/svg" height="100%" preserveAspectRatio="xMidYMid meet" version="1.1" viewBox="0 0 {width} {height}" width="100%" xmlns:xlink="http://www.w3.org/1999/xlink">
      <image width="{width}" height="{height}" xlink:href="{link}"/>
    </svg>
  </div>
"#
                );
                Draft { style: None, body }
            })?;
            if let Some(own) = own {
                let link = book.link(&page, &Target::file(image));
                let text = own
                    .replace("SGC_IMAGE_FILENAME", &link)
                    .replace("SGC_IMAGE_WIDTH", &width.to_string())
                    .replace("SGC_IMAGE_HEIGHT", &height.to_string());
                book.write_text(&page, text);
                book.touch();
                book.refresh_properties(&[&page])?;
            }
            book.set_cover_image(image)?;
            Ok(page)
        })
    }

    /// The image the book has on its cover.
    pub fn cover_image(&self) -> Option<&str> {
        let items = &self.package().items;
        let said = items.iter().find(|item| has(&item.properties, "cover-image"));
        let source = self.opf_text();
        let id = opf::cover(&Tree::xml(&source));
        said.or_else(|| items.iter().find(|item| Some(&item.id) == id.as_ref()))
            .map(|item| item.path.as_str())
    }

    pub fn set_cover_image(&mut self, image: &str) -> Result<(), Refusal> {
        self.check_package()?;
        let Some(item) = self.package().item(image) else {
            return Err(Refusal::Unlisted(image.into()));
        };
        let id = item.id.clone();
        let mut source = opf::set_cover(&self.opf_text(), &id)
            .ok_or_else(|| Refusal::Package("no <metadata>".into()))?;
        if self.package().is_epub3() {
            source = opf::set_properties(&source, |item, properties| {
                let mut words: Vec<&str> =
                    properties.split_whitespace().filter(|it| *it != "cover-image").collect();
                if item == id {
                    words.push("cover-image");
                }
                words.join(" ")
            });
        }
        if source != self.opf_text() {
            self.write_opf(source);
            self.touch();
        }
        Ok(())
    }

    /// Writes a page over the one there is, or adds it where it belongs, and
    /// says in the book what it is.
    pub(crate) fn put(
        &mut self,
        page: Page,
        titles: Titles,
        draw: impl FnOnce(&Book, &str) -> Draft,
    ) -> Result<String, Refusal> {
        self.check_package()?;
        let present = self.page(page);
        let path = present.clone().unwrap_or_else(|| {
            let folder = self.folder_for(Kind::Chapter);
            format!("{folder}{}", self.free_name(page.name(), &[]))
        });
        let Draft { style, body } = draw(self, &path);
        let mut link = String::new();
        if let Some((name, css)) = style {
            let known = self.paths().find(|path| path::name(path) == name).map(str::to_string);
            let sheet = match known {
                Some(sheet) => sheet,
                None => {
                    let sheet = format!("{}{name}", self.folder_for(Kind::Style));
                    self.add(vec![New { path: sheet.clone(), data: css.into() }], None)?;
                    sheet
                }
            };
            link = format!(
                "  <link href=\"{}\" rel=\"stylesheet\" type=\"text/css\"/>\n",
                self.link(&path, &Target::file(&sheet))
            );
        }
        let start = if self.package().is_epub3() { START_3 } else { START_2 };
        let title = escape(titles.page);
        let text = format!(
            "{start}<head>\n  <title>{title}</title>\n{link}</head>\n\n<body>\n{body}</body>\n\
             </html>\n"
        );
        if present.is_some() {
            self.write_text(&path, text);
            self.touch();
        } else {
            self.add(vec![New { path: path.clone(), data: text.into() }], None)?;
            if page != Page::Index {
                self.place_first(&path, page)?;
            }
        }
        self.refresh_properties(&[&path])?;
        let meaning = Some((page.code(), titles.page));
        match self.set_meaning(&Target::file(&path), meaning, titles.landmarks) {
            // Then nothing says what any page is.
            Err(Refusal::NoNavigation) | Ok(()) => Ok(path),
            Err(refusal) => Err(refusal),
        }
    }

    /// Has a page read before all others, but for the cover.
    fn place_first(&mut self, path: &str, page: Page) -> Result<(), Refusal> {
        let mut order = self.package().spine.clone();
        order.retain(|other| other != path);
        let cover = self.page(Page::Cover).filter(|_| page != Page::Cover);
        let is_after = cover.is_some() && order.first() == cover.as_ref();
        order.insert(usize::from(is_after), path.to_string());
        self.reorder(&order)
    }

    /// Has the package document say what is in these chapters that not every
    /// reader can show.
    pub(crate) fn refresh_properties(&mut self, chapters: &[&str]) -> Result<(), Refusal> {
        if !self.package().is_epub3() {
            return Ok(());
        }
        let found: Vec<(String, Vec<&str>)> = chapters
            .iter()
            .filter_map(|path| {
                let id = self.package().item(path)?.id.clone();
                Some((id, special(&Tree::new(&self.text(path)?))))
            })
            .collect();
        let source = opf::set_properties(&self.opf_text(), |item, properties| {
            let Some((_, found)) = found.iter().find(|(id, _)| id == item) else {
                return properties.to_string();
            };
            let others = properties.split_whitespace().filter(|it| !SPECIAL.contains(it));
            let mut words: Vec<&str> = others.collect();
            for word in found {
                if !words.contains(word) {
                    words.push(word);
                }
            }
            words.join(" ")
        });
        if source != self.opf_text() {
            self.write_opf(source);
            self.touch();
        }
        Ok(())
    }

    /// Does all of something or, when it is refused on the way, nothing.
    pub(crate) fn whole<T>(
        &mut self,
        act: impl FnOnce(&mut Book) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        self.check_package()?;
        let before = (self.files.clone(), self.hidden.clone(), self.opf.clone(), self.revision);
        let done = act(self);
        if done.is_err() {
            (self.files, self.hidden, self.opf, self.revision) = before;
            self.read_package();
        }
        done
    }
}

pub(crate) fn title(class: &str, title: &str) -> String {
    format!("  <div class=\"{class}\">{}</div>\n", escape(title))
}

fn has(words: &str, word: &str) -> bool {
    words.split_whitespace().any(|it| it == word)
}

/// These go when the chapter has them no longer. Another may be there for what
/// is in a sheet.
const SPECIAL: [&str; 3] = ["mathml", "scripted", "svg"];

/// Which of them a chapter has.
fn special(tree: &Tree) -> Vec<&'static str> {
    let is_there = |word: &&&str| {
        tree.elements.iter().any(|element| match **word {
            "mathml" => element.name == "math",
            "svg" => element.name == "svg",
            _ => {
                let is_data = tree.value(element, "type").is_some_and(|it| it.contains("json"));
                element.name == "script" && !is_data
                    || element.name == "form"
                    || tree.attributes(element).any(|(name, _)| name.starts_with("on"))
            }
        })
    };
    let mut found: Vec<&str> = SPECIAL.iter().filter(is_there).copied().collect();
    if tree.elements.iter().any(|element| element.prefix == "epub:" && element.name == "switch") {
        found.push("switch");
    }
    let is_far = |element: &Element| {
        let address = tree.value(element, "src").unwrap_or_default();
        address.starts_with("//") || address.contains("://")
    };
    if tree.elements.iter().any(is_far) {
        found.push("remote-resources");
    }
    found
}

/// These are Sigil's.
const START_2: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.1//EN"
  "http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd">

<html xmlns="http://www.w3.org/1999/xhtml">
"#;
const START_3: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>

<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
"#;
const CONTENTS_CSS: &str = "div.sgc-toc-title {
    font-size: 2em;
    font-weight: bold;
    margin-bottom: 1em;
    text-align: center;
}

div.sgc-toc-level-1 {
    margin-left: 0em;
}

div.sgc-toc-level-2 {
    margin-left: 2em;
}

div.sgc-toc-level-3 {
    margin-left: 2em;
}

div.sgc-toc-level-4 {
    margin-left: 2em;
}

div.sgc-toc-level-5 {
    margin-left: 2em;
}

div.sgc-toc-level-6 {
    margin-left: 2em;
}
";
pub(crate) const INDEX_CSS: &str = "div.sgc-index-title {
    font-size: 2em;
    font-weight: bold;
    margin-bottom: 1em;
    text-align: center;
}

div.sgc-index-body {
    margin-left: -2em;
}

div.sgc-index-entry {
    margin-top: 0em;
    margin-bottom: 0.5em;
    margin-left: 3.5em;
    text-indent: -1.5em;
}

div.sgc-index-new-letter {
    margin-top: 1.5em;
    margin-left: 1.3em;
    margin-bottom: 0.5em;
    font-size: 1.5em;
    font-weight: bold;
    border-bottom: solid black 4px;
    width: 50%;
}
";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contents::tests::{new, old};

    const TITLES: Titles = Titles { page: "Sumário", landmarks: "Marcos" };

    #[test]
    fn the_contents_become_a_page_of_the_book() {
        let mut book = new();
        let path = book.make_contents(TITLES).unwrap();
        assert_eq!(path, "O/Texto/TOC.xhtml");
        assert_eq!(book.package().spine[0], path);
        let text = book.text(&path).unwrap();
        assert!(
            roxmltree::Document::parse_with_options(
                &text,
                roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() }
            )
            .is_ok()
        );
        assert!(text.contains("<div class=\"sgc-toc-title\">Sumário</div>"), "{text}");
        assert!(text.contains("<a href=\"a.xhtml#x\">Um &amp; dois</a>"), "{text}");
        assert!(text.contains("href=\"../sgc-toc.css\""), "{text}");
        assert_eq!(book.meaning_of(&path).as_deref(), Some("toc"));
        // Another time it is the same page, and the style may be the user's.
        let (count, spine) = (book.paths().count(), book.package().spine.clone());
        book.set_text("O/sgc-toc.css", "p{}");
        assert_eq!(book.make_contents(TITLES).unwrap(), path);
        assert_eq!((book.paths().count(), &book.package().spine), (count, &spine));
        assert_eq!(book.text("O/sgc-toc.css").unwrap(), "p{}");
    }

    #[test]
    fn an_image_becomes_the_cover() {
        for (mut book, folder) in [(new(), "../"), (old(), "../")] {
            let is_epub3 = book.package().is_epub3();
            let path = book.make_cover("O/Fig/f 1.png", (30, 40), TITLES, None).unwrap();
            assert_eq!(book.package().spine[0], path);
            assert_eq!(book.cover_image(), Some("O/Fig/f 1.png"));
            let text = book.text(&path).unwrap();
            assert!(text.contains(&format!("xlink:href=\"{folder}Fig/f%201.png\"")), "{text}");
            assert!(text.contains("viewBox=\"0 0 30 40\""));
            assert_eq!(book.meaning_of(&path).as_deref(), Some("cover"));
            let opf = book.text("O/livro.opf").unwrap();
            assert!(opf.contains("<meta name=\"cover\" content=\"f\"/>"), "{opf}");
            let properties = |path| book.package().item(path).unwrap().properties.clone();
            let expected = if is_epub3 { ["cover-image", "svg"] } else { ["", ""] };
            assert_eq!([properties("O/Fig/f 1.png"), properties(&path)], expected);
            // The contents go after it.
            let contents = book.make_contents(TITLES).unwrap();
            assert_eq!(book.package().spine[..2], [path, contents]);
        }
    }

    #[test]
    fn there_is_one_cover_at_a_time() {
        let mut book = new();
        book.set_cover_image("O/Fig/f 1.png").unwrap();
        book.set_cover_image("O/Fig/g.png").unwrap();
        let opf = book.text("O/livro.opf").unwrap();
        assert_eq!(opf.matches("cover-image").count(), 1);
        assert_eq!(opf.matches("name=\"cover\"").count(), 1);
        assert_eq!(book.cover_image(), Some("O/Fig/g.png"));
        let refused = book.set_cover_image("O/falta.png");
        assert_eq!(refused, Err(Refusal::Unlisted("O/falta.png".into())));
    }

    #[test]
    fn what_is_refused_on_the_way_leaves_nothing() {
        let mut book = new();
        let refused: Result<(), _> = book.whole(|book| {
            book.make_contents(TITLES)?;
            Err(Refusal::LastChapter)
        });
        assert_eq!(refused, Err(Refusal::LastChapter));
        assert!(!book.contains("O/Texto/TOC.xhtml") && !book.is_modified());
        assert_eq!(book.package().spine.len(), 3);
    }
}
