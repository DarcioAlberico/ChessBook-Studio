//! Chapters cut in two and put together, with every link still leading to what
//! it did.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

use crate::contents::Target;
use crate::escape::unescape;
use crate::files::New;
use crate::links::{Language, links, splice};
use crate::markup::{Kind as Part, is_reference, parts};
use crate::tree::{Change, Element, Tree, free_id};
use crate::{Book, Kind, Refusal, path};

/// Where the user wants a chapter cut.
pub const SPLIT_MARKER: &str = "<hr class=\"sigil_split_marker\" />";
const MARKERS: [&str; 2] = ["sigil_split_marker", "sigilChapterBreak"];

impl Book {
    /// Cuts a chapter at a place of its text. What is after it goes to a new
    /// file, whose path is given.
    pub fn split(&mut self, path: &str, at: usize) -> Result<String, Refusal> {
        self.check_cut(path)?;
        let text = self.text(path).unwrap_or_default();
        let tree = Tree::new(&text);
        let body = tree.find("body").ok_or(Refusal::Position)?;
        let is_in = body.inner.start <= at && at <= body.inner.end;
        // Not in a tag, nor in what is no text.
        let is_whole = |part: crate::markup::Part| {
            part.range.end <= at || at <= part.range.start || part.kind == Part::Text
        };
        if !is_in || !text.is_char_boundary(at) || !parts(&text).all(is_whole) {
            return Err(Refusal::Position);
        }
        if tree.elements.iter().any(|it| {
            matches!(it.name, "script" | "style") && it.inner.start < at && at < it.inner.end
        }) {
            return Err(Refusal::Position);
        }
        let at = settled(&tree, body, at);
        let new = self.whole(|book| book.cut(path, std::slice::from_ref(&(at..at))))?;
        new.into_iter().next().ok_or(Refusal::Position)
    }

    /// Cuts every chapter at its markers, which go, and gives the new files.
    pub fn split_at_markers(&mut self) -> Result<Vec<String>, Refusal> {
        self.whole(|book| {
            let chapters: Vec<String> = book.chapters().into_iter().map(str::to_string).collect();
            let mut new = Vec::new();
            for path in chapters {
                let text = book.text(&path).unwrap_or_default();
                let cuts = markers(&Tree::new(&text));
                if !cuts.is_empty() {
                    book.check_cut(&path)?;
                    new.extend(book.cut(&path, &cuts)?);
                }
            }
            Ok(new)
        })
    }

    fn check_cut(&self, path: &str) -> Result<(), Refusal> {
        self.check_package()?;
        if self.package().nav() == Some(path) {
            return Err(Refusal::NavigationCut);
        }
        if self.kind(path) != Kind::Chapter || self.package().item(path).is_none() {
            return Err(Refusal::Position);
        }
        self.check_sound(path)
    }

    fn check_sound(&self, path: &str) -> Result<(), Refusal> {
        let text = self.text(path).unwrap_or_default();
        let tree = Tree::new(&text);
        if tree.is_sound && tree.find("body").is_some() {
            Ok(())
        } else {
            Err(Refusal::Broken(path.into()))
        }
    }

    /// Has the text between `cuts` in a file each. The first keeps its path.
    fn cut(&mut self, path: &str, cuts: &[Range<usize>]) -> Result<Vec<String>, Refusal> {
        let text = self.text(path).unwrap_or_default();
        let tree = Tree::new(&text);
        let body = tree.find("body").ok_or(Refusal::Position)?;
        let mut pieces = Vec::new();
        let mut start = body.inner.start;
        let last = body.inner.end..body.inner.end;
        for cut in cuts.iter().chain(std::iter::once(&last)) {
            let (opened, closed) = (reopened(&tree, body, start), closed(&tree, body, cut.start));
            let inside = text[start..cut.start].trim_end();
            let inside = if opened.is_empty() { inside.trim_start() } else { inside };
            pieces.push(format!(
                "{}\n{opened}{inside}{closed}\n{}",
                &text[..body.inner.start],
                &text[body.inner.end..]
            ));
            start = cut.end;
        }
        // The text before the first cut keeps its space.
        let first = cuts.first().map_or(body.inner.end, |cut| cut.start);
        pieces[0] = format!(
            "{}{}\n{}",
            text[..first].trim_end(),
            closed(&tree, body, first),
            &text[body.inner.end..]
        );
        let mut names: Vec<String> = Vec::new();
        for _ in &pieces[1..] {
            let name = self.free_name(path::name(path), &names);
            names.push(format!("{}{name}", path::folder(path)));
        }
        let files: Vec<&str> =
            std::iter::once(path).chain(names.iter().map(String::as_str)).collect();
        // Where each id went.
        let mut places: HashMap<String, &str> = HashMap::new();
        for (file, piece) in files.iter().zip(&pieces) {
            for (_, id) in Tree::new(piece).ids() {
                places.entry(id).or_insert(file);
            }
        }
        let to = |target: &Target| {
            let file = places.get(&target.id).filter(|_| target.path == path)?;
            Some(Target { path: file.to_string(), id: target.id.clone() })
        };
        let pieces: Vec<String> = files
            .iter()
            .zip(&pieces)
            .map(|(file, piece)| self.led(piece, path, file, &to).unwrap_or(piece.clone()))
            .collect();
        let others = self.led_all(&[path], &to);
        let properties = self.package().item(path).map(|item| item.properties.clone());
        let mut pieces = pieces.into_iter();
        let first = pieces.next().unwrap_or_default();
        let new = names.iter().zip(pieces);
        let new = new.map(|(path, text)| New { path: path.clone(), data: text.into() }).collect();
        self.add(new, Some(path))?;
        self.write_text(path, first);
        for (path, text) in others {
            self.write_text(&path, text);
        }
        self.touch();
        // They have what the whole had, but for what is told by looking.
        let ids: Vec<String> = names
            .iter()
            .filter_map(|name| self.package().item(name).map(|item| item.id.clone()))
            .collect();
        let source = crate::opf::set_properties(&self.opf_text(), |id, present| {
            let is_new = ids.iter().any(|it| it == id);
            properties.as_deref().filter(|_| is_new).unwrap_or(present).to_string()
        });
        self.write_opf(source);
        self.touch();
        let all: Vec<&str> =
            std::iter::once(path).chain(names.iter().map(String::as_str)).collect();
        self.refresh_properties(&all)?;
        Ok(names)
    }

    /// The files a merge of these is of: one alone goes into the one before it.
    pub fn to_merge(&self, paths: &[String]) -> Result<Vec<String>, Refusal> {
        self.check_package()?;
        let spine = &self.package().spine;
        let mut places: Vec<usize> = Vec::new();
        for path in paths {
            if self.package().nav() == Some(path) {
                return Err(Refusal::NavigationCut);
            }
            let place = spine.iter().position(|it| it == path);
            places.push(place.ok_or_else(|| Refusal::Unlisted(path.clone()))?);
        }
        places.sort_unstable();
        if let [place] = places[..] {
            let before = place.checked_sub(1).ok_or(Refusal::Alone)?;
            if self.package().nav() == Some(&spine[before]) {
                return Err(Refusal::NavigationCut);
            }
            places.insert(0, before);
        }
        let paths: Vec<String> = places.into_iter().map(|place| spine[place].clone()).collect();
        if paths.len() < 2 {
            return Err(Refusal::Alone);
        }
        paths.iter().try_for_each(|path| self.check_sound(path))?;
        Ok(paths)
    }

    /// Puts chapters together in the first of them, in reading order, and gives
    /// its path.
    pub fn merge(&mut self, paths: &[String]) -> Result<String, Refusal> {
        let paths = self.to_merge(paths)?;
        self.whole(|book| book.join(&paths))
    }

    fn join(&mut self, paths: &[String]) -> Result<String, Refusal> {
        let first = paths[0].clone();
        let texts: Vec<String> =
            paths.iter().map(|path| self.text(path).unwrap_or_default()).collect();
        let trees: Vec<Tree> = texts.iter().map(|text| Tree::new(text)).collect();
        let mut taken: HashSet<String> = trees[0].ids().map(|(_, id)| id).collect();
        // The ones that will come are not to be given to anything else.
        let coming: HashSet<String> =
            trees[1..].iter().flat_map(Tree::ids).map(|(_, id)| id).collect();
        let free = |start: &str, taken: &mut HashSet<String>| loop {
            let id = free_id(start, taken);
            if !coming.contains(&id) {
                return id;
            }
        };
        // What each place is called now.
        let mut now: HashMap<Target, String> = HashMap::new();
        let mut added = Vec::new();
        for (path, tree) in paths.iter().zip(&trees).skip(1) {
            let body = tree.find("body").ok_or_else(|| Refusal::Broken(path.clone()))?;
            let mut changes: Vec<Change> = Vec::new();
            for (element, id) in tree.ids() {
                let is_inside = element.tag.start >= body.inner.start;
                if is_inside && !taken.insert(id.clone()) {
                    let new = free(&format!("{id}-"), &mut taken);
                    changes.extend(tree.set(element, "id", Some(&new)));
                    now.insert(Target { path: path.clone(), id }, new);
                }
            }
            // What a link to the whole file leads to.
            let start = tree.inside(body).find(|it| !matches!(it.name, "script" | "style"));
            let id = start.and_then(|start| tree.id(start));
            let mut anchor = String::new();
            let id = match (id, start) {
                (Some(id), _) => {
                    let place = Target { path: path.clone(), id };
                    now.get(&place).cloned().unwrap_or(place.id)
                }
                (None, start) => {
                    let id = free("section", &mut taken);
                    match start {
                        Some(start) => changes.extend(tree.set(start, "id", Some(&id))),
                        None => anchor = format!("<div id=\"{id}\"></div>"),
                    }
                    id
                }
            };
            now.insert(Target::file(path), id);
            // Only the inside of the body goes.
            changes.push((0..body.inner.start, anchor));
            changes.push((body.inner.end..tree.text.len(), String::new()));
            changes.extend(references(tree, body, path, &now));
            added.push((path, splice(tree.text, changes)));
        }
        let to = |target: &Target| {
            if !paths.contains(&target.path) {
                return None;
            }
            let id = now.get(target).cloned().unwrap_or_else(|| target.id.clone());
            Some(Target { path: first.clone(), id })
        };
        let start = &texts[0];
        let mut whole = self.led(start, &first, &first, &to).unwrap_or(start.clone());
        for (path, text) in &added {
            let text = self.led(text, path, &first, &to).unwrap_or(text.clone());
            let tree = Tree::new(&whole);
            let body = tree.find("body").ok_or_else(|| Refusal::Broken(first.clone()))?;
            let change = tree.append(body, &format!("\n\n  {}", text.trim()));
            whole = splice(&whole, vec![change]);
        }
        let skipped: Vec<&str> = paths.iter().map(String::as_str).collect();
        for (path, text) in self.led_all(&skipped, &to) {
            self.write_text(&path, text);
        }
        self.write_text(&first, whole);
        self.touch();
        self.remove(&paths[1..])?;
        self.refresh_properties(&[&first])?;
        Ok(first)
    }

    /// The other files whose links change when places go where `to` says.
    fn led_all(
        &self,
        skipped: &[&str],
        to: &dyn Fn(&Target) -> Option<Target>,
    ) -> BTreeMap<String, String> {
        let others = self.paths().filter(|path| !skipped.contains(path));
        others
            .filter_map(|path| {
                let text = self.led(&self.text(path)?, path, path, to)?;
                Some((path.to_string(), text))
            })
            .collect()
    }

    /// `text`, which was of the file `was` and is to be of `is`, with its links
    /// leading to where `to` says their places went.
    fn led(
        &self,
        text: &str,
        was: &str,
        is: &str,
        to: &dyn Fn(&Target) -> Option<Target>,
    ) -> Option<String> {
        let language = self.language(was).filter(|_| !was.starts_with("META-INF/"))?;
        let (old, new) = (path::folder(was), path::folder(is));
        let mut changes: Vec<Change> = Vec::new();
        for link in links(text, language) {
            let is_item = || {
                let tag = text[..link.range.start].rfind('<').map_or("", |at| &text[at + 1..]);
                let name = tag.split(char::is_whitespace).next().unwrap_or_default();
                name.rsplit(':').next() == Some("item")
            };
            if self.opf() == Some(was) && is_item() {
                continue;
            }
            let path = if link.address.is_empty() {
                Some(was.to_string())
            } else {
                self.target(old, &link.address)
            };
            let Some(path) = path else { continue };
            let id = path::decode(&unescape(&text[link.mark.clone()]));
            let target = Target { path, id };
            let now = to(&target).unwrap_or_else(|| target.clone());
            let is_moved = old != new && !link.address.is_empty() && !link.address.starts_with('/');
            if now == target && !is_moved && (was == is || !link.address.is_empty()) {
                continue;
            }
            let link_now = match language {
                Language::Markup => self.link(is, &now),
                // It has no places in itself.
                Language::Css => path::encode(&path::relative(new, &now.path)),
            };
            let (address, id) = link_now.split_once('#').unwrap_or((&link_now, ""));
            changes.push((link.range.clone(), address.to_string()));
            if id != &text[link.mark.clone()] {
                let sharp = if link.mark.is_empty() { "#" } else { "" };
                changes.push((link.mark.clone(), format!("{sharp}{id}")));
            }
        }
        (!changes.is_empty()).then(|| splice(text, changes))
    }
}

/// The attributes that name other elements by id, brought up to date.
fn references(
    tree: &Tree,
    body: &Element,
    path: &str,
    now: &HashMap<Target, String>,
) -> Vec<Change> {
    let mut changes = Vec::new();
    for element in tree.inside(body) {
        for (name, value) in tree.attributes(element).filter(|(name, _)| is_reference(name)) {
            let new = |id: &str| {
                let target = Target { path: path.into(), id: id.into() };
                now.get(&target).cloned().unwrap_or_else(|| id.to_string())
            };
            let ids: Vec<String> = value.split_whitespace().map(new).collect();
            let ids = ids.join(" ");
            if ids != value.split_whitespace().collect::<Vec<_>>().join(" ") {
                changes.extend(tree.set(element, name, Some(&ids)));
            }
        }
    }
    changes
}

/// The elements of the body a place is inside of, the outermost first.
fn around<'t, 'a>(
    tree: &'t Tree<'a>,
    body: &Element,
    at: usize,
) -> impl DoubleEndedIterator<Item = &'t Element<'a>> {
    let start = body.tag.start;
    let is_around = move |it: &&Element| {
        it.tag.start > start && it.inner.start <= at && at <= it.inner.end && it.whole.end > at
    };
    tree.elements.iter().filter(is_around)
}

/// The tags that have to be opened again at a place. Their ids are of the ones
/// before it.
fn reopened(tree: &Tree, body: &Element, at: usize) -> String {
    let tag = |element: &Element| {
        let tag = &tree.text[element.tag.clone()];
        let change = tree.set(element, "id", None).map(|(range, new)| {
            (range.start - element.tag.start..range.end - element.tag.start, new)
        });
        splice(tag, change.into_iter().collect())
    };
    around(tree, body, at).map(tag).collect()
}

fn closed(tree: &Tree, body: &Element, at: usize) -> String {
    let tag = |element: &Element| format!("</{}{}>", element.prefix, element.name);
    around(tree, body, at).rev().map(tag).collect()
}

/// A place as far out as it goes without passing over any text, so that no
/// element is left empty on either side.
fn settled(tree: &Tree, body: &Element, mut at: usize) -> usize {
    while let Some(element) = around(tree, body, at).last() {
        if tree.text[element.inner.start..at].trim().is_empty() {
            at = element.whole.start;
        } else if tree.text[at..element.inner.end].trim().is_empty() {
            at = element.whole.end;
        } else {
            break;
        }
    }
    at
}

/// Where the markers are, each with the `div` that has nothing else.
fn markers(tree: &Tree) -> Vec<Range<usize>> {
    let is_marker = |it: &&Element| {
        it.name == "hr" && MARKERS.iter().any(|word| tree.has_word(it, "class", word))
    };
    let whole = |marker: &Element| {
        let alone = tree.parent(marker).filter(|parent| {
            parent.name == "div"
                && tree.text[parent.inner.clone()].trim() == &tree.text[marker.whole.clone()]
        });
        alone.unwrap_or(marker).whole.clone()
    };
    let Some(body) = tree.find("body") else { return Vec::new() };
    tree.inside(body).filter(is_marker).map(whole).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contents::tests::{new, old};

    const A: &str = "O/Texto/a.xhtml";
    const B: &str = "O/Texto/b b.xhtml";

    fn page(body: &str) -> String {
        format!("<html><head><title>t</title></head>\n<body class=\"c\">\n{body}\n</body>\n</html>")
    }

    #[test]
    fn a_chapter_is_cut_where_the_cursor_is_and_its_links_follow() {
        for mut book in [new(), old()] {
            let text = page(
                "<div id='d'><p id='x'>um <b class='n'>dois tres</b></p>\n<p id='y'><a href='#x'>\
                 </a><a href='#y'></a></p></div>",
            );
            book.set_text(A, &text);
            book.set_text(
                B,
                &page("<a href='a.xhtml#y'/><a href='a.xhtml'/><a href='a.xhtml#x'/>"),
            );
            let new = book.split(A, text.find("tres").unwrap()).unwrap();
            assert_eq!(new, "O/Texto/a0001.xhtml");
            let first = page("<div id='d'><p id='x'>um <b class='n'>dois</b></p></div>");
            assert_eq!(book.text(A).unwrap(), first);
            let second = page(
                "<div><p><b class='n'>tres</b></p>\n<p id='y'><a href='a.xhtml#x'></a>\
                 <a href='#y'></a></p></div>",
            );
            assert_eq!(book.text(&new).unwrap(), second);
            assert_eq!(
                book.text(B).unwrap(),
                page("<a href='a0001.xhtml#y'/><a href='a.xhtml'/><a href='a.xhtml#x'/>")
            );
            let place = book.package().spine.iter().position(|it| it == A).unwrap();
            assert_eq!(book.package().spine[place + 1], new);
        }
    }

    #[test]
    fn a_cut_between_elements_leaves_none_empty() {
        let text = page("<div><p>um</p>\n<p>dois</p></div>");
        for (mark, offset) in [("dois", 0), ("um</p>", 2), ("<p>dois", 0)] {
            let mut book = new();
            book.set_text(A, &text);
            let new = book.split(A, text.find(mark).unwrap() + offset).unwrap();
            assert_eq!(book.text(A).unwrap(), page("<div><p>um</p></div>"), "{mark}");
            let second = book.text(&new).unwrap();
            assert_eq!(second.replace("<div>\n", "<div>"), page("<div><p>dois</p></div>"));
        }
    }

    #[test]
    fn a_place_that_cannot_be_cut_is_refused() {
        let mut book = new();
        let text = page("<p>um</p><script>var</script>");
        book.set_text(A, &text);
        let revision = book.revision();
        for mark in ["head", "p>um", "var", "/html"] {
            let refused = book.split(A, text.find(mark).unwrap() + 1);
            assert_eq!(refused, Err(Refusal::Position), "{mark}");
        }
        assert_eq!(book.split("O/nav.xhtml", 0), Err(Refusal::NavigationCut));
        assert_eq!(book.revision(), revision);
        let text = page("<p>um<b></p>");
        book.set_text(A, &text);
        assert_eq!(book.split(A, text.find("um").unwrap()), Err(Refusal::Broken(A.into())));
    }

    #[test]
    fn every_marker_begins_a_file() {
        let mut book = new();
        let marker = "<hr class=\"sigil_split_marker\"/>";
        book.set_text(
            A,
            &page(&format!("<p>1</p>{SPLIT_MARKER}<p id='x'>2</p><div>\n{marker}</div><p>3</p>")),
        );
        let new = book.split_at_markers().unwrap();
        assert_eq!(new, ["O/Texto/a0001.xhtml", "O/Texto/a0002.xhtml"]);
        assert_eq!(book.text(A).unwrap(), page("<p>1</p>"));
        assert_eq!(book.text(&new[0]).unwrap(), page("<p id='x'>2</p>"));
        assert_eq!(book.text(&new[1]).unwrap(), page("<p>3</p>"));
        let spine = &book.package().spine;
        let place = spine.iter().position(|it| it == A).unwrap();
        assert_eq!(spine[place + 1..place + 3], new);
        // The contents led to what is in another file now.
        assert_eq!(book.contents()[0].target.as_ref().unwrap().path, new[0]);
        assert_eq!(book.split_at_markers().unwrap(), Vec::<String>::new());
    }

    #[test]
    fn chapters_are_put_together_and_links_find_what_they_did() {
        for mut book in [new(), old()] {
            book.set_text(
                A,
                &page("<h1 id='x'>A</h1><a href='b%20b.xhtml'/><a href='b%20b.xhtml#x'/>"),
            );
            book.set_text(
                B,
                &page("<p id='x'>B</p><label for='x'/><a href='#x'/><a href='#z'/><i id='z'/>"),
            );
            let paths = [A.to_string(), B.to_string()];
            assert_eq!(book.merge(&paths).unwrap(), A);
            assert!(!book.contains(B) && book.package().item(B).is_none());
            let expected = page(
                "<h1 id='x'>A</h1><a href='#x-1'/><a href='#x-1'/>\n\n  \
                 <p id='x-1'>B</p><label for='x-1'/><a href='#x-1'/><a href='#z'/><i id='z'/>",
            );
            assert_eq!(book.text(A).unwrap(), expected);
            let titles =
                |it: &crate::contents::Entry| (it.title.clone(), it.target.clone().unwrap());
            let contents: Vec<_> = book.contents().iter().map(titles).collect();
            let at = |id: &str| Target { path: A.into(), id: id.into() };
            assert_eq!(contents[0], ("Um & dois".into(), at("x")));
            assert_eq!(contents[1], ("Três".into(), at("x-1")));
        }
    }

    #[test]
    fn a_chapter_of_another_folder_keeps_its_images() {
        let mut book = new();
        let c = book.add_blank(Kind::Chapter, Some(B)).unwrap();
        let moves = [(c, "O/c.xhtml".to_string())].into();
        book.move_files(&moves).unwrap();
        book.set_text("O/c.xhtml", &page("<img src='Fig/g.png'/><p><a href='#n'/></p>"));
        book.set_text(B, &page("<p>b</p>"));
        assert_eq!(book.merge(&["O/c.xhtml".into()]).unwrap(), B);
        let expected =
            page("<p>b</p>\n\n  <img src='../Fig/g.png' id=\"section1\"/><p><a href='#n'/></p>");
        assert_eq!(book.text(B).unwrap(), expected);
    }

    #[test]
    fn what_cannot_be_put_together_is_refused() {
        let mut book = new();
        let first = book.package().spine[0].clone();
        assert_eq!(book.merge(&[first]), Err(Refusal::Alone));
        assert_eq!(book.merge(&["O/nav.xhtml".into(), A.into()]), Err(Refusal::NavigationCut));
        book.set_text(B, "<html><body><p></body></html>");
        assert_eq!(book.merge(&[A.into(), B.into()]), Err(Refusal::Broken(B.into())));
    }
}
