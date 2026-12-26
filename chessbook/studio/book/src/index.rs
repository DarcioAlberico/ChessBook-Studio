//! The index: which words it looks for in the chapters, and the page that says
//! where they are.

use std::collections::HashSet;
use std::ops::Range;

use fancy_regex::Regex;

use crate::contents::Target;
use crate::escape::{escape, plain};
use crate::links::splice;
use crate::made::{Draft, INDEX_CSS, Page, Titles, title};
use crate::tree::{Change, Element, Tree, free_id};
use crate::{Book, Refusal};

/// The class of what the user marked for the index in the text itself.
const MARKER: &str = "sigil_index_marker";

/// What to look for, and what to call it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Word {
    /// A regular expression.
    pub pattern: String,
    /// With `/` between a heading and what goes under it. Nothing for the
    /// pattern itself, and a `/` at the end puts it under the heading.
    pub entry: String,
}

/// An entry of the index, with the ones under it.
#[derive(Default)]
struct Entry {
    name: String,
    targets: Vec<Target>,
    children: Vec<Entry>,
}

/// The parts of a book whose words are of interest.
const TEXT: [&str; 12] = [
    "bodymatter",
    "chapter",
    "conclusion",
    "division",
    "epilogue",
    "introduction",
    "part",
    "preamble",
    "prologue",
    "subchapter",
    "text",
    "volume",
];

/// The elements that break a line of text.
const BLOCKS: [&str; 40] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "body",
    "caption",
    "center",
    "dd",
    "details",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
];

/// What `range` of a chapter becomes for the index to have it, under its own
/// text when `entry` is empty. `None` where nothing can be marked.
pub fn mark(text: &str, range: Range<usize>, entry: &str) -> Option<String> {
    let selected = text.get(range.clone())?;
    let tree = Tree::new(text);
    let body = tree.find("body")?;
    let is_whole = |part: crate::markup::Part| {
        let is_apart = part.range.end <= range.start || range.end <= part.range.start;
        let is_inside = range.start <= part.range.start && part.range.end <= range.end;
        is_apart || is_inside || part.kind == crate::markup::Kind::Text
    };
    let is_marked = !selected.trim().is_empty()
        && body.inner.start <= range.start
        && range.end <= body.inner.end
        && crate::markup::parts(text).all(is_whole)
        && Tree::new(selected).is_sound;
    if !is_marked {
        return None;
    }
    // One link may not be inside another, nor around it.
    let is_around = |it: &&Element| it.inner.start <= range.start && range.end <= it.inner.end;
    let is_link = tree.elements.iter().filter(is_around).any(|it| it.name == "a")
        || Tree::new(selected).find("a").is_some();
    let name = if is_link { "span" } else { "a" };
    let title = match entry.trim() {
        "" => String::new(),
        entry => format!(" title=\"{}\"", escape(entry)),
    };
    Some(format!("<{name} class=\"{MARKER}\"{title}>{selected}</{name}>"))
}

impl Word {
    fn name(&self) -> String {
        if self.entry.is_empty() || self.entry.ends_with('/') {
            format!("{}{}", self.entry, self.pattern)
        } else {
            self.entry.clone()
        }
    }
}

impl Book {
    /// Makes the page of the index and gives its path, or `None` when there is
    /// nothing to put in it.
    pub fn make_index(
        &mut self,
        words: &[Word],
        titles: Titles,
    ) -> Result<Option<String>, Refusal> {
        let words: Vec<(Regex, String)> = words
            .iter()
            .filter(|word| !word.pattern.is_empty())
            .map(|word| match Regex::new(&word.pattern) {
                Ok(pattern) => Ok((pattern, word.name())),
                Err(error) => Err(Refusal::Pattern(format!("{}: {error}", word.pattern))),
            })
            .collect::<Result<_, _>>()?;
        self.whole(|book| {
            let index = book.page(Page::Index);
            let chapters: Vec<String> = book
                .chapters()
                .into_iter()
                .filter(|path| Some(*path) != index.as_deref() && book.is_text(path))
                .map(str::to_string)
                .collect();
            let mut root = Entry::default();
            for path in chapters {
                let source = book.text(&path).unwrap_or_default();
                let changes = look(&source, &path, &words, &mut root)?;
                if !changes.is_empty() {
                    book.write_text(&path, splice(&source, changes));
                    book.touch();
                }
            }
            if root.children.is_empty() {
                return Ok(None);
            }
            root.sort();
            let root = root;
            let draw = |book: &Book, path: &str| {
                let mut body = title("sgc-index-title", titles.page);
                body.push_str("  <div class=\"sgc-index-body\">\n");
                let mut letter = String::new();
                for entry in &root.children {
                    let first = plain(&entry.name).chars().next();
                    let first = first.map_or(String::new(), |it| it.to_uppercase().to_string());
                    if first != letter {
                        letter = first;
                        let letter = escape(&letter);
                        body.push_str(&format!(
                            "    <div class=\"sgc-index-new-letter\">{letter}</div>\n"
                        ));
                    }
                    entry.write(&mut body, book, path, "    ");
                }
                body.push_str("  </div>\n");
                Draft { style: Some(("sgc-index.css", INDEX_CSS)), body }
            };
            book.put(Page::Index, titles, draw).map(Some)
        })
    }

    /// Whether a chapter is of the text of the book, as far as is said.
    fn is_text(&self, path: &str) -> bool {
        self.meaning_of(path).is_none_or(|code| {
            code.split_whitespace().any(|it| TEXT.contains(&it.trim_start_matches("other.")))
        })
    }
}

/// Puts in `root` what of the words a chapter has, and gives the ids it needs.
fn look(
    source: &str,
    path: &str,
    words: &[(Regex, String)],
    root: &mut Entry,
) -> Result<Vec<Change>, Refusal> {
    let tree = Tree::new(source);
    let mut taken: HashSet<String> = tree.ids().map(|(_, id)| id).collect();
    let mut changes = Vec::new();
    let Some(body) = tree.find("body") else { return Ok(changes) };
    let blocks = blocks(&tree, body);
    let marks = tree.inside(body).filter(|it| tree.has_word(it, "class", MARKER));
    let mut found: Vec<(&Element, Vec<String>)> = Vec::new();
    for mark in marks {
        let said = tree.value(mark, "title").filter(|it| !it.trim().is_empty());
        found.push((mark, vec![said.unwrap_or_else(|| tree.read(mark.inner.clone()))]));
    }
    for (block, text) in &blocks {
        let mut names = Vec::new();
        for (pattern, name) in words {
            let is_there = pattern.is_match(text);
            if is_there.map_err(|error| Refusal::Pattern(format!("{pattern}: {error}")))? {
                names.push(name.clone());
            }
        }
        if !names.is_empty() {
            found.push((block, names));
        }
    }
    found.sort_by_key(|(element, _)| element.tag.start);
    for (element, names) in found {
        let id = tree.id(element).unwrap_or_else(|| {
            let id = free_id("sigil_index_id_", &mut taken);
            changes.extend(tree.set(element, "id", Some(&id)));
            id
        });
        for name in names {
            root.insert(&name, Target { path: path.into(), id: id.clone() });
        }
    }
    Ok(changes)
}

/// The elements of text, each with its own: not what is of another inside it.
fn blocks<'t, 'a>(tree: &'t Tree<'a>, body: &Element) -> Vec<(&'t Element<'a>, String)> {
    let is_block = |it: &&Element| BLOCKS.contains(&it.name);
    let blocks: Vec<&Element> = tree.inside(body).filter(is_block).collect();
    let mut inner: Vec<Vec<usize>> = vec![Vec::new(); blocks.len()];
    for (place, block) in blocks.iter().enumerate() {
        let above = tree.parents(block).find(is_block).map(|it| it.tag.start);
        let above = above.and_then(|at| blocks.binary_search_by_key(&at, |it| it.tag.start).ok());
        if let Some(above) = above {
            inner[above].push(place);
        }
    }
    let read = |(block, inner): (&&'t Element<'a>, Vec<usize>)| {
        let (mut text, mut at) = (String::new(), block.inner.start);
        for place in inner {
            text.push_str(&tree.content(at..blocks[place].whole.start));
            text.push(' ');
            at = blocks[place].whole.end;
        }
        text.push_str(&tree.content(at..block.inner.end.max(at)));
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        (!text.is_empty()).then_some((*block, text))
    };
    blocks.iter().zip(inner).filter_map(read).collect()
}

impl Entry {
    fn insert(&mut self, name: &str, target: Target) {
        let mut entry = self;
        for name in name.split('/').map(str::trim).filter(|name| !name.is_empty()) {
            let place = entry.children.iter().position(|child| child.name == name);
            let place = place.unwrap_or_else(|| {
                entry.children.push(Entry { name: name.into(), ..Entry::default() });
                entry.children.len() - 1
            });
            entry = &mut entry.children[place];
        }
        if entry.targets.last() != Some(&target) {
            entry.targets.push(target);
        }
    }

    fn sort(&mut self) {
        self.children.sort_by_cached_key(|child| (plain(&child.name), child.name.clone()));
        self.children.iter_mut().for_each(Entry::sort);
    }

    fn write(&self, body: &mut String, book: &Book, from: &str, indent: &str) {
        let links = self.targets.iter().enumerate().map(|(place, target)| {
            format!("<a href=\"{}\">{}</a>", book.link(from, target), place + 1)
        });
        let links = links.collect::<Vec<_>>().join(", ");
        let name = escape(&self.name);
        let label = format!("{name} {links}");
        let label = label.trim_end();
        body.push_str(&format!("{indent}<div class=\"sgc-index-entry\">\n{indent}  {label}\n"));
        for child in &self.children {
            child.write(body, book, from, &format!("{indent}  "));
        }
        body.push_str(&format!("{indent}</div>\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contents::tests::new;

    const TITLES: Titles = Titles { page: "Índice", landmarks: "Marcos" };

    fn word(pattern: &str, entry: &str) -> Word {
        Word { pattern: pattern.into(), entry: entry.into() }
    }

    fn with(text: &str) -> Book {
        let mut book = new();
        book.set_text("O/Texto/b b.xhtml", &format!("<html><body>{text}</body></html>"));
        book
    }

    #[test]
    fn the_words_are_found_across_tags_and_listed_in_order() {
        let mut book = with(
            "<p>a <b>tor</b>re</p><ul><li id='m'>Torre<ul><li>a dama</li></ul></li></ul>\
             <p>nada <a class='sigil_index_marker x' title='Lances/Xeque'>xeque</a></p>",
        );
        let words = [
            word("[Tt]orre", "Peças/Torre"),
            word("dama", "Peças/"),
            word("dama", "Ação"),
            word("falta", ""),
            word("", "x"),
        ];
        let path = book.make_index(&words, TITLES).unwrap().unwrap();
        assert_eq!(path, "O/Texto/Index.xhtml");
        assert_eq!(book.package().spine.last(), Some(&path));
        assert_eq!(book.meaning_of(&path).as_deref(), Some("index"));
        let chapter = book.text("O/Texto/b b.xhtml").unwrap();
        assert!(chapter.contains("<p id=\"sigil_index_id_1\">a <b>"), "{chapter}");
        let text = book.text(&path).unwrap();
        let start = text.find("  <div class=\"sgc-index-body\">").unwrap();
        let expected = r##"  <div class="sgc-index-body">
    <div class="sgc-index-new-letter">A</div>
    <div class="sgc-index-entry">
      Ação <a href="b%20b.xhtml#sigil_index_id_2">1</a>
    </div>
    <div class="sgc-index-new-letter">L</div>
    <div class="sgc-index-entry">
      Lances
      <div class="sgc-index-entry">
        Xeque <a href="b%20b.xhtml#sigil_index_id_3">1</a>
      </div>
    </div>
    <div class="sgc-index-new-letter">P</div>
    <div class="sgc-index-entry">
      Peças
      <div class="sgc-index-entry">
        dama <a href="b%20b.xhtml#sigil_index_id_2">1</a>
      </div>
      <div class="sgc-index-entry">
        Torre <a href="b%20b.xhtml#sigil_index_id_1">1</a>, <a href="b%20b.xhtml#m">2</a>
      </div>
    </div>
  </div>
"##;
        assert_eq!(&text[start..start + expected.len()], expected);
        // Again it is the same, with the ids there already are.
        assert_eq!(book.make_index(&words, TITLES).unwrap(), Some(path.clone()));
        assert_eq!(book.text("O/Texto/b b.xhtml").unwrap(), chapter);
        assert_eq!(book.text(&path).unwrap(), text);
    }

    #[test]
    fn what_is_not_of_the_text_is_passed_over() {
        let mut book = with("<p>torre</p>");
        let chapter = Target::file("O/Texto/b b.xhtml");
        book.set_meaning(&chapter, Some(("glossary", "G")), "M").unwrap();
        assert_eq!(book.make_index(&[word("torre", "")], TITLES).unwrap(), None);
        book.set_meaning(&chapter, Some(("chapter", "C")), "M").unwrap();
        assert!(book.make_index(&[word("torre", "")], TITLES).unwrap().is_some());
    }

    #[test]
    fn a_selection_is_marked_where_it_can_be() {
        let text = "<body><p>um dois</p><a>tr\u{ea}s</a><p>x<b>y</b></p></body>";
        let of = |selected: &str, entry| {
            let start = text.find(selected).unwrap();
            mark(text, start..start + selected.len(), entry)
        };
        let marked = |name: &str, more: &str, selected: &str| {
            Some(format!("<{name} class=\"sigil_index_marker\"{more}>{selected}</{name}>"))
        };
        assert_eq!(of("dois", ""), marked("a", "", "dois"));
        assert_eq!(of("dois", "A & B"), marked("a", " title=\"A &amp; B\"", "dois"));
        assert_eq!(of("tr\u{ea}s", ""), marked("span", "", "tr\u{ea}s"));
        assert_eq!(of("x<b>y</b>", ""), marked("a", "", "x<b>y</b>"));
        for wrong in ["x<b>y", "dois</p>", "p>um", "<body>"] {
            assert_eq!(of(wrong, ""), None, "{wrong}");
        }
        assert_eq!(mark(text, 9..9, ""), None);
    }

    #[test]
    fn a_wrong_expression_is_refused() {
        let mut book = with("<p>torre</p>");
        let revision = book.revision();
        let refused = book.make_index(&[word("torre", ""), word("(", "")], TITLES);
        assert!(matches!(refused, Err(Refusal::Pattern(text)) if text.starts_with("(: ")));
        assert_eq!(book.revision(), revision);
    }
}
