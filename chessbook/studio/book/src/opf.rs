//! Changes to the package document that leave the rest of it as it was written.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use roxmltree::Node;

use crate::escape::escape;
use crate::links::splice;
use crate::package::{elements, parse};
use crate::path;
use crate::tree::{Element, Tree};

type Change = (Range<usize>, String);

/// A file to be listed.
pub(crate) struct Listed<'a> {
    pub name: &'a str,
    pub href: String,
    pub media_type: &'a str,
    /// Whether it is also to be read in its turn.
    pub is_chapter: bool,
}

/// Lists files, the chapters after the one whose id is `after` or else last.
pub(crate) fn add(source: &str, files: &[Listed], after: Option<&str>) -> Result<String, String> {
    let document = parse(source)?;
    let root = document.root_element();
    let mut taken: HashSet<String> =
        root.descendants().filter_map(|node| node.attribute("id")).map(str::to_string).collect();
    let (mut items, mut entries) = (Vec::new(), Vec::new());
    for file in files {
        let id = free_id(file.name, &mut taken);
        let (href, media_type) = (&file.href, file.media_type);
        items.push(format!(r#"item id="{id}" href="{href}" media-type="{media_type}"/>"#));
        if file.is_chapter {
            entries.push(format!(r#"itemref idref="{id}"/>"#));
        }
    }
    let mut changes = vec![insert(source, element(root, "manifest")?, "item", None, &items)];
    if !entries.is_empty() {
        let after = after.map(|id| ("idref", id));
        changes.push(insert(source, element(root, "spine")?, "itemref", after, &entries));
    }
    Ok(splice(source, changes))
}

/// Takes out the files whose ids are in `gone`, with whatever speaks of them.
/// `is_lost` says whether a link leads to one.
pub(crate) fn remove(
    source: &str,
    gone: &HashSet<&str>,
    is_lost: impl Fn(&str) -> bool,
) -> Result<String, String> {
    let document = parse(source)?;
    let root = document.root_element();
    let names = |node: Node, key| node.attribute(key).is_some_and(|id| gone.contains(id));
    let is_reference = |node: &Node| {
        node.tag_name().name() == "reference" && node.attribute("href").is_some_and(&is_lost)
    };
    let mut changes: Vec<Change> = Vec::new();
    for node in root.descendants().filter(Node::is_element) {
        let goes = match node.tag_name().name() {
            "item" => names(node, "id"),
            "itemref" => names(node, "idref"),
            // It may not be empty.
            "guide" => {
                let mut references = node.children().filter(Node::is_element).peekable();
                references.peek().is_some() && references.all(|node| is_reference(&node))
            }
            "reference" => is_reference(&node),
            "meta" => {
                let refines = node.attribute("refines").and_then(|id| id.strip_prefix('#'));
                node.attribute("name") == Some("cover") && names(node, "content")
                    || refines.is_some_and(|id| gone.contains(id))
            }
            _ => false,
        };
        if goes {
            let range = with_space(source, node.range());
            // One inside another goes with it.
            if changes.last().is_none_or(|(last, _)| last.end <= range.start) {
                changes.push((range, String::new()));
            }
            continue;
        }
        for attribute in node.attributes() {
            if ["toc", "fallback", "media-overlay"].contains(&attribute.name())
                && gone.contains(attribute.value())
            {
                changes.push((with_space(source, attribute.range()), String::new()));
            }
        }
    }
    Ok(splice(source, changes))
}

/// Has the chapters with these ids read in this order, in the places they have
/// now. One that was not to be read in its turn now is.
pub(crate) fn reorder(source: &str, order: &[&str]) -> Result<String, String> {
    let document = parse(source)?;
    let spine = element(document.root_element(), "spine")?;
    let mut places: Vec<Range<usize>> = Vec::new();
    let mut present: HashMap<&str, &str> = HashMap::new();
    for entry in elements(spine, "itemref") {
        let id = entry.attribute("idref").unwrap_or_default();
        if order.contains(&id) && !present.contains_key(id) {
            present.insert(id, &source[entry.range()]);
            places.push(entry.range());
        }
    }
    let prefix = prefix(source, spine);
    let mut entries: Vec<String> = order
        .iter()
        .map(|id| match present.get(id) {
            Some(entry) => entry.to_string(),
            None => format!(r#"<{prefix}itemref idref="{}"/>"#, escape(id)),
        })
        .collect();
    let Some(last) = places.last() else {
        let entries: Vec<String> =
            entries.iter().map(|entry| entry[1 + prefix.len()..].to_string()).collect();
        return Ok(splice(source, vec![insert(source, spine, "itemref", None, &entries)]));
    };
    let more = entries.split_off(places.len() - 1);
    entries.push(more.join(&source[space_before(source, last.start)..last.start]));
    Ok(splice(source, places.into_iter().zip(entries).collect()))
}

/// Adds an identifier that is a UUID, or gives `None` when nothing tells how to
/// write one.
pub(crate) fn identify(source: &str, uuid: &str) -> Result<Option<String>, String> {
    let document = parse(source)?;
    let Ok(metadata) = element(document.root_element(), "metadata") else { return Ok(None) };
    let known = ["identifier", "title", "language"];
    let Some(like) = known.iter().find_map(|name| elements(metadata, name).next()) else {
        return Ok(None);
    };
    let prefix = prefix(source, like).trim_end_matches(':');
    let (name, declared) = match prefix {
        "" => ("identifier".to_string(), "xmlns".to_string()),
        prefix => (format!("{prefix}:identifier"), format!("xmlns:{prefix}")),
    };
    // Its prefix may be of that element alone.
    let known = metadata.lookup_namespace_uri((!prefix.is_empty()).then_some(prefix));
    let declaration = match like.tag_name().namespace().filter(|uri| known != Some(uri)) {
        Some(uri) => format!(" {declared}=\"{}\"", escape(uri)),
        None => String::new(),
    };
    let space = &source[space_before(source, like.range().start)..like.range().start];
    let text = format!("{space}<{name}{declaration}>urn:uuid:{uuid}</{name}>");
    let at = like.range().end;
    Ok(Some(splice(source, vec![(at..at, text)])))
}

/// The id of the image on the cover, as an EPUB 2 says it.
pub(crate) fn cover(tree: &Tree) -> Option<String> {
    tree.value(cover_meta(tree)?, "content")
}

fn cover_meta<'t, 'a>(tree: &'t Tree<'a>) -> Option<&'t Element<'a>> {
    let is_it = |it: &&Element| it.name == "meta" && tree.written(it, "name") == Some("cover");
    tree.elements.iter().find(is_it)
}

/// Says which image is on the cover, unless there is no place to say it.
pub(crate) fn set_cover(source: &str, id: &str) -> Option<String> {
    let tree = Tree::xml(source);
    let change = match cover_meta(&tree) {
        Some(meta) => tree.set(meta, "content", Some(id)),
        None => {
            let metadata = tree.find("metadata")?;
            let space = match tree.children(metadata).last() {
                Some(last) => tree.space(last).to_string(),
                None => format!("{}  ", tree.space(metadata)),
            };
            let (prefix, id) = (metadata.prefix, escape(id));
            let meta = format!("{space}<{prefix}meta name=\"cover\" content=\"{id}\"/>");
            Some(tree.append(metadata, &meta))
        }
    };
    Some(splice(source, change.into_iter().collect()))
}

/// Gives each file of the list the properties `new` makes of its id and the ones
/// it has.
pub(crate) fn set_properties(source: &str, new: impl Fn(&str, &str) -> String) -> String {
    let tree = Tree::xml(source);
    let items = tree.elements.iter().filter(|element| element.name == "item");
    let changes = items.filter_map(|item| {
        let present = tree.value(item, "properties").unwrap_or_default();
        let new = new(&tree.id(item)?, &present);
        let words = (!new.is_empty()).then_some(new.as_str());
        if new == present { None } else { tree.set(item, "properties", words) }
    });
    splice(source, changes.collect())
}

/// Has the id of each file of the list be made of its name, wherever it is said.
pub(crate) fn rebase(source: &str) -> String {
    let tree = Tree::xml(source);
    let items = || tree.elements.iter().filter(|it| it.name == "item");
    let name = |item: &Element| {
        let href = tree.value(item, "href").unwrap_or_default();
        path::name(&path::decode(&href)).to_string()
    };
    let is_item = |element: &Element| element.name == "item";
    let mut taken: HashSet<String> =
        tree.ids().filter(|(element, _)| !is_item(element)).map(|(_, id)| id).collect();
    // The ones that are right already stay.
    let mut new: HashMap<String, String> = HashMap::new();
    for item in items() {
        let Some(id) = tree.id(item) else { continue };
        if id == id_of(&name(item)) && taken.insert(id.clone()) {
            new.insert(id.clone(), id);
        }
    }
    for item in items() {
        let Some(id) = tree.id(item).filter(|id| !new.contains_key(id)) else { continue };
        let free = free_id(&name(item), &mut taken);
        new.insert(id, free);
    }
    let mut changes = Vec::new();
    for element in &tree.elements {
        let is_cover =
            element.name == "meta" && tree.value(element, "name").as_deref() == Some("cover");
        let keys: &[&str] = match element.name {
            "item" => &["id", "fallback", "media-overlay"],
            "itemref" => &["idref"],
            "spine" => &["toc"],
            "meta" if is_cover => &["content"],
            "mediaType" => &["handler"],
            _ => &["refines"],
        };
        for key in keys {
            let Some(present) = tree.value(element, key) else { continue };
            let bare = present.strip_prefix('#').unwrap_or(&present);
            if let Some(id) = new.get(bare).filter(|id| *id != bare) {
                let sign = if present.starts_with('#') { "#" } else { "" };
                changes.extend(
                    tree.written_range(element, key).map(|range| (range, format!("{sign}{id}"))),
                );
            }
        }
    }
    splice(source, changes)
}

/// Gives each file of the list the type that `new` makes of its address and the
/// one it has.
pub(crate) fn set_types(source: &str, new: impl Fn(&str, &str) -> Option<String>) -> String {
    let tree = Tree::xml(source);
    let items = tree.elements.iter().filter(|element| element.name == "item");
    let changes = items.filter_map(|item| {
        let present = tree.value(item, "media-type").unwrap_or_default();
        let new = new(&tree.value(item, "href")?, &present)?;
        tree.set(item, "media-type", Some(&new))
    });
    splice(source, changes.collect())
}

/// `range` and the space before it.
pub(crate) fn with_space(source: &str, range: Range<usize>) -> Range<usize> {
    space_before(source, range.start)..range.end
}

fn space_before(source: &str, at: usize) -> usize {
    source[..at].trim_end().len()
}

/// Puts elements in `parent`, after the child whose attribute is as `after`
/// says or else after the last. `new` has them without `<` and prefix.
fn insert(
    source: &str,
    parent: Node,
    child: &'static str,
    after: Option<(&str, &str)>,
    new: &[String],
) -> Change {
    let prefix = prefix(source, parent);
    let named = after.and_then(|(key, value)| {
        elements(parent, child).find(|node| node.attribute(key) == Some(value))
    });
    let write = |space: &str| -> String {
        new.iter().map(|element| format!("{space}<{prefix}{element}")).collect()
    };
    if let Some(sibling) = named.or_else(|| elements(parent, child).last()) {
        let range = sibling.range();
        let space = &source[space_before(source, range.start)..range.start];
        return (range.end..range.end, write(space));
    }
    let range = parent.range();
    let outside = &source[space_before(source, range.start)..range.start];
    let outside = &outside[outside.rfind('\n').unwrap_or(0)..];
    let inside = write(&format!("{outside}  "));
    let written = &source[range.clone()];
    match written.rfind("</") {
        Some(close) => {
            let at = range.start + written[..close].trim_end().len();
            (at..at, inside)
        }
        None => {
            let name = tag_name(source, parent);
            (range.end - "/>".len()..range.end, format!(">{inside}{outside}</{name}>"))
        }
    }
}

fn element<'a>(root: Node<'a, 'a>, name: &'static str) -> Result<Node<'a, 'a>, String> {
    elements(root, name).next().ok_or_else(|| format!("no <{name}>"))
}

/// The name of an element as it is written, prefix and all.
fn tag_name<'a>(source: &'a str, node: Node) -> &'a str {
    let tag = &source[node.range().start + 1..];
    let ends = |letter: char| letter.is_whitespace() || ">/".contains(letter);
    &tag[..tag.find(ends).unwrap_or(tag.len())]
}

fn prefix<'a>(source: &'a str, node: Node) -> &'a str {
    let name = tag_name(source, node);
    name.find(':').map_or("", |colon| &name[..=colon])
}

/// The id that a file with this name gets.
pub(crate) fn id_of(name: &str) -> String {
    let is_valid = |letter: char| letter.is_alphanumeric() || "-_.".contains(letter);
    let mut id: String =
        name.chars().map(|letter| if is_valid(letter) { letter } else { '_' }).collect();
    if !id.starts_with(|letter: char| letter.is_alphabetic() || letter == '_') {
        id.insert(0, 'x');
    }
    id
}

/// An id like the name of the file that nothing has.
fn free_id(name: &str, taken: &mut HashSet<String>) -> String {
    let id = id_of(name);
    let numbered = (2..).map(|number| format!("{id}-{number}"));
    let free = std::iter::once(id.clone()).chain(numbered).find(|id| !taken.contains(id));
    let id = free.unwrap_or(id);
    taken.insert(id.clone());
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = r##"<package>
  <metadata><dc:title xmlns:dc="d">T</dc:title>
    <meta name="cover" content="c"/>
    <meta refines="#c" property="p">x</meta>
  </metadata>
  <manifest>
    <item id="a" href="a.xhtml" fallback="c"/>
    <item id="b" href="b.xhtml"/> <!-- fica -->
    <item id="c" href="c.png"/>
  </manifest>
  <spine toc="n">
    <itemref idref="a" linear="no"/>
    <itemref idref="b"/>
  </spine>
  <guide>
    <reference href="b.xhtml#x"/>
  </guide>
</package>"##;

    fn listed(name: &str, is_chapter: bool) -> Listed<'_> {
        Listed { name, href: name.into(), media_type: "t", is_chapter }
    }

    #[test]
    fn files_are_added_where_they_belong_and_as_the_others_are_written() {
        let files = [listed("1 é.xhtml", true), listed("b", true), listed("b", false)];
        let new = add(SOURCE, &files, Some("a")).unwrap();
        let expected = SOURCE
            .replace(
                "c.png\"/>\n",
                "c.png\"/>\n    <item id=\"x1_é.xhtml\" href=\"1 é.xhtml\" media-type=\"t\"/>\n    \
                 <item id=\"b-2\" href=\"b\" media-type=\"t\"/>\n    \
                 <item id=\"b-3\" href=\"b\" media-type=\"t\"/>\n",
            )
            .replace(
                "linear=\"no\"/>\n",
                "linear=\"no\"/>\n    <itemref idref=\"x1_é.xhtml\"/>\n    \
                 <itemref idref=\"b-2\"/>\n",
            );
        assert_eq!(new, expected);
    }

    #[test]
    fn the_first_file_goes_into_an_empty_list() {
        let source = "<o:package xmlns:o='o'>\n <o:manifest/>\n <o:spine>\n </o:spine></o:package>";
        let new = add(source, &[listed("a", true)], None).unwrap();
        let expected = "<o:package xmlns:o='o'>\n \
             <o:manifest>\n   <o:item id=\"a\" href=\"a\" media-type=\"t\"/>\n </o:manifest>\n \
             <o:spine>\n   <o:itemref idref=\"a\"/>\n </o:spine></o:package>";
        assert_eq!(new, expected);
        assert_eq!(add("<package/>", &[], None).unwrap_err(), "no <manifest>");
    }

    #[test]
    fn whatever_speaks_of_a_file_goes_with_it() {
        let gone = HashSet::from(["b", "c", "n"]);
        let new = remove(SOURCE, &gone, |href| href.starts_with("b.xhtml")).unwrap();
        let expected = r##"<package>
  <metadata><dc:title xmlns:dc="d">T</dc:title>
  </metadata>
  <manifest>
    <item id="a" href="a.xhtml"/> <!-- fica -->
  </manifest>
  <spine>
    <itemref idref="a" linear="no"/>
  </spine>
</package>"##;
        assert_eq!(new, expected);
    }

    #[test]
    fn the_order_changes_and_nothing_else() {
        let swapped = reorder(SOURCE, &["b", "a"]).unwrap();
        let (first, second) = ("<itemref idref=\"a\" linear=\"no\"/>", "<itemref idref=\"b\"/>");
        let expected = SOURCE.replace(first, "1").replace(second, first).replace('1', second);
        assert_eq!(swapped, expected);
        let more = reorder(SOURCE, &["b", "c", "a"]).unwrap();
        let entries = format!("{second}\n    <itemref idref=\"c\"/>\n    {first}\n  </spine>");
        assert!(more.contains(&entries), "{more}");
        let none = reorder("<package><spine/></package>", &["a"]).unwrap();
        assert!(none.contains("<itemref idref=\"a\"/>"), "{none}");
    }

    #[test]
    fn an_identifier_is_written_like_what_is_there() {
        let new = identify(SOURCE, "u").unwrap().unwrap();
        let expected = "</dc:title><dc:identifier xmlns:dc=\"d\">urn:uuid:u</dc:identifier>";
        assert!(new.contains(expected), "{new}");
        let source = SOURCE.replace(" xmlns:dc=\"d\"", "");
        let source = source.replace("<metadata>", "<metadata xmlns:dc='d'>");
        let new = identify(&source, "u").unwrap().unwrap();
        assert!(new.contains("</dc:title><dc:identifier>urn:uuid:u</dc:identifier>"), "{new}");
        assert_eq!(identify("<package/>", "u").unwrap(), None);
    }
}
