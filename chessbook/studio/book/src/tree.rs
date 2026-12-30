//! The elements of a file of markup, however wrong it is, and changes to them
//! that leave the rest as it was written.

use std::ops::Range;

use crate::escape::{escape, unescape};
use crate::markup::{self, Kind, attribute, attributes, parts};

pub(crate) type Change = (Range<usize>, String);

/// A file and its elements in their order.
pub(crate) struct Tree<'a> {
    pub text: &'a str,
    pub elements: Vec<Element<'a>>,
    /// Whether each tag that opens has the one that closes it, in its place.
    pub is_sound: bool,
}

#[derive(Debug)]
pub(crate) struct Element<'a> {
    /// Without its prefix.
    pub name: &'a str,
    pub prefix: &'a str,
    /// The tag that opens it.
    pub tag: Range<usize>,
    pub inner: Range<usize>,
    /// It and its tags.
    pub whole: Range<usize>,
    pub parent: Option<usize>,
}

impl<'a> Tree<'a> {
    /// The elements of a chapter.
    pub fn new(text: &'a str) -> Tree<'a> {
        Tree::read_as(text, true)
    }

    /// The elements of what is no HTML, where a `meta` may hold a text.
    pub fn xml(text: &'a str) -> Tree<'a> {
        Tree::read_as(text, false)
    }

    fn read_as(text: &'a str, is_html: bool) -> Tree<'a> {
        let mut elements: Vec<Element> = Vec::new();
        let mut is_sound = true;
        let mut open: Vec<usize> = Vec::new();
        // The element whose content is not markup, while inside it.
        let mut raw = "";
        for part in parts(text) {
            if !raw.is_empty() && !(part.kind == Kind::Close && part.name == raw) {
                continue;
            }
            raw = "";
            let holds_nothing = is_html || text[part.range.clone()].ends_with("/>");
            let kind = match part.kind {
                Kind::Single if !holds_nothing => Kind::Open,
                kind => kind,
            };
            match kind {
                Kind::Open | Kind::Single => {
                    let (prefix, name) = part
                        .name
                        .rsplit_once(':')
                        .map_or(("", part.name), |it| (&part.name[..=it.0.len()], it.1));
                    let end = part.range.end;
                    if kind == Kind::Open {
                        open.push(elements.len());
                        if matches!(name, "script" | "style") {
                            raw = part.name;
                        }
                    }
                    let parent = open.iter().rev().find(|it| **it != elements.len()).copied();
                    elements.push(Element {
                        name,
                        prefix,
                        whole: part.range.clone(),
                        tag: part.range,
                        inner: end..end,
                        parent,
                    });
                }
                Kind::Close => {
                    let is_it = |place: &usize| {
                        let Element { prefix, name, .. } = elements[*place];
                        part.name.strip_prefix(prefix) == Some(name)
                    };
                    let Some(found) = open.iter().rposition(is_it) else {
                        // `<br></br>` is well.
                        is_sound &= is_html && markup::is_empty(part.name);
                        continue;
                    };
                    is_sound &= found + 1 == open.len();
                    for (depth, place) in open.drain(found..).enumerate() {
                        let element = &mut elements[place];
                        element.inner.end = part.range.start;
                        element.whole.end =
                            if depth == 0 { part.range.end } else { part.range.start };
                    }
                }
                _ => {}
            }
        }
        is_sound &= open.is_empty();
        for place in open {
            elements[place].inner.end = text.len();
            elements[place].whole.end = text.len();
        }
        Tree { text, elements, is_sound }
    }

    pub fn find(&self, name: &str) -> Option<&Element<'a>> {
        self.elements.iter().find(|element| element.name == name)
    }

    /// The elements inside another, in their order.
    pub fn inside(&self, outer: &Element) -> impl Iterator<Item = &Element<'a>> {
        let (first, last) = (self.place(outer.inner.start), self.place(outer.inner.end));
        self.elements[first..last].iter()
    }

    /// The element whose tag is at `at`.
    pub fn at(&self, at: usize) -> Option<&Element<'a>> {
        self.elements.get(self.place(at)).filter(|element| element.tag.start == at)
    }

    /// Which of the elements is the first from `at` on.
    fn place(&self, at: usize) -> usize {
        self.elements.partition_point(|element| element.tag.start < at)
    }

    pub fn children(&self, parent: &Element) -> impl Iterator<Item = &Element<'a>> {
        let place = self.place(parent.tag.start);
        self.inside(parent).filter(move |element| element.parent == Some(place))
    }

    pub fn parent(&self, element: &Element) -> Option<&Element<'a>> {
        element.parent.map(|place| &self.elements[place])
    }

    pub fn parents(&self, element: &Element) -> impl Iterator<Item = &Element<'a>> {
        std::iter::successors(self.parent(element), |it| self.parent(it))
    }

    /// The value of an attribute, as it is written.
    pub fn written(&self, element: &Element, key: &str) -> Option<&'a str> {
        attribute(&self.text[element.tag.clone()], key)
    }

    /// Where the value of an attribute is.
    pub fn written_range(&self, element: &Element, key: &str) -> Option<Range<usize>> {
        let tag = &self.text[element.tag.clone()];
        let value = attributes(tag).find(|(name, _)| *name == key)?.1;
        Some(element.tag.start + value.start..element.tag.start + value.end)
    }

    pub fn value(&self, element: &Element, key: &str) -> Option<String> {
        self.written(element, key).map(|value| unescape(value).into_owned())
    }

    /// Whether `word` is one of the words of an attribute, whatever the prefix
    /// of its name.
    pub fn has_word(&self, element: &Element, key: &str, word: &str) -> bool {
        let tag = &self.text[element.tag.clone()];
        attributes(tag).any(|(name, value)| {
            name.rsplit(':').next() == Some(key)
                && tag[value].split_whitespace().any(|it| it == word)
        })
    }

    pub fn id(&self, element: &Element) -> Option<String> {
        self.value(element, "id").filter(|id| !id.is_empty())
    }

    /// Every id there is.
    pub fn ids(&self) -> impl Iterator<Item = (&Element<'a>, String)> {
        self.elements.iter().filter_map(|element| Some((element, self.id(element)?)))
    }

    /// The attributes as they are named, with their values.
    pub fn attributes(&self, element: &Element) -> impl Iterator<Item = (&'a str, String)> {
        let tag = &self.text[element.tag.clone()];
        attributes(tag).map(|(name, value)| (name, unescape(&tag[value]).into_owned()))
    }

    /// The text in a range that cuts no tag, with one space for each space.
    pub fn read(&self, range: Range<usize>) -> String {
        self.content(range).split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The text in a range that cuts no tag, as it is.
    pub fn content(&self, range: Range<usize>) -> String {
        let mut text = String::new();
        for part in parts(&self.text[range.clone()]) {
            let source = &self.text[range.start + part.range.start..range.start + part.range.end];
            match part.kind {
                Kind::Text => text.push_str(&unescape(source)),
                Kind::Data => {
                    let data = source.trim_start_matches("<![CDATA[");
                    text.push_str(data.trim_end_matches("]]>"));
                }
                Kind::Single if part.name == "br" => text.push(' '),
                _ => {}
            }
        }
        text
    }

    /// Gives an attribute a value, or takes it out.
    pub fn set(&self, element: &Element, key: &str, value: Option<&str>) -> Option<Change> {
        let tag = &self.text[element.tag.clone()];
        let at = element.tag.start;
        let present = attributes(tag).find(|(name, _)| *name == key).map(|(_, value)| value);
        match (present, value) {
            (Some(present), Some(value)) => {
                Some((at + present.start..at + present.end, escape(value)))
            }
            (Some(present), None) => {
                let name = tag[..present.start].rfind(key)?;
                let start = tag[..name].trim_end().len();
                let is_quoted = tag[..present.start].ends_with(['"', '\'']);
                Some((at + start..at + present.end + usize::from(is_quoted), String::new()))
            }
            (None, Some(value)) => {
                let end = tag.trim_end_matches('>').trim_end_matches('/').trim_end().len();
                Some((at + end..at + end, format!(" {key}=\"{}\"", escape(value))))
            }
            (None, None) => None,
        }
    }

    /// Puts `new` in the place of what is between the tags of an element.
    pub fn fill(&self, element: &Element, new: &str) -> Change {
        let tag = &self.text[element.tag.clone()];
        if !tag.ends_with("/>") {
            return (element.inner.clone(), new.to_string());
        }
        let bare = tag.trim_end_matches("/>").trim_end();
        (element.tag.clone(), format!("{bare}>{new}</{}{}>", element.prefix, element.name))
    }

    /// Puts `new`, which begins with its space, after all there is in an
    /// element.
    pub fn append(&self, element: &Element, new: &str) -> Change {
        if self.text[element.tag.clone()].ends_with("/>") {
            let outside = self.space(element);
            return self.fill(element, &format!("{new}{outside}"));
        }
        let end = element.inner.start + self.text[element.inner.clone()].trim_end().len();
        (end..end, new.to_string())
    }

    /// The end of the line before an element and the space it begins with.
    pub fn space(&self, element: &Element) -> &'a str {
        let before = &self.text[..element.tag.start];
        &before[before.trim_end().len()..]
    }
}

/// An id like `start` that is not in `taken`, where it goes.
pub(crate) fn free_id(start: &str, taken: &mut std::collections::HashSet<String>) -> String {
    let mut number = 1;
    loop {
        let id = format!("{start}{number}");
        if taken.insert(id.clone()) {
            return id;
        }
        number += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::splice;

    const PAGE: &str = "<html><body><p id='a' class=x>um<br/>\n <b>d&eacute;</b></p>\
        <s:g/><script>'<i>'</script></body></html>";

    #[test]
    fn the_elements_are_found_with_what_is_in_them() {
        let tree = Tree::new(PAGE);
        let names: Vec<_> = tree.elements.iter().map(|it| it.name).collect();
        assert_eq!(names, ["html", "body", "p", "br", "b", "g", "script"]);
        assert!(tree.is_sound);
        let paragraph = tree.find("p").unwrap();
        assert_eq!(tree.read(paragraph.inner.clone()), "um dé");
        assert_eq!(tree.inside(paragraph).map(|it| it.name).collect::<Vec<_>>(), ["br", "b"]);
        let bold = tree.find("b").unwrap();
        let above: Vec<_> = tree.parents(bold).map(|it| it.name).collect();
        assert_eq!(above, ["p", "body", "html"]);
        assert_eq!(tree.elements[5].prefix, "s:");
    }

    #[test]
    fn a_tag_that_closes_nothing_is_noticed() {
        for (text, is_sound) in [
            ("<p><b></p></b>", false),
            ("<p>", false),
            ("</p>", false),
            ("<p><br></br><br/></p>", true),
        ] {
            let tree = Tree::new(text);
            assert_eq!(tree.is_sound, is_sound, "{text}");
            assert!(tree.elements.iter().all(|it| it.whole.end <= text.len()));
        }
    }

    #[test]
    fn an_attribute_changes_and_nothing_else() {
        let set = |name: &str, key, value| {
            let tree = Tree::new(PAGE);
            let change = tree.set(tree.find(name).unwrap(), key, value);
            splice(PAGE, change.into_iter().collect())
        };
        assert_eq!(set("p", "id", Some("b\"")), PAGE.replace("'a'", "'b&quot;'"));
        assert_eq!(set("p", "id", None), PAGE.replace(" id='a'", ""));
        assert_eq!(set("p", "class", None), PAGE.replace(" class=x", ""));
        assert_eq!(set("g", "id", Some("n")), PAGE.replace("<s:g/>", "<s:g id=\"n\"/>"));
        assert_eq!(set("b", "id", None), PAGE);
        let tree = Tree::new(PAGE);
        let filled = splice(PAGE, vec![tree.fill(tree.find("g").unwrap(), "x")]);
        assert_eq!(filled, PAGE.replace("<s:g/>", "<s:g>x</s:g>"));
    }
}
