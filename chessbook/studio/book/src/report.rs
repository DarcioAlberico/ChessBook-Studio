//! What the book is made of: what uses each file, each class and each rule, where
//! the links lead, and the letters there are.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

use crate::contents::Target;
use crate::escape::unescape;
use crate::kind::Kind;
use crate::links::links;
use crate::markup::{Kind as Part, parts};
use crate::selector::{Page, Selector};
use crate::tree::{Element, Tree};
use crate::{Book, path, style};

/// The classes the program itself puts in the text.
const MARKERS: [&str; 3] = ["sigil_not_in_toc", "sigilNotInTOC", "sigil_index_marker"];

/// What the package document names the classes of what is being read aloud with.
const ACTIVE: [&str; 2] = ["media:active-class", "media:playback-active-class"];

/// A class of a kind of element of a chapter.
#[derive(Debug, PartialEq)]
pub struct ClassUse {
    pub path: String,
    /// Where the first element with it is.
    pub at: usize,
    pub element: String,
    pub class: String,
    /// The file that says how it looks, and with which selector.
    pub style: Option<(String, String)>,
}

/// A selector of a style sheet or of the head of a chapter.
#[derive(Debug, PartialEq)]
pub struct SelectorUse {
    pub path: String,
    pub at: usize,
    pub selector: String,
    pub user: User,
}

#[derive(Clone, Debug, PartialEq)]
pub enum User {
    Nobody,
    /// One of the files with an element of it.
    File(String),
    /// The selector says something that is not known here, and may be of any.
    Unknown,
}

/// A link of the text, by its `a`.
#[derive(Debug, PartialEq)]
pub struct Anchor {
    pub path: String,
    pub at: usize,
    pub line: usize,
    pub id: String,
    pub text: String,
    pub target: Target,
    /// Whether what it leads to is there. Nothing for what is outside the book.
    pub is_whole: Option<bool>,
    /// The link it leads to, when it leads to one.
    pub back: Option<Back>,
}

#[derive(Debug, PartialEq)]
pub struct Back {
    pub text: String,
    pub target: Target,
    /// Whether it leads to the first.
    pub is_match: bool,
}

/// What is inside the `style` elements of a page, but for what is written with
/// escapes, whose places are others.
fn own_styles(tree: &Tree) -> Vec<Range<usize>> {
    let styles = tree.elements.iter().filter(|element| element.name == "style");
    let inner = styles.map(|element| element.inner.clone());
    inner.filter(|inner| !tree.text[inner.clone()].contains('&')).collect()
}

impl Book {
    /// The files that are shown with styles, and their texts.
    fn pages(&self) -> Vec<(&str, String)> {
        let listing = self.listing().into_iter();
        let pages = listing.filter(|(kind, _)| matches!(kind, Kind::Chapter | Kind::Drawing));
        pages
            .flat_map(|(_, files)| files)
            .filter_map(|path| Some((path, self.text(path)?)))
            .collect()
    }

    /// The style sheets of a page, and the ones they have in them.
    fn all_sheets(&self, path: &str, text: &str) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        let mut ahead: Vec<String> = self.sheets(path, text).collect();
        ahead.reverse();
        while let Some(sheet) = ahead.pop() {
            if found.contains(&sheet) {
                continue;
            }
            let text = self.text(&sheet).unwrap_or_default();
            let inside = links(&text, crate::links::Language::Css).into_iter();
            let inside = inside.filter_map(|it| self.target(path::folder(&sheet), &it.address));
            ahead.extend(inside.filter(|target| self.kind(target) == Kind::Style));
            found.push(sheet);
        }
        found
    }

    /// How many links lead to each file, without the ones of what only lists
    /// the files there are.
    pub fn uses(&self) -> HashMap<String, usize> {
        let mut uses = HashMap::new();
        for path in self.paths() {
            let lists = matches!(self.kind(path), Kind::Package | Kind::Contents);
            if lists || path.starts_with("META-INF/") {
                continue;
            }
            let (Some(language), Some(text)) = (self.language(path), self.text(path)) else {
                continue;
            };
            for link in links(&text, language) {
                if let Some(target) = self.target(path::folder(path), &link.address) {
                    *uses.entry(target).or_default() += 1;
                }
            }
        }
        uses
    }

    /// The files of the book a chapter has links to, as many times as it has
    /// them, and what each is.
    pub fn linked(&self, path: &str) -> Vec<(Kind, String)> {
        let text = self.text(path).unwrap_or_default();
        let links = links(&text, crate::links::Language::Markup).into_iter();
        links
            .filter_map(|link| self.target(path::folder(path), &link.address))
            .map(|target| (self.kind(&target), target))
            .collect()
    }

    /// The language a chapter says it is in.
    pub fn language_of(&self, path: &str) -> Option<String> {
        let text = self.text(path)?;
        let tree = Tree::new(&text);
        let root = tree.find("html")?;
        let said = tree.value(root, "lang").or_else(|| tree.value(root, "xml:lang"))?;
        Some(said.trim().to_string()).filter(|said| !said.is_empty())
    }

    /// The images, the sounds and the videos that nothing shows.
    pub fn unused_media(&self) -> Vec<String> {
        let uses = self.uses();
        let is_media =
            |kind: &Kind| matches!(kind, Kind::Image | Kind::Drawing | Kind::Audio | Kind::Video);
        let is_read = |path: &str| self.package().spine.iter().any(|it| it == path);
        let files = self.listing().into_iter().filter(|(kind, _)| is_media(kind));
        files
            .flat_map(|(_, files)| files)
            .filter(|path| {
                !uses.contains_key(*path) && self.cover_image() != Some(path) && !is_read(path)
            })
            .map(str::to_string)
            .collect()
    }

    /// The classes of the chapters, each once for each kind of element that has
    /// it.
    pub fn classes(&self) -> Vec<ClassUse> {
        let mut found = Vec::new();
        let mut known: HashMap<(String, String, String), Option<String>> = HashMap::new();
        for path in self.all_chapters() {
            let Some(text) = self.text(&path) else { continue };
            let tree = Tree::new(&text);
            let own = own_styles(&tree);
            let sheets = self.all_sheets(&path, &text);
            let mut seen = HashSet::new();
            for element in &tree.elements {
                let classes = tree.value(element, "class").unwrap_or_default();
                for class in classes.split_whitespace() {
                    let is_new =
                        !MARKERS.contains(&class) && seen.insert((element.name, class.to_string()));
                    if !is_new {
                        continue;
                    }
                    let look = |css: &str| {
                        let at = style::definition(css, element.name, class, true)?;
                        Some(style::selector_at(css, at))
                    };
                    let here = own.iter().find_map(|own| look(&text[own.clone()]));
                    let style = here.map(|selector| (path.clone(), selector)).or_else(|| {
                        sheets.iter().find_map(|sheet| {
                            let key = (sheet.clone(), element.name.into(), class.into());
                            let found = known
                                .entry(key)
                                .or_insert_with(|| look(&self.text(sheet).unwrap_or_default()));
                            Some((sheet.clone(), found.clone()?))
                        })
                    });
                    found.push(ClassUse {
                        path: path.clone(),
                        at: element.tag.start,
                        element: element.name.into(),
                        class: class.into(),
                        style,
                    });
                }
            }
        }
        found
    }

    /// The selectors of the style sheets, and after them the ones in the
    /// chapters.
    pub fn selectors(&self) -> Vec<SelectorUse> {
        type Read = (SelectorUse, Option<Selector>);
        let read = |path: &str, css: &str, start: usize| -> Vec<Read> {
            let places = style::rules(css).into_iter().flat_map(|rule| rule.selectors);
            places
                .map(|place| {
                    let text = style::plain(&css[place.clone()]);
                    let selector = Selector::read(&text);
                    let user = if selector.is_none() { User::Unknown } else { User::Nobody };
                    let at = start + place.start;
                    (SelectorUse { path: path.into(), at, selector: text, user }, selector)
                })
                .collect()
        };
        let find = |page: &Page, path: &str, ones: &mut [Read]| {
            for (one, selector) in ones.iter_mut().filter(|(one, _)| one.user == User::Nobody) {
                if selector.as_ref().is_some_and(|selector| page.has(selector)) {
                    one.user = User::File(path.into());
                }
            }
        };
        let styles = self.paths().filter(|path| self.kind(path) == Kind::Style);
        let mut sheets: BTreeMap<&str, Vec<Read>> = styles
            .map(|path| (path, read(path, &self.text(path).unwrap_or_default(), 0)))
            .collect();
        let mut inner = Vec::new();
        for (path, text) in self.pages() {
            let tree = Tree::new(&text);
            let page = Page::new(&tree);
            for sheet in self.all_sheets(path, &text) {
                if let Some(ones) = sheets.get_mut(sheet.as_str()) {
                    find(&page, path, ones);
                }
            }
            for own in own_styles(&tree) {
                let mut ones = read(path, &text[own.clone()], own.start);
                find(&page, path, &mut ones);
                inner.extend(ones);
            }
        }
        let all = sheets.into_values().flatten().chain(inner);
        all.map(|(one, _)| one).collect()
    }

    /// The selectors of the style sheets that are of nothing in the book, but
    /// for the ones of what is being read aloud.
    pub fn unused_selectors(&self) -> Vec<SelectorUse> {
        let source = self.opf_text();
        let tree = Tree::xml(&source);
        let is_active = |element: &&Element| {
            tree.value(element, "property").is_some_and(|it| ACTIVE.contains(&it.as_str()))
        };
        let active: Vec<String> = tree
            .elements
            .iter()
            .filter(is_active)
            .map(|element| format!(".{}", tree.read(element.inner.clone())))
            .collect();
        let mut all = self.selectors();
        all.retain(|one| {
            one.user == User::Nobody
                && self.kind(&one.path) == Kind::Style
                && !active.iter().any(|class| one.selector.contains(class))
        });
        all
    }

    /// The files without these selectors, by their paths and places, and
    /// without the rules left with none.
    pub fn without_selectors(&self, gone: &[(String, usize)]) -> Vec<(String, String)> {
        let mut places: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (path, at) in gone {
            places.entry(path).or_default().push(*at);
        }
        let without = |(path, places): (&str, Vec<usize>)| {
            let text = self.text(path)?;
            if self.kind(path) == Kind::Style {
                return Some((path.to_string(), style::without(&text, &places)));
            }
            let tree = Tree::new(&text);
            let changes = own_styles(&tree).into_iter().map(|own| {
                let inside = places.iter().filter(|at| own.contains(at));
                let inside: Vec<usize> = inside.map(|at| at - own.start).collect();
                let new = style::without(&text[own.clone()], &inside);
                (own, new)
            });
            Some((path.to_string(), crate::links::splice(&text, changes.collect())))
        };
        places.into_iter().filter_map(without).collect()
    }

    /// The links of the text.
    pub fn anchors(&self) -> Vec<Anchor> {
        let chapters: Vec<(String, String)> = self
            .all_chapters()
            .into_iter()
            .filter_map(|path| self.text(&path).map(|text| (path, text)))
            .collect();
        let trees: Vec<(&str, Tree)> =
            chapters.iter().map(|(path, text)| (path.as_str(), Tree::new(text))).collect();
        // Where each id is: the chapter, and the element in it.
        let mut ids: HashMap<(&str, String), (usize, &Element)> = HashMap::new();
        for (place, (path, tree)) in trees.iter().enumerate() {
            for (element, id) in tree.ids() {
                ids.entry((path, id)).or_insert((place, element));
            }
        }
        let lead = |path: &str, link: Option<String>| match link {
            Some(link) if !link.is_empty() => self.read_target(path, &link),
            _ => Target { path: String::new(), id: String::new() },
        };
        let mut found = Vec::new();
        for (path, tree) in &trees {
            let (mut line, mut seen) = (1, 0);
            for element in tree.elements.iter().filter(|element| element.name == "a") {
                let at = element.tag.start;
                line += tree.text[seen..at].matches('\n').count();
                seen = at;
                let id = tree.id(element).unwrap_or_default();
                let target = lead(path, tree.value(element, "href"));
                let place = ids.get(&(target.path.as_str(), target.id.clone()));
                let is_outside = !self.contains(&target.path) && target.path.contains([':', '?'])
                    || target.path.is_empty()
                    || target.path.starts_with("//");
                let is_there = self.contains(&target.path)
                    && (target.id.is_empty()
                        || place.is_some()
                        || self.kind(&target.path) != Kind::Chapter);
                let back = place.filter(|(_, element)| element.name == "a").map(|(at, element)| {
                    let (there, tree) = &trees[*at];
                    let target = lead(there, tree.value(element, "href"));
                    let is_match = !id.is_empty() && target.path == *path && target.id == id;
                    Back { text: tree.read(element.inner.clone()), target, is_match }
                });
                found.push(Anchor {
                    path: path.to_string(),
                    at,
                    line,
                    text: tree.read(element.inner.clone()),
                    is_whole: (!is_outside).then_some(is_there),
                    id,
                    target,
                    back,
                });
            }
        }
        found
    }

    /// The letters and signs of the text of the chapters, and how many there are
    /// of each.
    pub fn characters(&self) -> BTreeMap<char, usize> {
        let mut found = BTreeMap::new();
        for path in self.all_chapters() {
            let Some(text) = self.text(&path) else { continue };
            let tree = Tree::new(&text);
            let Some(body) = tree.find("body") else { continue };
            // The element whose content is no text, while inside it.
            let mut raw = "";
            for part in parts(&text[body.inner.clone()]) {
                let start = body.inner.start;
                let source = &text[start + part.range.start..start + part.range.end];
                match part.kind {
                    Part::Close if part.name == raw => raw = "",
                    _ if !raw.is_empty() => {}
                    Part::Open if matches!(part.name, "script" | "style") => raw = part.name,
                    Part::Text | Part::Data => {
                        let bare = source.strip_prefix("<![CDATA[");
                        let plain = match bare {
                            Some(bare) => bare.trim_end_matches("]]>").into(),
                            None => unescape(source),
                        };
                        for letter in plain.chars().filter(|letter| !letter.is_control()) {
                            *found.entry(letter).or_default() += 1;
                        }
                    }
                    _ => {}
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPF: &str = r#"<package version="3.0"><metadata>
        <meta property="media:active-class">lendo</meta><meta name="cover" content="k"/></metadata>
        <manifest><item id="a" href="a.xhtml"/><item id="b" href="b.xhtml"/>
        <item id="k" href="F/capa.png"/><item id="s" href="F/solta.png"/></manifest>
        <spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#;

    fn book() -> Book {
        let a = "<html><head><link href='e.css'/><style>i.own { a: b }\nq{}</style></head><body>\
            <p class='um sigil_not_in_toc'>&eacute;é<script>z</script></p>\n<p class='um'/>\
            <i class='own'/><u class='nada'/>\
            <a id='v' href='b.xhtml#w'>nota  1</a><a href='b.xhtml#x'/><a href='http://c.d/'>c</a>\
            <img src='F/x.png'/></body></html>";
        let b = "<html><body><a id='w' href='a.xhtml#v'>volta</a><a href='#w'/><a id='z'/>\
            <a href='F/x.png'/><a href='nada.xhtml'/></body></html>";
        let files = [
            ("livro.opf", OPF),
            ("a.xhtml", a),
            ("b.xhtml", b),
            ("e.css", "@import 'f.css';\np.um, h4 { a: url(F/fundo.png) }\n.lendo { }\n"),
            ("f.css", "u { a: b }\nhtml p:novo { }\nh5 { }"),
            ("sem.css", "p { }"),
            ("F/x.png", ""),
            ("F/fundo.png", ""),
            ("F/capa.png", ""),
            ("F/solta.png", ""),
        ];
        Book::new(files.map(|(path, data)| (path.into(), data.into())).into())
    }

    #[test]
    fn what_uses_each_file_is_counted() {
        let book = book();
        let uses = book.uses();
        let count = |path: &str| uses.get(path).copied().unwrap_or(0);
        assert_eq!((count("F/x.png"), count("F/fundo.png"), count("F/capa.png")), (2, 1, 0));
        assert_eq!((count("e.css"), count("f.css"), count("sem.css")), (1, 1, 0));
        assert_eq!(book.unused_media(), ["F/solta.png"]);
        let count = |kind| book.linked("a.xhtml").iter().filter(|it| it.0 == kind).count();
        assert_eq!([Kind::Image, Kind::Style, Kind::Video].map(count), [1, 1, 0]);
    }

    #[test]
    fn each_class_has_the_rule_that_is_of_it() {
        let found: Vec<_> = book()
            .classes()
            .into_iter()
            .map(|it| format!("{} {}.{} {:?}", it.path, it.element, it.class, it.style))
            .collect();
        assert_eq!(
            found,
            [
                "a.xhtml p.um Some((\"e.css\", \"p.um\"))",
                "a.xhtml i.own Some((\"a.xhtml\", \"i.own\"))",
                "a.xhtml u.nada None",
            ]
        );
    }

    #[test]
    fn the_selectors_nothing_uses_are_found_and_go() {
        let book = book();
        let all = book.selectors();
        let user = |selector: &str| &all.iter().find(|it| it.selector == selector).unwrap().user;
        let a = User::File("a.xhtml".into());
        assert_eq!((user("p.um"), user("u"), user("i.own")), (&a, &a, &a));
        assert_eq!(
            (user("h4"), user("q"), user("p")),
            (&User::Nobody, &User::Nobody, &User::Nobody)
        );
        assert_eq!(user("html p:novo"), &User::Unknown);
        for one in &all {
            assert!(book.text(&one.path).unwrap()[one.at..].starts_with(&one.selector));
        }
        let unused = book.unused_selectors();
        let names: Vec<_> = unused.iter().map(|it| it.selector.as_str()).collect();
        assert_eq!(names, ["h4", "h5", "p"]);
        let mut gone: Vec<_> = unused.into_iter().map(|it| (it.path, it.at)).collect();
        gone.extend(all.iter().filter(|it| it.selector == "q").map(|it| (it.path.clone(), it.at)));
        let new: HashMap<_, _> = book.without_selectors(&gone).into_iter().collect();
        assert_eq!(new["f.css"], "u { a: b }\nhtml p:novo { }");
        assert!(new["e.css"].contains("p.um { a: url(F/fundo.png) }\n.lendo"));
        assert_eq!(new["sem.css"], "");
        assert!(new["a.xhtml"].contains("<style>i.own { a: b }</style>"));
    }

    #[test]
    fn the_links_say_where_they_lead_and_whether_there_is_a_way_back() {
        let found: Vec<_> = book()
            .anchors()
            .into_iter()
            .map(|it| {
                let back = it.back.map(|back| (back.text, back.target.path, back.is_match));
                let place = format!("{}#{}", it.target.path, it.target.id);
                (it.line, it.text, place, it.is_whole, back)
            })
            .collect();
        let row = |line, text: &str, place: &str, is_whole, back: Option<(&str, &str, bool)>| {
            let back = back.map(|(text, path, is_match)| (text.into(), path.into(), is_match));
            (line, text.to_string(), place.to_string(), is_whole, back)
        };
        assert_eq!(
            found,
            [
                row(3, "nota 1", "b.xhtml#w", Some(true), Some(("volta", "a.xhtml", true))),
                row(3, "", "b.xhtml#x", Some(false), None),
                row(3, "c", "http://c.d/#", None, None),
                row(1, "volta", "a.xhtml#v", Some(true), Some(("nota 1", "b.xhtml", true))),
                row(1, "", "b.xhtml#w", Some(true), Some(("volta", "a.xhtml", false))),
                row(1, "", "#", None, None),
                row(1, "", "F/x.png#", Some(true), None),
                row(1, "", "nada.xhtml#", Some(false), None),
            ]
        );
    }

    #[test]
    fn only_the_letters_of_the_text_are_counted() {
        let letters = book().characters();
        assert_eq!((letters.get(&'é'), letters.get(&'z')), (Some(&2), None));
        assert!(!letters.contains_key(&'\n'));
    }
}
