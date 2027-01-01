//! The table of contents: read from the navigation document or the NCX, made
//! from the headings of the chapters, and written back.

use std::collections::{BTreeMap, HashSet};

use crate::escape::escape;
use crate::links::splice;
use crate::tree::{Change, Element, Tree, free_id};
use crate::{Book, Kind, Refusal, create, path};

/// What Sigil marks the headings with that are not to be listed, now and
/// before.
const UNLISTED: &str = "sigil_not_in_toc";
const OLD_UNLISTED: &str = "sigilNotInTOC";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    pub target: Option<Target>,
    pub children: Vec<Entry>,
}

/// A place in the book: a file, or an element of it by its id.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Target {
    pub path: String,
    pub id: String,
}

/// A heading of a chapter.
#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    pub path: String,
    /// From 1 to 6.
    pub level: u8,
    pub title: String,
    pub is_listed: bool,
    /// Where its tag is.
    at: usize,
    /// Whether no text of its file comes before it.
    is_first: bool,
}

impl Target {
    pub fn file(path: &str) -> Target {
        Target { path: path.into(), id: String::new() }
    }
}

impl Book {
    /// The table of contents as it is.
    pub fn contents(&self) -> Vec<Entry> {
        let Some(path) = self.contents_file() else { return Vec::new() };
        let text = self.text(&path).unwrap_or_default();
        if self.kind(&path) == Kind::Contents {
            let tree = Tree::xml(&text);
            let map = tree.find("navMap");
            map.map_or(Vec::new(), |map| self.points(&tree, map, &path))
        } else {
            let tree = Tree::new(&text);
            let list = nav(&tree, "toc").and_then(|nav| child(&tree, nav, &["ol"]));
            list.map_or(Vec::new(), |list| self.items(&tree, list, &path))
        }
    }

    /// The file that has the table of contents.
    fn contents_file(&self) -> Option<String> {
        self.package().nav().map(str::to_string).or_else(|| self.ncx())
    }

    pub(crate) fn ncx(&self) -> Option<String> {
        self.paths().find(|path| self.kind(path) == Kind::Contents).map(str::to_string)
    }

    fn items(&self, tree: &Tree, list: &Element, path: &str) -> Vec<Entry> {
        let item = |item: &Element| {
            let label = child(tree, item, &["a", "span"]);
            let list = child(tree, item, &["ol"]);
            Entry {
                title: label.map_or(String::new(), |label| tree.read(label.inner.clone())),
                target: label
                    .and_then(|label| tree.value(label, "href"))
                    .map(|link| self.read_target(path, &link)),
                children: list.map_or(Vec::new(), |list| self.items(tree, list, path)),
            }
        };
        tree.children(list).filter(|it| it.name == "li").map(item).collect()
    }

    fn points(&self, tree: &Tree, parent: &Element, path: &str) -> Vec<Entry> {
        let point = |point: &Element| Entry {
            title: child(tree, point, &["navLabel"])
                .map_or(String::new(), |label| tree.read(label.inner.clone())),
            target: child(tree, point, &["content"])
                .and_then(|content| tree.value(content, "src"))
                .map(|link| self.read_target(path, &link)),
            children: self.points(tree, point, path),
        };
        tree.children(parent).filter(|it| it.name == "navPoint").map(point).collect()
    }

    /// Where a link of a file leads.
    pub(crate) fn read_target(&self, from: &str, link: &str) -> Target {
        let (address, id) = link.split_once('#').unwrap_or((link, ""));
        let path = if address.is_empty() {
            from.to_string()
        } else {
            self.target(path::folder(from), address).unwrap_or_else(|| address.to_string())
        };
        Target { path, id: path::decode(id) }
    }

    /// The link from a file to a place, as the value of an attribute.
    pub(crate) fn link(&self, from: &str, target: &Target) -> String {
        let id = path::encode(&target.id);
        let mark = if id.is_empty() { id } else { format!("#{id}") };
        let address = if target.path == from && !mark.is_empty() {
            String::new()
        } else if target.path.contains("://") {
            escape(&target.path)
        } else {
            path::encode(&path::relative(path::folder(from), &target.path))
        };
        address + &mark
    }

    /// Has the table of contents say this, under `title` where there was none.
    /// In an EPUB 3 that has an NCX as well, both say it.
    pub fn set_contents(&mut self, entries: &[Entry], title: &str) -> Result<(), Refusal> {
        self.check_package()?;
        let only = [self.start()];
        // It may not be empty.
        let entries = if entries.is_empty() { &only[..] } else { entries };
        let mut texts = Vec::new();
        let nav = self.package().nav().map(str::to_string);
        if let Some(path) = &nav {
            let text = self.text(path).unwrap_or_default();
            let new = self.with_list(&text, path, entries, title);
            texts.push((path.clone(), new.ok_or_else(|| Refusal::Broken(path.clone()))?));
        }
        if nav.is_none() && self.ncx().is_none() {
            self.add_ncx()?;
        }
        if let Some(path) = self.ncx() {
            let text = self.text(&path).unwrap_or_default();
            let new = self.with_points(&text, &path, entries);
            texts.push((path.clone(), new.ok_or(Refusal::Broken(path))?));
        }
        for (path, text) in texts {
            if self.text(&path).as_ref() != Some(&text) {
                self.write_text(&path, text);
                self.touch();
            }
        }
        Ok(())
    }

    /// The first chapter by its name.
    fn start(&self) -> Entry {
        let nav = self.package().nav();
        let chapter = self.package().spine.iter().find(|path| Some(path.as_str()) != nav);
        let path = chapter.map_or("", String::as_str);
        let text = self.text(path).unwrap_or_default();
        let tree = Tree::new(&text);
        let known = tree.elements.iter().filter(|it| level(it).is_some() || it.name == "title");
        let mut titles = known.map(|it| tree.read(it.inner.clone()));
        let title = titles.find(|title| !title.is_empty());
        let title = title.unwrap_or_else(|| path::name(path).to_string());
        Entry { title, target: Some(Target::file(path)), children: Vec::new() }
    }

    fn with_list(
        &self,
        source: &str,
        path: &str,
        entries: &[Entry],
        title: &str,
    ) -> Option<String> {
        let tree = Tree::new(source);
        let indent = |element: &Element| {
            let space = tree.space(element);
            space[space.rfind('\n').map_or(0, |at| at + 1)..].to_string()
        };
        let change = if let Some(nav) = nav(&tree, "toc") {
            let indent = format!("{}  ", indent(nav));
            let list = self.list(path, entries, &indent);
            match child(&tree, nav, &["ol"]) {
                Some(old) => (old.whole.clone(), list),
                None => tree.append(nav, &format!("\n{indent}{list}")),
            }
        } else {
            let body = tree.find("body")?;
            let list = self.list(path, entries, "    ");
            let title = escape(title);
            let nav = format!(
                "\n  <nav epub:type=\"toc\" id=\"toc\" role=\"doc-toc\">\n    <h1>{title}</h1>\n    \
                 {list}\n  </nav>"
            );
            (body.inner.start..body.inner.start, nav)
        };
        Some(splice(source, vec![change]))
    }

    /// The entries as a list whose lines after the first begin with `indent`.
    fn list(&self, from: &str, entries: &[Entry], indent: &str) -> String {
        let mut list = "<ol>".to_string();
        for Entry { title, target, children } in entries {
            let title = escape(title);
            let label = match target {
                Some(target) => format!("<a href=\"{}\">{title}</a>", self.link(from, target)),
                None => format!("<span>{title}</span>"),
            };
            list.push_str(&format!("\n{indent}  <li>\n{indent}    {label}"));
            if !children.is_empty() {
                let children = self.list(from, children, &format!("{indent}    "));
                list.push_str(&format!("\n{indent}    {children}"));
            }
            list.push_str(&format!("\n{indent}  </li>"));
        }
        format!("{list}\n{indent}</ol>")
    }

    fn with_points(&self, source: &str, path: &str, entries: &[Entry]) -> Option<String> {
        let tree = Tree::xml(source);
        let map = tree.find("navMap")?;
        let prefix = map.prefix;
        let mut points = String::new();
        self.write_points(&mut points, prefix, path, entries, "\n    ", &mut 0);
        let mut changes = vec![tree.fill(map, &format!("{points}\n  "))];
        let is_depth =
            |it: &&Element| tree.value(it, "name").is_some_and(|name| name == "dtb:depth");
        if let Some(meta) = tree.elements.iter().find(is_depth) {
            changes.extend(tree.set(meta, "content", Some(&depth(entries).to_string())));
        }
        Some(splice(source, changes))
    }

    /// Has the points of the NCX, and what else in it has a turn, be numbered
    /// from one in the order they are written.
    pub fn renumber_contents(&mut self) -> Result<(), Refusal> {
        self.check_package()?;
        let Some(path) = self.ncx() else { return Err(Refusal::NoNcx) };
        let text = self.text(&path).unwrap_or_default();
        if crate::check::misread(&text).is_some() {
            return Err(Refusal::Broken(path));
        }
        let tree = Tree::xml(&text);
        let is_point = |it: &&Element| it.name == "navPoint";
        let points = tree.elements.iter().filter(is_point);
        // The pages and the lists go after, for no two may have the same turn.
        let others = tree.elements.iter().filter(|it| !is_point(it));
        let others = others.filter(|it| tree.written(it, "playOrder").is_some());
        let mut changes: Vec<Change> = Vec::new();
        for (place, element) in points.chain(others).enumerate() {
            let number = (place + 1).to_string();
            if element.name == "navPoint" {
                let id = format!("navPoint-{number}");
                changes.extend(tree.set(element, "id", Some(&id)));
            }
            changes.extend(tree.set(element, "playOrder", Some(&number)));
        }
        let new = splice(&text, changes);
        if new != text {
            self.write_text(&path, new);
            self.touch();
        }
        Ok(())
    }

    fn write_points(
        &self,
        points: &mut String,
        prefix: &str,
        from: &str,
        entries: &[Entry],
        space: &str,
        number: &mut usize,
    ) {
        for entry in entries {
            *number += 1;
            let title = escape(&entry.title);
            // A point has to lead somewhere.
            let target = first_target(entry).cloned();
            let target = target.or(self.start().target).unwrap_or_default();
            let link = self.link(from, &target);
            points.push_str(&format!(
                "{space}<{prefix}navPoint id=\"navPoint-{number}\" playOrder=\"{number}\">\
                 {space}  <{prefix}navLabel>{space}    <{prefix}text>{title}</{prefix}text>\
                 {space}  </{prefix}navLabel>{space}  <{prefix}content src=\"{link}\"/>"
            ));
            let inside = format!("{space}  ");
            self.write_points(points, prefix, from, &entry.children, &inside, number);
            points.push_str(&format!("{space}</{prefix}navPoint>"));
        }
    }

    pub(crate) fn add_ncx(&mut self) -> Result<(), Refusal> {
        let ncx = create::ncx(&self.package().identifier, &self.package().title, "", "");
        let folder = path::folder(self.opf().unwrap_or_default());
        let path = format!("{folder}{}", self.free_name("toc.ncx", &[]));
        self.add(vec![crate::files::New { path: path.clone(), data: ncx.into() }], None)?;
        let id = self.package().item(&path).map(|item| item.id.clone()).unwrap_or_default();
        let source = self.opf_text();
        let tree = Tree::xml(&source);
        let change = tree.find("spine").and_then(|spine| tree.set(spine, "toc", Some(&id)));
        self.write_opf(splice(&source, change.into_iter().collect()));
        self.touch();
        Ok(())
    }

    /// The table of contents without what leads to `gone`, if anything does.
    pub(crate) fn contents_without(&self, gone: &[String]) -> Option<Vec<Entry>> {
        fn prune(entries: Vec<Entry>, gone: &[String], pruned: &mut bool) -> Vec<Entry> {
            let prune = |mut entry: Entry| {
                let target = &entry.target;
                let is_lost = target.as_ref().is_some_and(|target| gone.contains(&target.path));
                entry.children = prune(entry.children, gone, pruned);
                if is_lost {
                    (entry.target, *pruned) = (None, true);
                }
                (!is_lost || !entry.children.is_empty()).then_some(entry)
            };
            entries.into_iter().filter_map(prune).collect()
        }
        let mut pruned = false;
        let entries = prune(self.contents(), gone, &mut pruned);
        pruned.then_some(entries)
    }

    /// The ids of a file, in their order.
    pub fn ids(&self, path: &str) -> Vec<String> {
        let text = self.text(path).unwrap_or_default();
        Tree::new(&text).ids().map(|(_, id)| id).collect()
    }

    /// The headings of the chapters, in reading order.
    pub fn headings(&self) -> Vec<Heading> {
        let mut headings = Vec::new();
        for path in self.chapters() {
            let text = self.text(path).unwrap_or_default();
            let tree = Tree::new(&text);
            let start = tree.find("body").map_or(0, |body| body.inner.start);
            let mut is_first = true;
            for element in &tree.elements {
                let Some(level) = level(element) else { continue };
                is_first = is_first
                    && element.tag.start >= start
                    && tree.read(start..element.tag.start).is_empty();
                headings.push(Heading {
                    path: path.to_string(),
                    level,
                    title: heading_title(&tree, element),
                    is_listed: !is_unlisted(&tree, element),
                    at: element.tag.start,
                    is_first,
                });
                is_first = false;
            }
        }
        headings
    }

    /// The chapters with a mark at each place the table of contents leads to
    /// where no heading says so. `mark` makes it of the title and of how deep the
    /// entry is, from zero.
    pub fn marked(&self, mark: impl Fn(&str, usize) -> String) -> BTreeMap<String, String> {
        let contents = self.contents();
        let mut entries = Vec::new();
        flatten(&contents, 0, &mut entries);
        let mut marked = BTreeMap::new();
        for path in self.chapters() {
            let text = self.text(path).unwrap_or_default();
            let tree = Tree::new(&text);
            let changes: Vec<Change> = entries
                .iter()
                .filter(|(_, target, title)| target.path == path && !title.is_empty())
                .filter_map(|(depth, target, title)| {
                    let at = unheaded(&tree, &target.id, title)?;
                    Some((at..at, mark(title, *depth)))
                })
                .collect();
            if !changes.is_empty() {
                marked.insert(path.to_string(), splice(&text, changes));
            }
        }
        marked
    }

    /// The chapters that are read in their turn, but for the navigation.
    pub(crate) fn chapters(&self) -> Vec<&str> {
        let mut seen = HashSet::new();
        let package = self.package();
        let spine = package.spine.iter().map(String::as_str);
        spine
            .filter(|path| Some(*path) != package.nav() && self.kind(path) == Kind::Chapter)
            .filter(|path| seen.insert(*path))
            .collect()
    }

    /// Changes the headings into these, which are the ones there are, and makes
    /// the table of contents of them.
    pub fn set_headings(&mut self, headings: &[Heading], title: &str) -> Result<(), Refusal> {
        self.check_package()?;
        let texts: BTreeMap<String, String> = self
            .chapters()
            .into_iter()
            .filter_map(|path| Some((path.to_string(), self.text(path)?)))
            .collect();
        let trees: BTreeMap<&str, Tree> =
            texts.iter().map(|(path, text)| (path.as_str(), Tree::new(text))).collect();
        let mut taken: HashSet<String> =
            trees.values().flat_map(Tree::ids).map(|(_, id)| id).collect();
        let mut changes: BTreeMap<&str, Vec<Change>> = BTreeMap::new();
        let mut listed = Vec::new();
        for heading in headings {
            let Some((path, tree)) = trees.get_key_value(heading.path.as_str()) else { continue };
            let Some(element) = tree.at(heading.at).filter(|it| level(it).is_some()) else {
                continue;
            };
            let changes = changes.entry(path).or_default();
            change_heading(tree, element, heading, changes);
            if !heading.is_listed || heading.title.trim().is_empty() {
                continue;
            }
            let id = if heading.is_first {
                String::new()
            } else {
                tree.id(element).unwrap_or_else(|| {
                    let id = free_id("sigil_toc_id_", &mut taken);
                    changes.extend(tree.set(element, "id", Some(&id)));
                    id
                })
            };
            let target = Some(Target { path: heading.path.clone(), id });
            let entry = Entry { title: heading.title.clone(), target, children: Vec::new() };
            listed.push((heading.level, entry));
        }
        let changed: Vec<(String, String)> = changes
            .into_iter()
            .filter(|(_, changes)| !changes.is_empty())
            .map(|(path, changes)| (path.to_string(), splice(&texts[path], changes)))
            .collect();
        // Which may be refused, and then nothing changes.
        self.set_contents(&nest(listed), title)?;
        for (path, text) in changed {
            self.write_text(&path, text);
            self.touch();
        }
        Ok(())
    }
}

fn change_heading(tree: &Tree, element: &Element, new: &Heading, changes: &mut Vec<Change>) {
    if level(element) != Some(new.level) {
        let start = element.tag.start + 1 + element.prefix.len();
        changes.push((start + 1..start + 2, new.level.to_string()));
        let written = &tree.text[element.inner.end..element.whole.end];
        if written.starts_with("</") {
            let start = element.inner.end + 2 + element.prefix.len();
            changes.push((start + 1..start + 2, new.level.to_string()));
        }
    }
    if heading_title(tree, element) != new.title {
        changes.extend(tree.set(element, "title", Some(new.title.trim())));
    }
    if is_unlisted(tree, element) == new.is_listed {
        let class = tree.value(element, "class").unwrap_or_default();
        let mut words: Vec<&str> =
            class.split_whitespace().filter(|it| ![UNLISTED, OLD_UNLISTED].contains(it)).collect();
        if !new.is_listed {
            words.push(UNLISTED);
        }
        let class = words.join(" ");
        changes.extend(tree.set(
            element,
            "class",
            Some(&class).filter(|it| !it.is_empty()).map(String::as_str),
        ));
    }
}

fn is_unlisted(tree: &Tree, element: &Element) -> bool {
    [UNLISTED, OLD_UNLISTED].iter().any(|word| tree.has_word(element, "class", word))
}

/// What a heading is listed as: its `title`, or its text, or what is said of
/// the image in its place.
fn heading_title(tree: &Tree, element: &Element) -> String {
    let squeeze = |text: String| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let said = tree.value(element, "title").map(squeeze).filter(|title| !title.is_empty());
    said.unwrap_or_else(|| {
        let text = tree.read(element.inner.clone());
        let mut inside = tree.inside(element).filter(|_| text.is_empty());
        inside.find_map(|it| tree.value(it, "alt")).map_or(text, squeeze)
    })
}

/// The level of an element that is a heading.
fn level(element: &Element) -> Option<u8> {
    match element.name.as_bytes() {
        [b'h' | b'H', digit @ b'1'..=b'6'] => Some(digit - b'0'),
        _ => None,
    }
}

/// The entries that lead somewhere, in their order, and how deep each is.
fn flatten<'e>(entries: &'e [Entry], depth: usize, all: &mut Vec<(usize, &'e Target, &'e str)>) {
    for entry in entries {
        all.extend(entry.target.as_ref().map(|target| (depth, target, entry.title.trim())));
        flatten(&entry.children, depth + 1, all);
    }
}

/// Where a mark for the element with an id goes, or for the whole chapter where
/// there is no id. Nowhere if a heading there is enough.
fn unheaded(tree: &Tree, id: &str, title: &str) -> Option<usize> {
    let (start, at) = if id.is_empty() {
        let body = tree.find("body")?;
        (body.inner.start, body.inner.start)
    } else {
        let (element, _) = tree.ids().find(|(_, it)| it == id)?;
        let holds_nothing =
            tree.text[element.tag.clone()].ends_with("/>") || crate::markup::is_empty(element.name);
        // Inside it, so that both are on the same page.
        let at = if holds_nothing { element.tag.start } else { element.tag.end };
        (element.tag.start, at)
    };
    let says_so = |heading: &Element| {
        let from = heading.whole.start;
        heading.whole.contains(&start)
            || from >= start
                && (tree.read(start..from).trim().is_empty()
                    || heading_title(tree, heading) == title)
    };
    let mut headings = tree.elements.iter().filter(|element| level(element).is_some());
    (!headings.any(says_so)).then_some(at)
}

/// Puts each entry under the last one before it of a lesser level.
fn nest(listed: Vec<(u8, Entry)>) -> Vec<Entry> {
    // The entries still open to more, each with its level.
    let mut open: Vec<(u8, Entry)> = vec![(0, Entry::default())];
    let close = |open: &mut Vec<(u8, Entry)>| {
        if let Some((_, last)) = open.pop()
            && let Some((_, parent)) = open.last_mut()
        {
            parent.children.push(last);
        }
    };
    for (level, entry) in listed {
        while open.last().is_some_and(|(last, _)| *last >= level) {
            close(&mut open);
        }
        open.push((level, entry));
    }
    while open.len() > 1 {
        close(&mut open);
    }
    open.pop().map_or(Vec::new(), |(_, root)| root.children)
}

fn first_target(entry: &Entry) -> Option<&Target> {
    entry.target.as_ref().or_else(|| entry.children.iter().find_map(first_target))
}

fn depth(entries: &[Entry]) -> usize {
    entries.iter().map(|entry| 1 + depth(&entry.children)).max().unwrap_or(0)
}

/// The list of a navigation document that is of this type.
pub(crate) fn nav<'t, 'a>(tree: &'t Tree<'a>, word: &str) -> Option<&'t Element<'a>> {
    tree.elements.iter().find(|it| it.name == "nav" && tree.has_word(it, "type", word))
}

pub(crate) fn child<'t, 'a>(
    tree: &'t Tree<'a>,
    parent: &Element,
    names: &[&str],
) -> Option<&'t Element<'a>> {
    tree.children(parent).find(|it| names.contains(&it.name))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const NAV: &str = r##"<html xmlns:epub="e"><body>
  <nav epub:type="toc" id="toc">
    <h1>Conteúdo</h1>
    <ol>
      <li><a href="Texto/a.xhtml#x">Um &amp; <i>dois</i></a>
        <ol><li><a href="Texto/a.xhtml#y%20z">Dentro</a></li></ol></li>
      <li><a href="Texto/b%20b.xhtml">Três</a></li>
    </ol>
  </nav>
</body></html>"##;

    const NCX: &str = r##"<ncx><head><meta name="dtb:depth" content="9"/></head><navMap>
    <navPoint id="p"><navLabel><text>Um &amp; dois</text></navLabel><content src="Texto/a.xhtml#x"/>
      <navPoint><navLabel><text>Dentro</text></navLabel><content src="Texto/a.xhtml#y%20z"/></navPoint>
    </navPoint>
    <navPoint><navLabel><text>Três</text></navLabel><content src="Texto/b%20b.xhtml"/></navPoint>
  </navMap></ncx>"##;

    #[test]
    fn what_is_listed_and_has_no_heading_is_marked() {
        let nav = "<html><body><nav epub:type='toc'><ol>\
            <li><a href='Texto/a.xhtml'>A</a><ol>\
            <li><a href='Texto/a.xhtml#g1'>Jogo &amp; 1</a></li>\
            <li><a href='Texto/a.xhtml#g2'>Jogo 2</a></li>\
            <li><a href='Texto/a.xhtml#g3'>Jogo 3</a></li>\
            <li><a href='Texto/a.xhtml#nada'>Nada</a></li></ol></li>\
            <li><a href='Texto/b%20b.xhtml'>Três</a></li></ol></nav></body></html>";
        let mut book = new();
        book.set_text("O/nav.xhtml", nav);
        let page = "<html><body><h1>A</h1><div id='g1'><p>e4</p></div><div id='g2'><h2>x</h2>\
            </div><p>d4<br id='g3'/></p></body></html>";
        book.set_text("O/Texto/a.xhtml", page);
        let marked = book.marked(|title, depth| format!("[{depth} {title}]"));
        let page = page
            .replace("'g1'>", "'g1'>[1 Jogo & 1]")
            .replace("<br id='g3'", "[1 Jogo 3]<br id='g3'");
        assert_eq!(marked["O/Texto/a.xhtml"], page);
        // Its headings come after some text, and say something else.
        assert!(marked["O/Texto/b b.xhtml"].starts_with("<html><body>[0 Três]<p>antes"));
        assert_eq!(marked.len(), 2);
    }

    #[test]
    fn the_points_are_numbered_and_the_rest_stays() {
        let ncx = NCX.replace(
            "</navMap>",
            "</navMap><pageList><pageTarget playOrder='2'><content src='a'/></pageTarget></pageList>",
        );
        let mut book = old();
        book.set_text("O/toc.ncx", &ncx);
        let before = book.contents();
        book.renumber_contents().unwrap();
        let text = book.text("O/toc.ncx").unwrap();
        for written in [
            "<navPoint id=\"navPoint-1\" playOrder=\"1\"><navLabel><text>Um",
            "<navPoint id=\"navPoint-2\" playOrder=\"2\"><navLabel><text>Dentro",
            "<navPoint id=\"navPoint-3\" playOrder=\"3\"><navLabel><text>Tr",
            "<pageTarget playOrder='4'>",
        ] {
            assert!(text.contains(written), "{written} in {text}");
        }
        assert_eq!(book.contents(), before);
        let revision = book.revision();
        book.renumber_contents().unwrap();
        assert_eq!(book.revision(), revision);
    }

    fn book(opf: &str, more: (&str, &str)) -> Book {
        let files = [
            ("mimetype", "application/epub+zip"),
            (
                "META-INF/container.xml",
                "<container><rootfile full-path='O/livro.opf'/></container>",
            ),
            ("O/livro.opf", opf),
            more,
            (
                "O/Texto/a.xhtml",
                "<html><body><h1 id='x'>A</h1><h2>A <b>1</b></h2><p>a</p></body></html>",
            ),
            (
                "O/Texto/b b.xhtml",
                "<html><body><p>antes</p><h3 class='c sigil_not_in_toc'>B</h3>\
                 <h1 title='Outro'>B</h1></body></html>",
            ),
            ("O/e.css", "p{}"),
            ("O/Fig/f 1.png", "png"),
            ("O/Fig/g.png", "png"),
        ];
        let book = Book::new(files.map(|(path, data)| (path.into(), data.into())).into());
        assert_eq!(book.problem(), None);
        book
    }

    const ITEMS: &str = "<item id='a' href='Texto/a.xhtml' media-type='application/xhtml+xml'/>
    <item id='b' href='Texto/b%20b.xhtml' media-type='application/xhtml+xml'/>
    <item id='e' href='e.css' media-type='text/css'/>
    <item id='f' href='Fig/f%201.png' media-type='image/png'/>
    <item id='g' href='Fig/g.png' media-type='image/png'/>";

    /// An EPUB 3 of two chapters.
    pub(crate) fn new() -> Book {
        let opf = format!(
            "<package version='3.0'><metadata/>\n  <manifest>\n    {ITEMS}\n    \
             <item id='n' href='nav.xhtml' media-type='application/xhtml+xml' properties='nav'/>\n  \
             </manifest>\n  <spine><itemref idref='a'/><itemref idref='b'/>\
             <itemref idref='n' linear='no'/></spine>\n</package>"
        );
        book(&opf, ("O/nav.xhtml", NAV))
    }

    /// The same as an EPUB 2.
    pub(crate) fn old() -> Book {
        let opf = format!(
            "<package version='2.0'><metadata/>\n  <manifest>\n    {ITEMS}\n    \
             <item id='n' href='toc.ncx' media-type='application/x-dtbncx+xml'/>\n  </manifest>\n  \
             <spine toc='n'><itemref idref='a'/><itemref idref='b'/></spine>\n</package>"
        );
        book(&opf, ("O/toc.ncx", NCX))
    }

    fn entry(title: &str, path: &str, id: &str, children: Vec<Entry>) -> Entry {
        let target = Some(Target { path: path.into(), id: id.into() });
        Entry { title: title.into(), target, children }
    }

    const A: &str = "O/Texto/a.xhtml";
    const B: &str = "O/Texto/b b.xhtml";

    fn entries() -> Vec<Entry> {
        let inside = vec![entry("Dentro", A, "y z", Vec::new())];
        vec![entry("Um & dois", A, "x", inside), entry("Três", B, "", Vec::new())]
    }

    #[test]
    fn the_contents_are_read_as_they_are_nested() {
        assert_eq!(new().contents(), entries());
        assert_eq!(old().contents(), entries());
    }

    #[test]
    fn the_contents_are_written_and_what_is_around_them_stays() {
        let mut contents = entries();
        contents[1].children.push(Entry { title: "Só <texto>".into(), ..Entry::default() });
        let mut book = new();
        book.set_contents(&contents, "Título").unwrap();
        let nav = book.text("O/nav.xhtml").unwrap();
        let expected = r##"    <h1>Conteúdo</h1>
    <ol>
      <li>
        <a href="Texto/a.xhtml#x">Um &amp; dois</a>
        <ol>
          <li>
            <a href="Texto/a.xhtml#y%20z">Dentro</a>
          </li>
        </ol>
      </li>
      <li>
        <a href="Texto/b%20b.xhtml">Três</a>
        <ol>
          <li>
            <span>Só &lt;texto&gt;</span>
          </li>
        </ol>
      </li>
    </ol>
  </nav>
"##;
        assert!(nav.contains(expected), "{nav}");
        assert_eq!(book.contents(), contents);
        let mut book = old();
        book.set_contents(&entries(), "Título").unwrap();
        let ncx = book.text("O/toc.ncx").unwrap();
        let expected = r##"<ncx><head><meta name="dtb:depth" content="2"/></head><navMap>
    <navPoint id="navPoint-1" playOrder="1">
      <navLabel>
        <text>Um &amp; dois</text>
      </navLabel>
      <content src="Texto/a.xhtml#x"/>
      <navPoint id="navPoint-2" playOrder="2">"##;
        assert!(ncx.starts_with(expected), "{ncx}");
        assert_eq!(book.contents(), entries());
        // What says nothing new changes nothing.
        let revision = book.revision();
        book.set_contents(&entries(), "Título").unwrap();
        assert_eq!(book.revision(), revision);
    }

    #[test]
    fn a_book_without_contents_is_given_some() {
        let mut book = new();
        book.set_text("O/nav.xhtml", "<html><body>\n</body></html>");
        book.set_contents(&entries(), "Título").unwrap();
        assert_eq!(book.contents(), entries());
        let nav = book.text("O/nav.xhtml").unwrap();
        assert!(nav.contains("role=\"doc-toc\">\n    <h1>Título</h1>\n    <ol>"), "{nav}");
        // One that is empty leads to the first chapter.
        book.set_contents(&[], "").unwrap();
        assert_eq!(book.contents(), [entry("A", A, "", Vec::new())]);
        let mut book = old();
        book.set_text("O/livro.opf", &book.text("O/livro.opf").unwrap().replace(" toc='n'", ""));
        book.files.remove("O/toc.ncx");
        let opf = book.text("O/livro.opf").unwrap();
        let ncx = "<item id='n' href='toc.ncx' media-type='application/x-dtbncx+xml'/>";
        book.set_text("O/livro.opf", &opf.replace(ncx, ""));
        assert_eq!(book.contents(), []);
        book.set_contents(&entries(), "").unwrap();
        assert_eq!(book.contents(), entries());
        assert!(book.text("O/livro.opf").unwrap().contains("<spine toc=\"toc.ncx\">"));
    }

    #[test]
    fn a_file_taken_out_leaves_the_contents_too() {
        for mut book in [new(), old()] {
            book.remove(&[A.into()]).unwrap();
            assert_eq!(book.contents(), [entry("Três", B, "", Vec::new())]);
        }
        let mut book = new();
        let mut contents = entries();
        contents[0].children[0].target = Some(Target::file(B));
        book.set_contents(&contents, "").unwrap();
        book.remove(&[A.into()]).unwrap();
        // It still has something under it.
        assert_eq!(book.contents()[0].target, None);
        assert_eq!(book.contents()[0].children.len(), 1);
    }

    #[test]
    fn the_contents_are_made_of_the_headings() {
        let mut book = new();
        let mut headings = book.headings();
        let found: Vec<_> =
            headings.iter().map(|it| (it.level, it.title.as_str(), it.is_listed)).collect();
        let expected = [(1, "A", true), (2, "A 1", true), (3, "B", false), (1, "Outro", true)];
        assert_eq!(found, expected);
        book.set_headings(&headings, "").unwrap();
        // Only the ones that need an id are given one.
        let a = "<h1 id='x'>A</h1><h2 id=\"sigil_toc_id_1\">A <b>1</b></h2>";
        assert!(book.text(A).unwrap().contains(a), "{}", book.text(A).unwrap());
        let inside = vec![entry("A 1", A, "sigil_toc_id_1", Vec::new())];
        let last = entry("Outro", B, "sigil_toc_id_2", Vec::new());
        assert_eq!(book.contents(), [entry("A", A, "", inside), last]);
        let revision = book.revision();
        book.set_headings(&book.headings(), "").unwrap();
        assert_eq!(book.revision(), revision);
        headings = book.headings();
        (headings[1].title, headings[1].level) = ("Novo \"n\"".into(), 3);
        headings[2].is_listed = true;
        headings[3].is_listed = false;
        book.set_headings(&headings, "").unwrap();
        let a = "<h3 id=\"sigil_toc_id_1\" title=\"Novo &quot;n&quot;\">A <b>1</b></h3>";
        assert!(book.text(A).unwrap().contains(a), "{}", book.text(A).unwrap());
        let b = "<h3 class='c' id=\"sigil_toc_id_3\">B</h3>\
            <h1 title='Outro' id=\"sigil_toc_id_2\" class=\"sigil_not_in_toc\">B</h1>";
        assert!(book.text(B).unwrap().contains(b), "{}", book.text(B).unwrap());
        let said = |it: &Heading| (it.level, it.title.clone(), it.is_listed);
        let now: Vec<_> = book.headings().iter().map(said).collect();
        assert_eq!(now, headings.iter().map(said).collect::<Vec<_>>());
        let titles: Vec<_> =
            book.contents()[0].children.iter().map(|it| it.title.clone()).collect();
        assert_eq!(titles, ["Novo \"n\"", "B"]);
    }
}
