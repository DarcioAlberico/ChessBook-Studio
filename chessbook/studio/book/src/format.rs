//! What the commands of formatting do to the code of a chapter: the tags they
//! put around a stretch of it, change or take out, and where the element at a
//! place leads.
//!
//! Each gives the change to make, or `None` where it would leave a tag without
//! the other of its pair, or an element where it cannot be.

use std::ops::Range;

use crate::escape::unescape;
use crate::links::splice;
use crate::markup::{self, Kind, attributes};
use crate::style;
use crate::tree::{Change, Element, Tree};

/// What to put in the place of a stretch of a text, and what of the new text is
/// then selected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub new: String,
    pub selected: Range<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Bulleted,
    Numbered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Lower,
    Upper,
    /// Each word begins with a capital.
    Title,
    /// Only the first does.
    Sentence,
}

/// What a tag leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pointer {
    /// The address of a link.
    Link(String),
    /// How an element looks. The class may be empty.
    Style { element: String, class: String },
}

/// The elements that make a block and hold text, not other blocks.
const LINES: [&str; 9] = ["p", "h1", "h2", "h3", "h4", "h5", "h6", "pre", "address"];

/// The other elements that make a block.
const BLOCKS: [&str; 36] = [
    "article",
    "aside",
    "blockquote",
    "body",
    "center",
    "dd",
    "details",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "header",
    "hr",
    "li",
    "main",
    "menu",
    "nav",
    "noframes",
    "noscript",
    "ol",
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
    "caption",
];

/// The ones whose children can only be of some kinds.
const PARTS: [&str; 10] =
    ["dir", "dl", "hr", "menu", "ol", "table", "tbody", "tfoot", "thead", "ul"];

/// The ones that are part of another, and mean nothing out of it.
const PIECES: [&str; 11] =
    ["li", "dd", "dt", "tr", "td", "th", "tbody", "thead", "tfoot", "caption", "figcaption"];

fn is_line(name: &str) -> bool {
    LINES.contains(&name)
}

fn is_block(name: &str) -> bool {
    is_line(name) || BLOCKS.contains(&name)
}

/// Whether blocks can be put in an element.
fn holds_blocks(name: &str) -> bool {
    BLOCKS.contains(&name) && !PARTS.contains(&name) && !["tr", "dt"].contains(&name)
}

impl Edit {
    /// Puts something in two places, before the selection and after it.
    fn both(text: &str, selected: Range<usize>, left: Change, right: Change) -> Edit {
        let start = selected.start.clamp(left.0.end, right.0.start);
        let end = selected.end.clamp(start, right.0.start);
        let from = left.0.start + left.1.len();
        let place = |at: usize| from + at - left.0.end;
        Edit {
            range: left.0.start..right.0.end,
            selected: place(start)..place(end),
            new: format!("{}{}{}", left.1, &text[left.0.end..right.0.start], right.1),
        }
    }

    fn around(text: &str, selected: Range<usize>, before: String, after: String) -> Edit {
        let Range { start, end } = selected;
        Edit::both(text, selected, (start..start, before), (end..end, after))
    }

    /// Replaces a stretch and leaves the selection where it was in the rest.
    fn one(selected: Range<usize>, (range, new): Change) -> Edit {
        let place = |at: usize| {
            if at < range.end && at <= range.start {
                at
            } else {
                at.max(range.end) - range.end + range.start + new.len()
            }
        };
        let selected = place(selected.start)..place(selected.end);
        Edit { range, new, selected }
    }

    /// Replaces a stretch and selects what is there now.
    fn over(range: Range<usize>, new: String) -> Edit {
        Edit { selected: range.start..range.start + new.len(), range, new }
    }
}

/// The tag that closes an element, unless nothing does.
fn closing(element: &Element) -> Option<Range<usize>> {
    let tag = element.inner.end..element.whole.end;
    (!tag.is_empty()).then_some(tag)
}

fn holds(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

fn tag(name: &str) -> String {
    format!("<{name}>")
}

fn end(name: &str) -> String {
    format!("</{name}>")
}

/// `range` without the blanks at its ends.
fn trim(text: &str, range: Range<usize>) -> Range<usize> {
    let inside = &text[range.clone()];
    let start = range.start + inside.len() - inside.trim_start().len();
    start..start + inside.trim().len()
}

/// The line `at` is in, without its line end.
fn line(text: &str, at: usize) -> Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |end| end + 1);
    start..text[at..].find('\n').map_or(text.len(), |end| at + end)
}

/// The blanks the line of `at` begins with.
fn indent(text: &str, at: usize) -> &str {
    let line = &text[line(text, at)];
    &line[..line.len() - line.trim_start().len()]
}

/// The letter an entity stands for, when it does for one.
fn letter(entity: &str) -> Option<char> {
    let plain = unescape(entity);
    let letter = plain.chars().next().filter(|letter| letter.is_alphabetic());
    letter.filter(|_| plain.len() < entity.len())
}

/// The word `at` is in or beside, which may be empty, or `None` inside the name
/// of what is no letter.
fn word(text: &str, at: usize) -> Option<Range<usize>> {
    let is_name = |letter: char| letter.is_ascii_alphanumeric() || letter == '#';
    let named = text[..at].trim_end_matches(is_name);
    let rest = text[at..].trim_start_matches(is_name);
    let at = if named.ends_with('&') && rest.starts_with(';') {
        let end = text.len() - rest.len() + 1;
        letter(&text[named.len() - 1..end]).map(|_| end)?
    } else {
        at
    };
    let is_inside = |letter: char| letter.is_alphanumeric();
    let (mut start, mut end) = (at, at);
    loop {
        let before = &text[..start];
        let bare = before.trim_end_matches(is_inside);
        let entity = before.ends_with(';').then(|| before.rfind('&')).flatten();
        if bare.len() < start {
            start = bare.len();
        } else if let Some(entity) = entity.filter(|it| letter(&before[*it..]).is_some()) {
            start = entity;
        } else {
            break;
        }
    }
    loop {
        let after = &text[end..];
        let bare = after.trim_start_matches(is_inside);
        let entity = after.starts_with('&').then(|| after.find(';')).flatten();
        if bare.len() < after.len() {
            end = text.len() - bare.len();
        } else if let Some(entity) = entity.filter(|it| letter(&after[..=*it]).is_some()) {
            end += entity + 1;
        } else {
            break;
        }
    }
    Some(start..end)
}

/// Whether `at` is inside a tag, or whatever else is no text.
fn cuts(text: &str, at: usize) -> bool {
    let mut parts = markup::parts(text);
    let part = parts.find(|part| part.range.end > at);
    part.is_some_and(|part| part.kind != Kind::Text && part.range.start < at)
}

/// A chapter with a stretch of it.
struct Place<'a> {
    text: &'a str,
    tree: Tree<'a>,
    range: Range<usize>,
}

impl<'a> Place<'a> {
    /// `None` outside the body.
    fn new(text: &'a str, range: Range<usize>) -> Option<Place<'a>> {
        let tree = Tree::new(text);
        let body = tree.find("body")?.inner.clone();
        holds(&body, &range).then_some(Place { text, tree, range })
    }

    /// Whether no element begins in the stretch and ends out of it, nor the
    /// other way.
    fn is_whole(&self, range: &Range<usize>) -> bool {
        !cuts(self.text, range.start)
            && !cuts(self.text, range.end)
            && self.tree.elements.iter().all(|it| {
                it.whole.end <= range.start
                    || range.end <= it.whole.start
                    || holds(range, &it.whole)
                    || holds(&it.inner, range)
            })
    }

    /// The elements a place is inside of, the innermost first. The tags of an
    /// element are inside it.
    fn around(&self, at: usize) -> impl Iterator<Item = &Element<'a>> {
        let is_around = move |it: &&Element| {
            it.whole.start <= at && at < it.whole.end
                || it.inner.contains(&at)
                || it.inner.end == at
        };
        self.tree.elements.iter().rev().filter(is_around)
    }

    /// The elements whose content the stretch is in, the innermost first.
    fn holders(&self) -> impl Iterator<Item = &Element<'a>> {
        let is_around = |it: &&Element| holds(&it.inner, &self.range) && it.tag != it.whole;
        self.tree.elements.iter().rev().filter(is_around)
    }

    /// Gives an element an attribute, or takes it out. The selection leaves the
    /// tag, which is no longer what it was.
    fn set(
        &self,
        selected: Range<usize>,
        element: &Element,
        key: &str,
        value: Option<&str>,
    ) -> Option<Edit> {
        let change = self.tree.set(element, key, value)?;
        let tag = &element.tag;
        let out = |at: usize| if tag.start < at && at < tag.end { tag.end } else { at };
        Some(Edit::one(out(selected.start)..out(selected.end), change))
    }

    fn inside(&self) -> impl Iterator<Item = &Element<'a>> {
        self.tree.elements.iter().filter(|it| holds(&self.range, &it.whole))
    }

    /// The elements of the stretch that are inside no other of them.
    fn top(&self) -> Vec<&Element<'a>> {
        let mut end = self.range.start;
        self.inside()
            .filter(|it| {
                let is_top = it.whole.start >= end;
                end = end.max(it.whole.end);
                is_top
            })
            .collect()
    }

    /// Has the stretch be what a command for whole blocks is about: what is
    /// selected, or else the block it is only a part of, or the one the cursor
    /// is in. Gives whether other blocks can be there.
    fn take_blocks(&mut self) -> bool {
        self.range = if self.range.is_empty() {
            let at = self.range.start;
            let is_one = |it: &&Element| {
                is_block(it.name) && it.name != "body" && !PIECES.contains(&it.name)
            };
            let block = self.around(at).find(is_one).map(|it| it.whole.clone());
            block.unwrap_or_else(|| trim(self.text, line(self.text, at)))
        } else {
            let own = trim(self.text, self.range.clone());
            let is_around = |it: &&Element| is_line(it.name) && holds(&it.inner, &own);
            let block = self.around(own.start).find(is_around).map(|it| it.whole.clone());
            block.unwrap_or(own)
        };
        !self.range.is_empty()
            && self.is_whole(&self.range)
            && self.holders().next().is_some_and(|it| holds_blocks(it.name))
            && self.top().iter().all(|it| !PIECES.contains(&it.name))
    }
}

/// Has the block at the selection be an element such as `h1` or `p`.
pub fn block(text: &str, selected: Range<usize>, name: &str, keeps: bool) -> Option<Edit> {
    let mut place = Place::new(text, selected.clone())?;
    let is_bare = selected.is_empty();
    let holds_block = |it: &Element| place.tree.inside(it).any(|it| is_block(it.name));
    let mut present = place.around(selected.start).find(|it| is_block(it.name))?;
    let is_text = |it: &Element| is_line(it.name) || it.name == "div" && !holds_block(it);
    let mut range = selected.clone();
    if is_bare && !is_text(present) {
        range = if present.name == "body" || holds_block(present) {
            // What the line says, which may be a block of its own.
            let own = trim(text, line(text, selected.start));
            let block = place.tree.elements.iter().find(|it| it.whole == own && is_text(it));
            present = block.unwrap_or(present);
            if own.is_empty() { selected.clone() } else { own }
        } else {
            // The whole of what an item or a cell says.
            trim(text, present.inner.clone())
        };
    }
    if is_text(present) {
        let old = &text[present.tag.clone()];
        let kept = old[1 + present.prefix.len() + present.name.len()..].trim_end_matches('>');
        let kept = if keeps { kept.trim_end() } else { "" };
        let left = (present.tag.clone(), format!("<{name}{kept}>"));
        return Some(Edit::both(text, selected, left, (closing(present)?, end(name))));
    }
    let can_hold = holds_blocks(present.name);
    place.range = range.clone();
    if !can_hold || !place.is_whole(&range) || place.inside().any(|it| is_block(it.name)) {
        return None;
    }
    let mut edit = Edit::around(text, range.clone(), tag(name), end(name));
    if is_bare {
        let at = selected.start.clamp(range.start, range.end) + tag(name).len();
        edit.selected = at..at;
    }
    Some(edit)
}

/// Puts an element such as `b` around the selection, or around the word at the
/// cursor, or takes the selection out of the one it is in. A rule of a style
/// sheet gets the declaration that does the same.
pub fn toggle(text: &str, selected: Range<usize>, name: &str) -> Option<Edit> {
    let Some(mut place) = Place::new(text, selected.clone()) else {
        let (property, value) = match name {
            "b" => ("font-weight", "bold"),
            "i" => ("font-style", "italic"),
            "u" => ("text-decoration", "underline"),
            "del" => ("text-decoration", "line-through"),
            _ => return None,
        };
        return declare(text, selected, property, value);
    };
    if selected.is_empty() {
        place.range = word(text, selected.start)?;
    }
    let range = place.range.clone();
    if !place.is_whole(&range) || place.inside().any(|it| is_block(it.name)) {
        return None;
    }
    let mut between = Vec::new();
    for holder in place.holders() {
        if holder.name == name {
            return take_out(text, range, holder, &between);
        }
        if is_block(holder.name) {
            break;
        }
        between.push(holder);
    }
    if PARTS.contains(&place.holders().next()?.name) {
        return None;
    }
    Some(Edit::around(text, range, tag(name), end(name)))
}

/// Has a stretch be out of the element `outer`, whose other parts stay in it.
/// `between` are the elements inside it that hold the stretch, the innermost
/// first.
fn take_out(
    text: &str,
    range: Range<usize>,
    outer: &Element,
    between: &[&Element],
) -> Option<Edit> {
    let name = |it: &Element| format!("{}{}", it.prefix, it.name);
    // A second element may not have the id of the first.
    let again = |it: &Element| {
        let tag = &text[it.tag.clone()];
        let tree = Tree::new(tag);
        let bare = tree.elements.first().and_then(|it| tree.set(it, "id", None));
        bare.map_or(tag.to_string(), |change| splice(tag, vec![change]))
    };
    let closes: String = between.iter().map(|it| end(&name(it))).collect();
    let opens: String = between.iter().rev().map(|it| again(it)).collect();
    let is_first = {
        let before = &text[outer.inner.start..range.start];
        before == between.iter().rev().map(|it| &text[it.tag.clone()]).collect::<String>()
    };
    let is_last = text[range.end..outer.inner.end] == closes;
    if range.is_empty() && is_first != is_last {
        // There is only one side to be out of.
        return None;
    }
    let left = if is_first {
        (outer.tag.clone(), String::new())
    } else {
        (range.start..range.start, format!("{closes}{}{opens}", end(&name(outer))))
    };
    let right = if is_last {
        (closing(outer)?, String::new())
    } else {
        (range.end..range.end, format!("{closes}{}{opens}", again(outer)))
    };
    Some(Edit::both(text, range, left, right))
}

/// Gives the style of the block at the selection a declaration, or takes it
/// out when it has it. In a style sheet, or in the head of a chapter, it is the
/// rule there that changes.
pub fn declare(text: &str, selected: Range<usize>, name: &str, value: &str) -> Option<Edit> {
    let tree = Tree::new(text);
    let Some(body) = tree.find("body") else { return declare_in_rule(text, selected, name, value) };
    if !body.inner.contains(&selected.start) && body.inner.end != selected.start {
        let sheets = tree.elements.iter().filter(|it| it.name == "style");
        let sheet = sheets.map(|it| it.inner.clone()).find(|it| holds(it, &selected))?;
        let own = selected.start - sheet.start..selected.end - sheet.start;
        let Edit { range, new, selected } =
            declare_in_rule(&text[sheet.clone()], own, name, value)?;
        let shift = |range: Range<usize>| range.start + sheet.start..range.end + sheet.start;
        return Some(Edit { range: shift(range), new, selected: shift(selected) });
    }
    let place = Place::new(text, selected.start..selected.start)?;
    let block = place.around(selected.start).find(|it| is_block(it.name))?;
    if block.name == "body" {
        return None;
    }
    let present = place.tree.value(block, "style").unwrap_or_default();
    let new = style::turn(&present, name, value);
    let new = Some(new.trim()).filter(|new| !new.is_empty());
    place.set(selected, block, "style", new)
}

fn declare_in_rule(css: &str, selected: Range<usize>, name: &str, value: &str) -> Option<Edit> {
    let body = style::rule(css, selected.start)?;
    let new = style::turn(&css[body.clone()], name, value);
    Some(Edit::one(selected, (body, new)))
}

/// Gives the element at the selection an attribute that any may have, such as
/// `dir`, or takes it out.
pub fn set(text: &str, selected: Range<usize>, key: &str, value: Option<&str>) -> Option<Edit> {
    let place = Place::new(text, selected.start..selected.start)?;
    let element = place.around(selected.start).next().filter(|it| it.name != "body")?;
    place.set(selected, element, key, value)
}

/// The element whose opening tag a place is in.
pub fn opened(text: &str, at: usize) -> Option<&str> {
    let place = Place::new(text, at..at)?;
    let element = place.around(at).next().filter(|it| it.tag.contains(&at));
    element.map(|it| it.name).filter(|name| *name != "body")
}

/// Gives the element whose opening tag the selection begins in these
/// attributes, or takes them out of it.
pub fn describe(
    text: &str,
    selected: Range<usize>,
    attributes: &[(&str, Option<&str>)],
) -> Option<Edit> {
    opened(text, selected.start)?;
    let place = Place::new(text, selected.start..selected.start)?;
    let whole = place.around(selected.start).next()?.tag.clone();
    // One after the other, for each may be put where the tag ends.
    let mut tag = text[whole.clone()].to_string();
    for (key, value) in attributes {
        let tree = Tree::new(&tag);
        let change = tree.elements.first().and_then(|element| tree.set(element, key, *value));
        if let Some((range, new)) = change {
            tag.replace_range(range, &new);
        }
    }
    let after = whole.start + tag.len();
    Some(Edit { range: whole, new: tag, selected: after..after })
}

/// Puts what is selected in a list, one item for each line, or takes it out of
/// the list it is.
pub fn list(text: &str, selected: Range<usize>, kind: List) -> Option<Edit> {
    let name = if kind == List::Bulleted { "ul" } else { "ol" };
    let mut place = Place::new(text, selected.clone())?;
    // The cursor in an item is about its whole list.
    let is_free = place.take_blocks();
    let indent = indent(text, place.range.start);
    let present = place.inside().find(|it| it.whole == place.range);
    if let Some(present) = present.filter(|it| matches!(it.name, "ul" | "ol")) {
        if present.name != name {
            let old = &text[present.tag.clone()];
            let left = (present.tag.clone(), format!("<{name}{}", &old[3..]));
            return Some(Edit::both(text, selected, left, (closing(present)?, end(name))));
        }
        let items = place.tree.children(present);
        let items = items.map(|it| text[trim(text, it.inner.clone())].to_string());
        let items = items.collect::<Vec<_>>().join(&format!("\n{indent}"));
        return Some(Edit::over(place.range.clone(), items));
    }
    if !is_free {
        return None;
    }
    let mut new = format!("<{name}>\n");
    let mut start = place.range.start;
    while start < place.range.end {
        // An element may take more than one line.
        let mut end = start;
        loop {
            end = line(text, end).end.min(place.range.end);
            if end == place.range.end || place.is_whole(&(start..end)) {
                break;
            }
            end += 1;
        }
        let item = text[start..end].trim();
        if !item.is_empty() {
            new += &format!("{indent}    <li>{item}</li>\n");
        }
        start = end + 1;
    }
    new += &format!("{indent}</{name}>");
    Some(Edit::over(place.range, new))
}

/// Puts the blocks that are selected in a quotation, which is drawn further
/// from the margin.
pub fn indent_more(text: &str, selected: Range<usize>) -> Option<Edit> {
    let mut place = Place::new(text, selected)?;
    if !place.take_blocks() {
        return None;
    }
    let range = place.range.clone();
    let indent = indent(text, range.start);
    let content = &text[range.clone()];
    // The blanks of these lines are seen.
    let is_exact = place.inside().any(|it| it.name == "pre");
    let content = if is_exact { content.to_string() } else { content.replace('\n', "\n    ") };
    let new = format!("<blockquote>\n{indent}    {content}\n{indent}</blockquote>");
    Some(Edit::over(range, new))
}

/// Takes what is selected, or what the cursor is in, out of its quotation.
pub fn indent_less(text: &str, selected: Range<usize>) -> Option<Edit> {
    let place = Place::new(text, selected.clone())?;
    let range = trim(text, selected);
    let is_quote = |it: &&Element| it.name == "blockquote";
    let own = place.inside().filter(is_quote).find(|it| it.whole == range);
    let quote = own.or_else(|| place.around(range.start).find(is_quote))?;
    closing(quote)?;
    let is_exact = place.tree.inside(quote).any(|it| it.name == "pre");
    let content = &text[trim(text, quote.inner.clone())];
    let content = if is_exact { content.to_string() } else { content.replace("\n    ", "\n") };
    Some(Edit::over(quote.whole.clone(), content))
}

/// Changes the letters that are selected, but for the ones of tags and
/// entities.
pub fn change_case(text: &str, selected: Range<usize>, case: Case) -> Option<Edit> {
    if selected.is_empty() || cuts(text, selected.start) || cuts(text, selected.end) {
        return None;
    }
    let source = &text[selected.clone()];
    let mut new = String::with_capacity(source.len());
    let mut is_start = true;
    let mut change = |letter: char, new: &mut String| {
        let is_upper = match case {
            Case::Lower => false,
            Case::Upper => true,
            Case::Title | Case::Sentence => is_start,
        };
        if letter.is_alphanumeric() {
            is_start = false;
        } else if case == Case::Title && letter.is_whitespace() {
            is_start = true;
        }
        if is_upper {
            new.extend(letter.to_uppercase());
        } else {
            new.extend(letter.to_lowercase());
        }
    };
    for part in markup::parts(source) {
        let part_text = &source[part.range];
        if part.kind != Kind::Text {
            new.push_str(part_text);
            continue;
        }
        let mut rest = part_text;
        while let Some(letter) = rest.chars().next() {
            let entity = rest.find(';').filter(|_| letter == '&').map(|end| &rest[..=end]);
            let entity = entity.filter(|it| unescape(it) != *it);
            let length = if let Some(entity) = entity {
                // Its name would be another in the other case.
                match self::letter(entity) {
                    Some(letter) => change(letter, &mut new),
                    None => new.push_str(entity),
                }
                entity.len()
            } else {
                change(letter, &mut new);
                letter.len_utf8()
            };
            rest = &rest[length..];
        }
    }
    (new != source).then(|| Edit::over(selected, new))
}

/// Takes the tags out of what is selected, but for the ones whose other is out
/// of it.
pub fn strip(text: &str, selected: Range<usize>) -> Option<Edit> {
    let place = Place::new(text, selected.clone())?;
    if selected.is_empty() || cuts(text, selected.start) || cuts(text, selected.end) {
        return None;
    }
    let mut changes = Vec::new();
    for element in place.inside() {
        changes.push((element.tag.clone(), String::new()));
        changes.extend(closing(element).map(|tag| (tag, String::new())));
    }
    if changes.is_empty() {
        return None;
    }
    for (range, _) in &mut changes {
        *range = range.start - selected.start..range.end - selected.start;
    }
    let new = splice(&text[selected.clone()], changes);
    Some(Edit::over(selected, new))
}

/// Puts something in the text of a chapter, in the place of the selection.
pub fn insert(text: &str, selected: Range<usize>, new: &str) -> Option<Edit> {
    let place = Place::new(text, selected.clone())?;
    let is_text = place.is_whole(&selected) && !PARTS.contains(&place.holders().next()?.name);
    let after = selected.start + new.len();
    is_text.then(|| Edit { range: selected, new: new.into(), selected: after..after })
}

/// Takes out the tag at `at` and the other of its pair.
pub fn unwrap(text: &str, at: usize) -> Option<Edit> {
    let tree = Tree::new(text);
    let element = tree
        .elements
        .iter()
        .find(|it| it.tag.contains(&at) || closing(it).is_some_and(|tag| tag.contains(&at)))?;
    if matches!(element.name, "html" | "head" | "body") {
        return None;
    }
    let nothing = |range: Range<usize>| (range, String::new());
    Some(match closing(element) {
        Some(end) => Edit::both(text, at..at, nothing(element.tag.clone()), nothing(end)),
        None => Edit::one(at..at, nothing(element.tag.clone())),
    })
}

/// Closes the last element that is open at `at`, or says in English why not.
pub fn close(text: &str, at: usize) -> Result<Edit, &'static str> {
    if cuts(text, at) {
        return Err("Cannot insert closing tag at this position.");
    }
    let tree = Tree::new(&text[..at]);
    let is_open = |it: &&Element| {
        let tag = &text[it.tag.clone()];
        it.inner.end == at
            && it.whole.end == at
            && !tag.ends_with("/>")
            && !markup::is_empty(it.name)
            && !matches!(it.name, "html" | "head" | "body")
    };
    let open = tree.elements.iter().rev().find(is_open);
    let open = open.ok_or("No open tags found at this position.")?;
    let new = end(&format!("{}{}", open.prefix, open.name));
    let after = at + new.len();
    Ok(Edit { range: at..at, new, selected: after..after })
}

/// The element whose attribute `key` a command is about: for an id, the one
/// whose tag the selection begins in, and else the link around it.
fn bearer<'a, 'b>(place: &'b Place<'a>, key: &str) -> Option<&'b Element<'a>> {
    let at = place.range.start;
    let here = place.around(at).next().filter(|it| key == "id" && it.tag.contains(&at));
    here.filter(|it| it.name != "body")
        .or_else(|| place.around(at).take_while(|it| !is_block(it.name)).find(|it| it.name == "a"))
}

/// The value of the attribute that [`name`] would change.
pub fn named(text: &str, selected: Range<usize>, key: &str) -> Option<String> {
    let place = Place::new(text, selected.start..selected.start)?;
    place.tree.value(bearer(&place, key)?, key)
}

/// Gives the element at the selection an `id`, or a link its `href`. Where
/// there is none, the selection goes in a new link. An empty value takes the
/// attribute out.
pub fn name(text: &str, selected: Range<usize>, key: &str, value: &str) -> Option<Edit> {
    let place = Place::new(text, selected.clone())?;
    let own = Place::new(text, selected.start..selected.start)?;
    if let Some(element) = bearer(&own, key) {
        let value = Some(value).filter(|value| !value.is_empty());
        return own.set(selected, element, key, value);
    }
    let is_free = !value.is_empty()
        && place.is_whole(&selected)
        && !place.inside().any(|it| it.name == "a" || is_block(it.name))
        && !PARTS.contains(&place.holders().next()?.name);
    let value = crate::escape::escape(value);
    is_free.then(|| Edit::around(text, selected, format!("<a {key}=\"{value}\">"), end("a")))
}

/// What the tag at `at` leads to: the link the place is in, or how its element
/// looks.
pub fn pointer(text: &str, at: usize) -> Option<Pointer> {
    let is_tag = |kind| matches!(kind, Kind::Open | Kind::Single);
    let part = markup::parts(text).find(|part| part.range.contains(&at))?;
    if !is_tag(part.kind) {
        return None;
    }
    let tag = &text[part.range.clone()];
    let at = at - part.range.start;
    let here = attributes(tag).find(|(key, value)| {
        let start = tag[..value.start].rfind(key).unwrap_or(value.start);
        start <= at && at <= value.end
    });
    let mut class = String::new();
    if let Some((key, value)) = here {
        let own = key.rsplit(':').next().unwrap_or(key);
        if matches!(own, "href" | "src" | "poster" | "data") && !value.is_empty() {
            return Some(Pointer::Link(unescape(&tag[value]).into_owned()));
        }
        if key == "class" {
            // The one at the place, or the first.
            let text = &tag[value.clone()];
            let ends = |word: &&str| {
                word.as_ptr() as usize - text.as_ptr() as usize + word.len() + value.start
            };
            let mut classes = text.split_whitespace();
            let found = classes.clone().find(|word| at >= value.start && at <= ends(word));
            class = found.or(classes.next()).unwrap_or_default().to_string();
        }
    }
    let name = part.name.rsplit(':').next().unwrap_or(part.name);
    Some(Pointer::Style { element: name.to_string(), class })
}

/// Where the chapter itself says how an element looks.
pub fn own_definition(text: &str, element: &str, class: &str) -> Option<usize> {
    let tree = Tree::new(text);
    tree.elements.iter().filter(|it| it.name == "style").find_map(|it| {
        let css = &text[it.inner.clone()];
        Some(it.inner.start + style::definition(css, element, class, true)?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body with the selection between brackets, or the cursor at `|`.
    fn read(marked: &str) -> (String, Range<usize>) {
        let text = format!("<html><body>{marked}</body></html>");
        let (start, end) = match text.find('[') {
            Some(start) => (start, text.find(']').unwrap() - 1),
            None => (text.find('|').unwrap(), text.find('|').unwrap()),
        };
        (text.replace(['[', ']', '|'], ""), start..end)
    }

    fn show(text: &str, edit: Option<Edit>) -> String {
        let Some(Edit { range, new, selected }) = edit else { return "-".into() };
        let mut text = text.to_string();
        text.replace_range(range, &new);
        if selected.is_empty() {
            text.insert(selected.start, '|');
        } else {
            text.insert(selected.end, ']');
            text.insert(selected.start, '[');
        }
        let inside = text.strip_prefix("<html><body>").unwrap();
        inside.strip_suffix("</body></html>").unwrap().to_string()
    }

    fn check(act: impl Fn(&str, Range<usize>) -> Option<Edit>, cases: &[(&str, &str)]) {
        for (before, after) in cases {
            let (text, selected) = read(before);
            assert_eq!(show(&text, act(&text, selected)), *after, "from {before}");
        }
    }

    #[test]
    fn a_stretch_goes_in_an_element_and_out_of_it() {
        check(
            |text, selected| toggle(text, selected, "b"),
            &[
                ("<p>a [b] c</p>", "<p>a <b>[b]</b> c</p>"),
                ("<p>uma pal|avra s&oacute;</p>", "<p>uma <b>[palavra]</b> s&oacute;</p>"),
                ("<p>a s&oacute;|</p>", "<p>a <b>[s&oacute;]</b></p>"),
                ("<p>a | c</p>", "<p>a <b>|</b> c</p>"),
                ("<p>s&oa|cute; a</p>", "<p><b>[s&oacute;]</b> a</p>"),
                ("<p>a&nb|sp;c</p>", "-"),
                ("<p><b>[a]</b></p>", "<p>[a]</p>"),
                (
                    "<p><b class='x' id='y'>a [b] c</b></p>",
                    "<p><b class='x' id='y'>a </b>[b]<b class='x'> c</b></p>",
                ),
                ("<p><b>[a] c</b></p>", "<p>[a]<b> c</b></p>"),
                ("<p><b>c [a]</b></p>", "<p><b>c </b>[a]</p>"),
                ("<p><b>|</b></p>", "<p>|</p>"),
                ("<p><b>|, a</b></p>", "-"),
                // What is between keeps its own tags.
                (
                    "<p><b><i>x [y] z</i></b></p>",
                    "<p><b><i>x </i></b><i>[y]</i><b><i> z</i></b></p>",
                ),
                ("<p><b><i>[y] z</i></b></p>", "<p><i>[y]</i><b><i> z</i></b></p>"),
                ("<p><i>[y]</i></p>", "<p><i><b>[y]</b></i></p>"),
                ("<p>[<i>y</i> z]</p>", "<p><b>[<i>y</i> z]</b></p>"),
                // What would leave a tag alone.
                ("<p>[a <i>b] c</i></p>", "-"),
                ("<p>[a</p><p>b]</p>", "-"),
                ("[<p>a</p>]", "-"),
                ("<p cl[ass='x'>a]</p>", "-"),
                ("<ul>[ ]</ul>", "-"),
            ],
        );
        // Again gives back what there was.
        let (text, selected) = read("<p>a [b] c</p>");
        let edit = toggle(&text, selected, "b").unwrap();
        let mut new = text.clone();
        new.replace_range(edit.range, &edit.new);
        let edit = toggle(&new, edit.selected, "b").unwrap();
        new.replace_range(edit.range, &edit.new);
        assert_eq!(new, text);
    }

    #[test]
    fn a_block_becomes_another() {
        let to = |keeps| move |text: &str, selected| block(text, selected, "h1", keeps);
        check(
            to(false),
            &[
                ("<p class=\"x\">a <b>b|</b></p>", "<h1>a <b>b|</b></h1>"),
                ("<p cla|ss='x'>a</p>", "<h1>|a</h1>"),
                ("\n<p>a</p>|\n<p>b</p>", "\n<h1>a|</h1>\n<p>b</p>"),
                ("\nsol|to\n", "\n<h1>sol|to</h1>\n"),
                ("\n|\n", "\n<h1>|</h1>\n"),
                ("a [b] c", "a <h1>[b]</h1> c"),
                ("<div>a|</div>", "<h1>a|</h1>"),
                ("<div|><p>a</p></div>", "-"),
                ("<ul><li>a <i>b|</i></li></ul>", "<ul><li><h1>a <i>b|</i></h1></li></ul>"),
                ("<ul>|<li>a</li></ul>", "<ul><li><h1>|a</h1></li></ul>"),
                ("<div>\n|\n<p>a</p></div>", "<div>\n<h1>|</h1>\n<p>a</p></div>"),
                ("<blockquote>[<p>a</p>]</blockquote>", "<blockquote><h1>[a]</h1></blockquote>"),
                ("[a <b>b] c</b>", "-"),
            ],
        );
        check(to(true), &[("<p  class='x' >a|</p>", "<h1  class='x'>a|</h1>")]);
    }

    #[test]
    fn a_rule_of_a_sheet_is_made_bold() {
        let css = "p { color: red }";
        let edit = toggle(css, 5..5, "b").unwrap();
        assert!(edit.new.contains("font-weight: bold"), "{}", edit.new);
        assert_eq!(toggle(css, 5..5, "sub"), None);
        assert_eq!(toggle("p, q ", 1..1, "b"), None);
    }

    #[test]
    fn a_thing_is_put_only_where_there_is_text() {
        check(
            |text, selected| insert(text, selected, "<img/>"),
            &[
                ("<p>a[b]</p>", "<p>a<img/>|</p>"),
                ("<p>a[b</p>]", "-"),
                ("<p cl|ass='x'>a</p>", "-"),
                ("<ul>|</ul>", "-"),
            ],
        );
        assert_eq!(insert("<html><head>a</head><body/></html>", 12..12, "b"), None);
    }

    #[test]
    fn a_block_is_aligned_and_a_rule_of_a_sheet_too() {
        check(
            |text, selected| declare(text, selected, "text-align", "center"),
            &[
                ("<p>a|</p>", "<p style=\"text-align: center;\">a|</p>"),
                (
                    "<p style='color: red'>a|</p>",
                    "<p style='color: red; text-align: center;'>a|</p>",
                ),
                (
                    "<p style=\"text-align: left\">[a]</p>",
                    "<p style=\"text-align: center\">[a]</p>",
                ),
                ("<p class=\"x\" style=\"text-align: center;\">a|</p>", "<p class=\"x\">a|</p>"),
                ("<p |class='x'>a</p>", "<p class='x' style=\"text-align: center;\">|a</p>"),
                ("|a", "-"),
            ],
        );
        let sheet = "p {\n  color: red;\n}\n";
        let edit = declare(sheet, 5..5, "font-weight", "bold").unwrap();
        assert_eq!(edit.range, 3..18);
        assert_eq!(edit.new, "\n  color: red;\n  font-weight: bold;\n");
        let page = "<html><head><style>p { a: b }</style></head><body/></html>";
        let at = page.find("a:").unwrap();
        let edit = declare(page, at..at, "x", "y").unwrap();
        assert_eq!((&page[edit.range], edit.new.as_str()), (" a: b ", " a: b; x: y; "));
        assert_eq!(declare(page, 2..2, "x", "y"), None);
    }

    #[test]
    fn an_attribute_of_the_element_comes_and_goes() {
        check(
            |text, selected| set(text, selected, "dir", Some("rtl")),
            &[("<p>a <i>b|</i></p>", "<p>a <i dir=\"rtl\">b|</i></p>"), ("a|", "-")],
        );
        check(
            |text, selected| set(text, selected, "dir", None),
            &[("<p dir='rtl'>a|</p>", "<p>a|</p>"), ("<p>a|</p>", "-")],
        );
    }

    #[test]
    fn lines_become_a_list_and_come_back() {
        let bulleted = |text: &str, selected| list(text, selected, List::Bulleted);
        check(
            bulleted,
            &[
                (
                    "\n  [um\n  dois <i>e\n  meio</i>\n\n  tr\u{ea}s]\n",
                    "\n  [<ul>\n      <li>um</li>\n      <li>dois <i>e\n  meio</i></li>\n      \
                     <li>tr\u{ea}s</li>\n  </ul>]\n",
                ),
                ("\n<p>a|</p>\n", "\n[<ul>\n    <li><p>a</p></li>\n</ul>]\n"),
                ("\n  <ul>\n    <li>a|</li>\n    <li> b </li>\n  </ul>", "\n  [a\n  b]"),
                ("<ol class='x'><li>a|</li></ol>", "<ul class='x'><li>a|</li></ul>"),
                ("<ul>[<li>a</li>]</ul>", "-"),
                ("<p>a [b] c</p>", "[<ul>\n    <li><p>a b c</p></li>\n</ul>]"),
                ("\n|\n", "-"),
            ],
        );
    }

    #[test]
    fn blocks_go_in_a_quotation_and_out_of_it() {
        check(
            indent_more,
            &[
                (
                    "\n  [<p>a</p>\n  <p>b</p>\n]",
                    "\n  [<blockquote>\n      <p>a</p>\n      <p>b</p>\n  </blockquote>]\n",
                ),
                ("<p>a|</p>", "[<blockquote>\n    <p>a</p>\n</blockquote>]"),
                ("[<pre>a\nb</pre>]", "[<blockquote>\n    <pre>a\nb</pre>\n</blockquote>]"),
                ("<p>a [b]</p>", "[<blockquote>\n    <p>a b</p>\n</blockquote>]"),
                ("[<p>a</p><p>b]</p>", "-"),
            ],
        );
        check(
            indent_less,
            &[
                (
                    "\n  <blockquote>\n      <p>a|</p>\n      <p>b</p>\n  </blockquote>",
                    "\n  [<p>a</p>\n  <p>b</p>]",
                ),
                ("[<blockquote>a</blockquote>]", "[a]"),
                ("<p>a|</p>", "-"),
            ],
        );
    }

    #[test]
    fn letters_change_their_case_and_tags_do_not() {
        let to = |case| move |text: &str, selected| change_case(text, selected, case);
        check(
            to(Case::Upper),
            &[
                (
                    "[a <b class='x'>&eacute;&nbsp;c&amp;</b>]",
                    "[A <b class='x'>\u{c9}&nbsp;C&amp;</b>]",
                ),
                ("[A]", "-"),
                ("|a", "-"),
                ("<[b>a]</b>", "-"),
            ],
        );
        check(to(Case::Lower), &[("[ABC]d", "[abc]d")]);
        check(
            to(Case::Title),
            &[("[\u{201c}um D<i>O</i>IS d'\u{e1}gua]", "[\u{201c}Um D<i>o</i>is D'\u{e1}gua]")],
        );
        check(to(Case::Sentence), &[("[ um DOIS]", "[ Um dois]")]);
    }

    #[test]
    fn tags_are_taken_out_in_pairs() {
        check(
            strip,
            &[
                ("<p>[a <b>b</b><br/>c]</p>", "<p>[a bc]</p>"),
                ("<p>[a <b>b</b> <i>c] d</i></p>", "<p>[a b <i>c] d</i></p>"),
                ("<p>[a]</p>", "-"),
                ("<p>a|</p>", "-"),
            ],
        );
        check(
            |text, selected| unwrap(text, selected.start),
            &[
                ("<p>a <b|>b</b> c</p>", "<p>a |b c</p>"),
                ("<p>a <b>b</|b> c</p>", "<p>a b| c</p>"),
                ("<p>a<br|/>b</p>", "<p>a|b</p>"),
                ("<p>a|b</p>", "-"),
            ],
        );
        assert_eq!(unwrap("<body>a</body>", 2), None);
    }

    #[test]
    fn the_last_open_element_is_closed() {
        check(
            |text, selected| close(text, selected.start).ok(),
            &[
                ("<p>a <b>b|", "<p>a <b>b</b>|"),
                ("<p>a <b>b</b><br/>|", "<p>a <b>b</b><br/></p>|"),
                ("<p>a</p>|", "-"),
                ("<p|>", "-"),
            ],
        );
        assert_eq!(close("<body><p></p>", 13), Err("No open tags found at this position."));
    }

    #[test]
    fn an_id_and_a_link_are_given_to_what_is_there() {
        check(
            |text, selected| name(text, selected, "href", "b.xhtml?x&y"),
            &[
                ("<p>a [b]</p>", "<p>a <a href=\"b.xhtml?x&amp;y\">[b]</a></p>"),
                ("<p>a <a href='c'>b|</a></p>", "<p>a <a href='b.xhtml?x&amp;y'>b|</a></p>"),
                ("<p|>a</p>", "-"),
                ("<p>[a <a>b</a>]</p>", "-"),
            ],
        );
        check(
            |text, selected| name(text, selected, "id", "n1"),
            &[
                ("<p|>a</p>", "<p id=\"n1\">|a</p>"),
                ("<p>a|b</p>", "<p>a<a id=\"n1\">|</a>b</p>"),
                ("<p>a <a href='c'>b|</a></p>", "<p>a <a href='c' id=\"n1\">b|</a></p>"),
            ],
        );
        check(
            |text, selected| name(text, selected, "id", ""),
            &[("<p id='x'|>a</p>", "<p>|a</p>"), ("<p>a|</p>", "-")],
        );
        let (text, at) = read("<p>a <a href='c&amp;d' id='x'>b|</a></p>");
        assert_eq!(named(&text, at.clone(), "href").as_deref(), Some("c&d"));
        assert_eq!(named(&text, at, "id").as_deref(), Some("x"));
    }

    #[test]
    fn a_tag_leads_to_a_file_or_to_a_style() {
        let text = "<p class=\"um dois\" id='x'><a href='b.xhtml#n&amp;'>x</a><image \
            xlink:href='c.png'/></p>";
        let at = |needle: &str| pointer(text, text.find(needle).unwrap());
        let look = |element: &str, class: &str| {
            Some(Pointer::Style { element: element.into(), class: class.into() })
        };
        assert_eq!(at("p class"), look("p", ""));
        assert_eq!(at("class"), look("p", "um"));
        assert_eq!(at("m dois"), look("p", "um"));
        assert_eq!(at("dois"), look("p", "dois"));
        assert_eq!(at("id="), look("p", ""));
        assert_eq!(at(".xhtml"), Some(Pointer::Link("b.xhtml#n&".into())));
        assert_eq!(at("a href"), look("a", ""));
        assert_eq!(at("xlink"), Some(Pointer::Link("c.png".into())));
        assert_eq!(at("x</a>"), None);
        assert_eq!(at("/p>"), None);
        let page = "<style>/* */ p.x {}</style>";
        assert_eq!(own_definition(page, "p", "x"), page.find("p.x"));
    }

    #[test]
    fn nothing_breaks_wherever_the_selection_is() {
        let text = "<html><body><p cl='\u{e9}'>a <b>\u{1F600}</b>&eacute;</p>\n<ul><li>x<li></ul>\
            </i><blockquote>q</body></html>";
        let places: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
        for (index, start) in places.iter().enumerate() {
            for end in &places[index..] {
                let at = *start..*end;
                let edits = [
                    toggle(text, at.clone(), "b"),
                    block(text, at.clone(), "h2", true),
                    declare(text, at.clone(), "a", "b"),
                    set(text, at.clone(), "dir", Some("ltr")),
                    list(text, at.clone(), List::Numbered),
                    indent_more(text, at.clone()),
                    indent_less(text, at.clone()),
                    change_case(text, at.clone(), Case::Title),
                    strip(text, at.clone()),
                    unwrap(text, *start),
                    close(text, *start).ok(),
                    name(text, at.clone(), "id", "x"),
                ];
                for Edit { range, new, selected } in edits.into_iter().flatten() {
                    let mut text = text.to_string();
                    text.replace_range(range, &new);
                    assert!(text.get(selected).is_some());
                }
                let _ = pointer(text, *start);
            }
        }
    }

    #[test]
    fn the_tag_the_cursor_is_in_is_described() {
        let role = [("epub:type", Some("tip")), ("role", Some("doc-tip"))];
        check(
            |text, selected| describe(text, selected, &role),
            &[
                (
                    "<p>a</p><as|ide role='x'>b</aside>",
                    "<p>a</p><aside role='doc-tip' epub:type=\"tip\">|b</aside>",
                ),
                ("<hr|/>", "<hr epub:type=\"tip\" role=\"doc-tip\"/>|"),
                ("<p>a|b</p>", "-"),
                ("<p>ab</|p>", "-"),
            ],
        );
        check(
            |text, selected| describe(text, selected, &[("role", None)]),
            &[("<p role='x'| id='y'>a</p>", "<p id='y'>|a</p>")],
        );
        let (text, selected) = read("<p>a</p><sec|tion>b</section>");
        assert_eq!(opened(&text, selected.start), Some("section"));
    }
}
