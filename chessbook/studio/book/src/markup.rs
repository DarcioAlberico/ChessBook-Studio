//! Where things are in the source of a chapter, however wrong it is: the parts
//! it is made of, the element at a place, and the place of an element.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// `<p>`
    Open,
    /// `</p>`
    Close,
    /// `<br/>`, or a tag that never holds anything.
    Single,
    Comment,
    /// `<![CDATA[ ]]>`
    Data,
    /// `<?xml ?>`
    Instruction,
    Doctype,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part<'a> {
    pub kind: Kind,
    pub range: Range<usize>,
    /// The name of a tag, and nothing for the rest.
    pub name: &'a str,
}

/// The elements of HTML that never hold anything, closed or not.
const EMPTY: [&str; 13] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

pub(crate) fn is_empty(name: &str) -> bool {
    EMPTY.contains(&name)
}

/// Whether an attribute names other elements by their ids.
pub(crate) fn is_reference(attribute: &str) -> bool {
    matches!(
        attribute,
        "for"
            | "headers"
            | "aria-labelledby"
            | "aria-describedby"
            | "aria-controls"
            | "aria-owns"
            | "aria-details"
            | "aria-flowto"
    )
}

/// The whole of `text` in order, without gaps.
pub fn parts(text: &str) -> impl Iterator<Item = Part<'_>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let part = part(text, at)?;
        at = part.range.end;
        Some(part)
    })
}

fn part(text: &str, at: usize) -> Option<Part<'_>> {
    let rest = text.get(at..).filter(|rest| !rest.is_empty())?;
    let until = |needle: &str| rest.find(needle).map_or(rest.len(), |found| found + needle.len());
    let mut name = "";
    let (kind, length) = if !rest.starts_with('<') {
        (Kind::Text, rest.find('<').unwrap_or(rest.len()))
    } else if rest.starts_with("<!--") {
        (Kind::Comment, until("-->"))
    } else if rest.starts_with("<![CDATA[") {
        (Kind::Data, until("]]>"))
    } else if rest.starts_with("<?") {
        (Kind::Instruction, until("?>"))
    } else if rest.starts_with("<!") {
        (Kind::Doctype, until(">"))
    } else {
        let closes = rest.starts_with("</");
        let start = 1 + usize::from(closes);
        let end = rest[start..]
            .find(|letter: char| letter.is_whitespace() || "<>/\"'=".contains(letter))
            .map_or(rest.len(), |found| start + found);
        name = &rest[start..end];
        let length = tag_length(rest);
        let kind = if closes {
            Kind::Close
        } else if rest[..length].ends_with("/>") || EMPTY.contains(&name) {
            Kind::Single
        } else {
            Kind::Open
        };
        (kind, length)
    };
    Some(Part { kind, range: at..at + length, name })
}

/// How long the tag at the start of `rest` is. One that is never closed ends
/// where the next begins.
fn tag_length(rest: &str) -> usize {
    let mut quote = None;
    for (at, letter) in rest.char_indices().skip(1) {
        match (letter, quote) {
            ('<', _) => return at,
            ('>', None) => return at + 1,
            ('"' | '\'', None) => quote = Some(letter),
            _ if quote == Some(letter) => quote = None,
            _ => {}
        }
    }
    rest.len()
}

/// An element by the way to it from the root: which child to take at each step,
/// counting only elements.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub path: Vec<usize>,
    /// How many of its child elements end before the place.
    pub before: usize,
}

/// The innermost element at `at`. The tags of an element are inside it.
pub fn place(text: &str, at: usize) -> Place {
    // The names of the open elements, and how many children each had so far.
    // The first stands for the document, whose child is the root.
    let mut open = vec![("", 0)];
    let mut path = Vec::new();
    for part in parts(text) {
        if part.range.start >= at && part.range.start > 0 {
            break;
        }
        let inside = part.range.end > at;
        match part.kind {
            Kind::Open | Kind::Single => {
                let children = open.last_mut().map_or(0, |(_, children)| {
                    *children += 1;
                    *children - 1
                });
                if part.kind == Kind::Open || inside {
                    path.push(children);
                    open.push((part.name, 0));
                }
            }
            Kind::Close if !inside => {
                if let Some(found) = open.iter().rposition(|(name, _)| *name == part.name)
                    && found > 0
                {
                    open.truncate(found);
                    path.truncate(found - 1);
                }
            }
            _ => {}
        }
        if inside {
            break;
        }
    }
    let before = open.last().map_or(0, |(_, children)| *children);
    // The root needs no step: it is where every way starts.
    Place { path: path.into_iter().skip(1).collect(), before }
}

/// The byte where letter `offset` of child `node` of the element at `path` is,
/// or where the element begins when it has no such child. As the web view
/// counts: every kind of node is a child, and letters are UTF-16 units.
pub fn locate(text: &str, path: &[usize], node: Option<(usize, usize)>) -> Option<usize> {
    let mut steps = path.iter();
    let mut wanted = Some(0);
    let mut parts = parts(text);
    // How deep the elements that are not on the way go, and the children seen.
    let (mut depth, mut children) = (0, 0);
    let element = loop {
        let part = parts.next()?;
        match part.kind {
            Kind::Open | Kind::Single => {
                if depth == 0 && Some(children) == wanted {
                    wanted = steps.next().copied();
                    children = 0;
                    if wanted.is_none() {
                        break part;
                    }
                    // Nothing is inside a tag that holds nothing.
                    if part.kind == Kind::Single {
                        return Some(part.range.start);
                    }
                } else {
                    children += usize::from(depth == 0);
                    depth += usize::from(part.kind == Kind::Open);
                }
            }
            Kind::Close if depth > 0 => depth -= 1,
            // The element ends before the child looked for.
            Kind::Close => return Some(part.range.start),
            _ => {}
        }
    };
    let start = Some(element.range.start);
    let Some((node, offset)) = node else { return start };
    if element.kind == Kind::Single {
        return start;
    }
    let (mut depth, mut seen) = (0, 0);
    for part in parts {
        match part.kind {
            Kind::Close if depth == 0 => return start,
            Kind::Close => depth -= 1,
            _ if depth > 0 => depth += usize::from(part.kind == Kind::Open),
            _ if seen < node => {
                seen += 1;
                depth += usize::from(part.kind == Kind::Open);
            }
            Kind::Text => return Some(part.range.start + letter(&text[part.range], offset)),
            _ => return Some(part.range.start),
        }
    }
    start
}

/// The byte of `source` where UTF-16 unit `offset` of the text it stands for is.
fn letter(source: &str, offset: usize) -> usize {
    let (mut at, mut units) = (0, 0);
    while units < offset {
        let rest = &source[at..];
        let Some(next) = rest.chars().next() else { break };
        let entity = (next == '&').then(|| rest.find(';')).flatten().filter(|end| {
            rest[1..*end].chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '#')
        });
        if let Some(end) = entity {
            at += end + 1;
            units += 1;
        } else {
            at += next.len_utf8();
            units += next.len_utf16();
        }
    }
    at
}

/// Where the tag of the element whose `id` is `mark` begins, or of the anchor
/// that has it for a name.
pub fn mark(text: &str, mark: &str) -> Option<usize> {
    let is_tag = |part: &Part| matches!(part.kind, Kind::Open | Kind::Single);
    let has = |part: &Part, key| attribute(&text[part.range.clone()], key) == Some(mark);
    parts(text)
        .filter(is_tag)
        .find(|part| has(part, "id") || part.name == "a" && has(part, "name"))
        .map(|part| part.range.start)
}

/// The value of an attribute of a tag, as it is written.
pub fn attribute<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    attributes(tag).find(|(name, _)| *name == key).map(|(_, value)| &tag[value])
}

/// The attributes of a tag that have a value, and where in the tag it is.
pub fn attributes(tag: &str) -> impl Iterator<Item = (&str, Range<usize>)> {
    let is_end = |letter: char| letter.is_whitespace() || "=>/".contains(letter);
    // To what follows the name.
    let mut at = tag.find(char::is_whitespace).unwrap_or(tag.len());
    std::iter::from_fn(move || {
        loop {
            at += tag[at..].find(|letter: char| !letter.is_whitespace() && letter != '/')?;
            let start = at;
            at += tag[at..].find(is_end).unwrap_or(tag.len() - at);
            let name = &tag[start..at];
            let after = tag[at..].trim_start();
            let Some(value) = after.strip_prefix('=') else {
                if after.starts_with('>') {
                    return None;
                }
                continue;
            };
            let value = value.trim_start();
            at = tag.len() - value.len();
            let quote = value.chars().next().filter(|quote| "\"'".contains(*quote));
            let (start, length) = match quote {
                Some(quote) => (at + 1, value[1..].find(quote)?),
                None => {
                    let ends = |letter: char| letter.is_whitespace() || letter == '>';
                    (at, value.find(ends).unwrap_or(value.len()))
                }
            };
            at = start + length + usize::from(quote.is_some());
            return Some((name, start..start + length));
        }
    })
}

/// The tag at `at` and the one that opens or closes the same element.
pub fn pair(text: &str, at: usize) -> Option<(Range<usize>, Option<Range<usize>>)> {
    let mut open: Vec<Part> = Vec::new();
    // Once the tag is found: it, and how many elements were open around it.
    let mut opened: Option<(Range<usize>, usize)> = None;
    for part in parts(text) {
        let here = part.range.contains(&at);
        if part.range.start > at && opened.is_none() {
            return None;
        }
        match part.kind {
            Kind::Open => {
                if here {
                    opened = Some((part.range.clone(), open.len()));
                }
                open.push(part);
            }
            Kind::Close => {
                let found = open.iter().rposition(|tag| tag.name == part.name);
                if here {
                    return Some((part.range, found.map(|found| open[found].range.clone())));
                }
                let Some(found) = found else { continue };
                open.truncate(found);
                if let Some((tag, depth)) = &opened
                    && found <= *depth
                {
                    let closes_it = found == *depth;
                    return Some((tag.clone(), closes_it.then_some(part.range)));
                }
            }
            Kind::Single if here => return Some((part.range, None)),
            _ if here => return None,
            _ => {}
        }
    }
    opened.map(|(tag, _)| (tag, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAPTER: &str = "<?xml version='1.0'?>\n<!DOCTYPE html>\n<html><head><title>T</title>\
        </head>\n<body>\n<p id='a>b'>um</p><!-- <i> --><p class=\"x\" id=\"nota\">do&atilde;o \
        <b>tr\u{1F600}s</b><br/>qua<img src='x.png'>tro</p>\n</body></html>";

    fn at(needle: &str) -> usize {
        CHAPTER.find(needle).unwrap()
    }

    fn way(needle: &str) -> (Vec<usize>, usize) {
        let place = place(CHAPTER, at(needle));
        (place.path, place.before)
    }

    #[test]
    fn a_place_in_the_text_is_an_element_of_the_page() {
        assert_eq!(way("T<"), (vec![0, 0], 0));
        assert_eq!(way("um"), (vec![1, 0], 0));
        assert_eq!(way("id='a"), (vec![1, 0], 0));
        assert_eq!(way("do&"), (vec![1, 1], 0));
        assert_eq!(way("r\u{1F600}"), (vec![1, 1, 0], 0));
        assert_eq!(way("r/>"), (vec![1, 1, 1], 0));
        assert_eq!(way("ua<img"), (vec![1, 1], 2));
        assert_eq!(way("ro</p>"), (vec![1, 1], 3));
        assert_eq!(way("/body>"), (vec![1], 2));
        assert_eq!(place(CHAPTER, 0), Place::default());
        assert_eq!(place("", 0), Place::default());
        // A tag nobody opened closes nothing.
        assert_eq!(place("<html><p>a</i>b", 14).path, [0]);
    }

    #[test]
    fn a_place_in_the_page_is_found_in_the_text() {
        let find = |path: &[usize], node| locate(CHAPTER, path, node);
        assert_eq!(find(&[], None), Some(at("<html")));
        assert_eq!(find(&[1, 0], Some((0, 1))), Some(at("m</p>")));
        // The entity and the letter outside the basic plane, as the page counts.
        assert_eq!(find(&[1, 1], Some((0, 3))), Some(at("o <b>")));
        assert_eq!(find(&[1, 1, 0], Some((0, 4))), Some(at("s</b>")));
        // The text after an element, a comment among the children of the body.
        assert_eq!(find(&[1, 1], Some((2, 0))), Some(at("<br/>")));
        assert_eq!(find(&[1, 1], Some((3, 2))), Some(at("a<img")));
        assert_eq!(find(&[1, 1], Some((5, 1))), Some(at("ro</p>")));
        assert_eq!(find(&[1], Some((2, 0))), Some(at("<!-- ")));
        // What the text no longer has.
        assert_eq!(find(&[1, 0], Some((7, 0))), Some(at("<p id='a")));
        assert_eq!(find(&[1, 9], None), Some(at("</body>")));
        assert_eq!(locate("", &[0], None), None);
    }

    #[test]
    fn every_place_comes_back_to_the_element_it_is_in() {
        for (at, _) in CHAPTER.char_indices().filter(|(at, _)| *at > self::at("<html")) {
            let there = place(CHAPTER, at);
            let start = locate(CHAPTER, &there.path, None).unwrap();
            assert!(start <= at);
            assert_eq!(place(CHAPTER, start + 1).path, there.path, "at {at}");
        }
    }

    #[test]
    fn a_mark_is_found_by_its_id_or_its_name() {
        assert_eq!(mark(CHAPTER, "nota"), Some(at("<p class")));
        assert_eq!(mark(CHAPTER, "a>b"), Some(at("<p id='a")));
        assert_eq!(mark("<p name='x'/><a href='#x' name = 'x'>", "x"), Some(13));
        assert_eq!(mark("<p title=' id=\"x\" '>", "x"), None);
        assert_eq!(mark("<p hidden id=\"x\"", "x"), Some(0));
        assert_eq!(mark("<p id>", ""), None);
    }

    #[test]
    fn a_tag_is_paired_with_the_one_of_the_same_element() {
        let text = "<p>a<b><p>x</p></b>y<br/></p><i>";
        let read = |at| {
            pair(text, at).map(|(tag, other)| (&text[tag], other.map(|other| (other.start, other))))
        };
        assert_eq!(read(1), Some(("<p>", Some((25, 25..29)))));
        assert_eq!(read(26), Some(("</p>", Some((0, 0..3)))));
        assert_eq!(read(7), Some(("<p>", Some((11, 11..15)))));
        assert_eq!(read(21), Some(("<br/>", None)));
        assert_eq!(read(29), Some(("<i>", None)));
        assert_eq!(read(3), None);
        // The end of the outer element ends the search for the inner one's.
        assert_eq!(pair("<p><b>x</p></b>", 4), Some((3..6, None)));
    }

    #[test]
    fn nothing_is_lost_however_the_file_is_cut() {
        for (cut, _) in CHAPTER.char_indices() {
            for text in [&CHAPTER[cut..], &CHAPTER[..cut]] {
                let mut end = 0;
                for part in parts(text) {
                    assert_eq!(part.range.start, end);
                    assert!(part.range.end > end);
                    end = part.range.end;
                }
                assert_eq!(end, text.len());
                let _ = (place(text, cut), pair(text, 0), mark(text, "nota"));
                let _ = locate(text, &[1, 1], Some((3, 2)));
            }
        }
    }
}
