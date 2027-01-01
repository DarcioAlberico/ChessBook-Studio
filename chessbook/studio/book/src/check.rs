//! What keeps a chapter from being read: the least that is asked of its code
//! for a reader to show it at all.

use roxmltree::{Document, ParsingOptions};

use crate::Book;
use crate::kind::Kind;
use crate::markup::{Kind as Part, parts};

/// Something wrong in the code, and where, counted from one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flaw {
    pub line: usize,
    pub column: usize,
    /// In English, with `%1` and `%2` for `values`.
    pub message: &'static str,
    pub values: [String; 2],
}

/// The elements a page has one of.
const ONCE: [(&str, &str); 3] = [
    ("html", "Missing or multiple \"html\" tags"),
    ("head", "Missing or multiple \"head\" tags"),
    ("body", "Missing or multiple \"body\" tags"),
];

/// The elements that hold nothing, and have no tag to close them.
const EMPTY: [&str; 23] = [
    "area",
    "base",
    "basefont",
    "bgsound",
    "br",
    "col",
    "command",
    "embed",
    "event-source",
    "frame",
    "hr",
    "img",
    "input",
    "keygen",
    "link",
    "menuitem",
    "meta",
    "param",
    "source",
    "spacer",
    "track",
    "wbr",
    "mbp:pagebreak",
];

/// A tag whose name is longer than this has lost its end.
const LONGEST_NAME: usize = 20;

/// How many mistakes of a chapter are told.
const MOST: usize = 100;

impl Book {
    /// What is wrong in the chapters, in reading order.
    pub fn flaws(&self) -> Vec<(String, Flaw)> {
        let mut flaws = Vec::new();
        for path in self.all_chapters() {
            let found = self.text(&path).map(|text| check(&text)).unwrap_or_default();
            flaws.extend(found.into_iter().map(|flaw| (path.clone(), flaw)));
        }
        flaws
    }

    /// How many chapters no reader can show.
    pub fn broken(&self) -> usize {
        self.broken_chapters().len()
    }

    pub(crate) fn broken_chapters(&self) -> Vec<String> {
        let is_broken = |path: &String| self.text(path).is_some_and(|it| misread(&it).is_some());
        self.all_chapters().into_iter().filter(is_broken).collect()
    }

    /// The chapters in reading order, and the ones outside it after.
    pub fn all_chapters(&self) -> Vec<String> {
        let listing = self.listing().into_iter().filter(|(kind, _)| *kind == Kind::Chapter);
        listing.flat_map(|(_, files)| files).map(str::to_string).collect()
    }
}

/// What is wrong with a chapter, in its order. A mistake that only follows from
/// another is not told; the ones XML minds are, once the tags are right.
pub fn check(text: &str) -> Vec<Flaw> {
    let mut check = Check::new(text);
    check.tags();
    let Check { mut flaws, seen, declared, .. } = check;
    let are_tags_right = flaws.is_empty();
    // One too many may be what was told already.
    let is_odd = |count: usize| count == 0 || count > 1 && are_tags_right;
    let mut lacks = Vec::new();
    for (count, (_, message)) in seen.into_iter().zip(ONCE) {
        if is_odd(count) {
            lacks.push(flaw(text, 0, message, ["", ""]));
        }
    }
    if is_odd(declared) {
        let message = "Missing or multiple \"xml declaration header\"";
        lacks.push(flaw(text, 0, message, ["", ""]));
    }
    lacks.append(&mut flaws);
    if lacks.is_empty() {
        lacks = all_misread(text);
    }
    lacks.truncate(MOST);
    lacks
}

fn flaw(text: &str, at: usize, message: &'static str, values: [&str; 2]) -> Flaw {
    let before = &text[..at];
    let line = before.rfind('\n').map_or(0, |end| end + 1);
    Flaw {
        line: before.matches('\n').count() + 1,
        column: before[line..].chars().count() + 1,
        message,
        values: values.map(str::to_string),
    }
}

/// Why XML does not take the text, if it does not.
pub(crate) fn misread(text: &str) -> Option<Flaw> {
    misread_plain(&without_entities(text))
}

/// The same, going on after each `&` that is out of place.
fn all_misread(text: &str) -> Vec<Flaw> {
    let mut plain = without_entities(text);
    let mut flaws = Vec::new();
    while let Some(flaw) = misread_plain(&plain) {
        let line: usize = plain.split_inclusive('\n').take(flaw.line - 1).map(str::len).sum();
        let letters = plain[line..].char_indices().nth(flaw.column.saturating_sub(1));
        flaws.push(flaw);
        match letters {
            Some((column, '&')) if flaws.len() < MOST => {
                plain.replace_range(line + column..=line + column, "x");
            }
            _ => break,
        }
    }
    flaws
}

fn misread_plain(plain: &str) -> Option<Flaw> {
    let options = ParsingOptions { allow_dtd: true, ..ParsingOptions::default() };
    let error = Document::parse_with_options(plain, options).err()?;
    let place = error.pos();
    let reason = error.to_string();
    // Where it is has columns of its own.
    let reason = reason.replacen(&format!(" at {place}"), "", 1);
    Some(Flaw {
        line: usize::try_from(place.row).unwrap_or(1),
        column: usize::try_from(place.col).unwrap_or(1),
        message: "The code cannot be read as XML: %1",
        values: [reason, String::new()],
    })
}

/// The text with an `x` for each letter of the entities that XHTML 1.1 has
/// names for, if it is what the text says it is. Every place stays the same.
fn without_entities(text: &str) -> String {
    let mut plain = text.to_string();
    let is_xhtml_1 = parts(text)
        .take_while(|part| part.kind != Part::Open)
        .any(|part| part.kind == Part::Doctype && text[part.range].contains("//DTD XHTML 1"));
    if !is_xhtml_1 {
        return plain;
    }
    let mut at = 0;
    while let Some(start) = plain[at..].find('&').map(|found| at + found) {
        at = start + 1;
        let rest = &plain[at..];
        let length = rest.find(|letter: char| !letter.is_ascii_alphanumeric()).unwrap_or(0);
        if length > 0 && rest[length..].starts_with(';') {
            let entity = start..at + length + 1;
            plain.replace_range(entity.clone(), &"x".repeat(entity.len()));
        }
    }
    plain
}

struct Check<'a> {
    text: &'a str,
    flaws: Vec<Flaw>,
    /// The elements that are open.
    open: Vec<Open>,
    /// The names of the elements that were taken as closed without the tag for
    /// it, and how many were open then. That tag may still come.
    owed: Vec<(String, usize)>,
    /// How many there were of each of [`ONCE`].
    seen: [usize; 3],
    declared: usize,
    has_doctype: bool,
}

struct Open {
    /// Nothing if the tag is too wrong to tell.
    name: String,
    /// Whether the lack of its end is told already.
    is_told: bool,
}

impl Check<'_> {
    fn new(text: &str) -> Check<'_> {
        Check {
            text,
            flaws: Vec::new(),
            open: Vec::new(),
            owed: Vec::new(),
            seen: [0; 3],
            declared: 0,
            has_doctype: false,
        }
    }

    fn fail(&mut self, at: usize, message: &'static str, values: [&str; 2]) {
        // Nobody goes through more, and each costs the lines before it.
        if self.flaws.len() < MOST {
            self.flaws.push(flaw(self.text, at, message, values));
        }
    }

    fn tags(&mut self) {
        let text = self.text;
        for part in parts(text) {
            let (at, source) = (part.range.start, &text[part.range.clone()]);
            match part.kind {
                Part::Text => {
                    if let Some(found) = source.find('>') {
                        self.fail(at + found, "Illegal character in the text", ["", ""]);
                    }
                }
                Part::Instruction
                    if source.starts_with("<?xml") && !source.starts_with("<?xml-") =>
                {
                    self.declared += 1;
                    if self.seen[0] > 0 || self.has_doctype {
                        let message =
                            "An xml declaration must come before the \"html\" tag and DOCTYPE";
                        self.fail(at, message, ["", ""]);
                    }
                }
                Part::Doctype => {
                    self.has_doctype = true;
                    if self.seen[0] > 0 {
                        let message = "A DOCTYPE must come before the \"html\" tag";
                        self.fail(at, message, ["", ""]);
                    }
                }
                Part::Open | Part::Single | Part::Close => {
                    self.tag(at, source, part.name, part.kind == Part::Close);
                }
                _ => {}
            }
        }
    }

    fn tag(&mut self, at: usize, source: &str, written: &str, closes: bool) {
        let name = written.to_lowercase();
        let is_lost = name.chars().count() > LONGEST_NAME;
        if name.is_empty() || is_lost {
            if is_lost {
                self.fail(at, "Tag name not properly delimited: \"%1\"", [&name, ""]);
            } else {
                self.fail(at, "Illegal character in the text", ["", ""]);
            }
            // The tag that goes with it must not be a mistake of its own.
            if !closes {
                self.open.push(Open { name: String::new(), is_told: true });
            } else if let Some(last) = self.open.last_mut() {
                last.is_told = true;
            }
            return;
        }
        let rest = &source[1 + usize::from(closes) + written.len()..];
        let is_whole = source.ends_with('>');
        let is_closed = source.ends_with("/>");
        let mut sheet = Sheet::default();
        if rest.starts_with(['"', '\'']) {
            let message = "Tag attribute not properly space delimited: \"%1\"";
            self.fail(at, message, [&name, ""]);
        } else if !(closes && is_whole) {
            let attributes = rest.trim_end_matches('>').trim_end_matches('/');
            match Sheet::read(attributes) {
                Ok(read) => {
                    sheet = read;
                    if !is_whole {
                        self.fail(at, "Illegal character in the text", ["", ""]);
                    }
                }
                Err((message, attribute)) => self.fail(at, message, [&attribute, ""]),
            }
        }
        if closes {
            return self.close(at, &name);
        }
        if !is_closed {
            self.begin(at, &name);
        }
        if name == "link" && sheet.is_sheet && !sheet.is_css {
            let message = "Missing or incorrect type=\"text/css\" in css link tag";
            self.fail(at, message, ["", ""]);
        }
        if !is_closed {
            self.open.push(Open { name, is_told: false });
        }
    }

    fn close(&mut self, at: usize, name: &str) {
        let Some(found) = self.open.iter().rposition(|open| open.name == name) else {
            let owed = self.owed.iter().rposition(|(owed, _)| owed == name);
            if let Some(owed) = owed {
                self.owed.remove(owed);
            } else if self.open.last().is_some_and(|last| last.name.is_empty()) {
                self.open.pop();
            } else {
                self.nested(at, name);
            }
            return;
        };
        if self.open[found + 1..].iter().any(|open| !open.is_told) {
            self.nested(at, name);
        } else if EMPTY.contains(&name) {
            self.fail(at, "Void tag: %1 has an illegal ending tag", [name, ""]);
        }
        let left = self.open.drain(found..).skip(1).map(|open| (open.name, found));
        self.owed.extend(left);
        // Out of the element it was in, such a tag is a mistake again.
        self.owed.retain(|(_, depth)| *depth <= self.open.len());
    }

    fn nested(&mut self, at: usize, name: &str) {
        let message = "Improperly nested tags: parsing end tag \"%1\" \
                       but current parse path is \"%2\"";
        let names = self.open.iter().map(|open| open.name.as_str());
        let path = names.filter(|name| !name.is_empty()).collect::<Vec<_>>().join(".");
        self.fail(at, message, [name, &path]);
    }

    /// Minds where the parts of the page begin.
    fn begin(&mut self, at: usize, name: &str) {
        if name == "p"
            && let Some(outer) = self.open.iter().position(|open| open.name == "p")
        {
            if !self.open[outer].is_told {
                let message = "Can not nest a \"p\" tag inside another \"p\" tag";
                self.fail(at, message, ["", ""]);
            }
            if outer + 1 == self.open.len() {
                // It most likely lacks its end.
                self.open.pop();
                self.owed.push((name.into(), outer));
            } else {
                self.open[outer].is_told = true;
            }
        }
        let Some(which) = ONCE.iter().position(|(once, _)| *once == name) else { return };
        self.seen[which] += 1;
        let [html, _, body] = self.seen;
        match name {
            "body" if html == 0 => self.fail(at, "Tag \"%1\" found before \"html\"", [name, ""]),
            "html" | "head" if body > 0 => {
                self.fail(at, "Tag \"%1\" found after \"body\"", [name, ""]);
            }
            _ => {}
        }
    }
}

/// What a link says of what it leads to.
#[derive(Default)]
struct Sheet {
    is_sheet: bool,
    is_css: bool,
}

impl Sheet {
    /// Reads what comes after the name in a tag, or says what is wrong and with
    /// which attribute.
    fn read(source: &str) -> Result<Sheet, (&'static str, String)> {
        let mut sheet = Sheet::default();
        let mut rest = source;
        while let Some(equals) = rest.find('=') {
            let name = rest[..equals].trim().to_lowercase();
            let value = rest[equals + 1..].trim_start();
            let Some(quote) = value.chars().next().filter(|first| "\"'".contains(*first)) else {
                let word = value.split(char::is_whitespace).next().unwrap_or_default();
                let message = if word.contains(['"', '\'']) {
                    "Attribute \"%1\" has unmatched quotes on attribute value"
                } else {
                    "Attribute \"%1\" has missing quotes surrounding the value"
                };
                return Err((message, name));
            };
            let Some(end) = value[1..].find(quote) else {
                return Err(("Attribute \"%1\" has unmatched quotes on attribute value", name));
            };
            let said = &value[1..=end];
            sheet.is_sheet |= name == "rel" && said == "stylesheet";
            sheet.is_css |= name == "type" && said == "text/css";
            rest = &value[end + 2..];
        }
        Ok(sheet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "<?xml version=\"1.0\"?>\n<!DOCTYPE html>\n";

    fn page(body: &str) -> String {
        format!("{HEADER}<html><head><title>t</title></head>\n<body>{body}</body></html>")
    }

    /// The first flaw, with what it says and where.
    fn first(text: &str) -> (String, usize, usize) {
        let flaw = check(text).into_iter().next().expect("there is one");
        let [one, two] = &flaw.values;
        (flaw.message.replace("%1", one).replace("%2", two), flaw.line, flaw.column)
    }

    #[test]
    fn a_page_that_is_well_has_no_flaws() {
        let body = "<p class='a>b' id=\"é\">um<br/>\n&#160;&amp;<!-- <i> --><a id=\"x\"/></p>\
            <?dp n=\"2\"?><![CDATA[ > ]]>";
        assert_eq!(check(&page(body)), []);
        assert_eq!(check(&crate::mend::mend("<p>a<b>c", true)), []);
    }

    #[test]
    fn a_mistake_is_told_with_its_place() {
        let nested = "Improperly nested tags: parsing end tag \"p\" but current parse path is \
                      \"html.body.p.b\"";
        for (body, said, column) in [
            ("é<p><b>x</p>", nested, 15),
            ("<p>a > b</p>", "Illegal character in the text", 12),
            ("<p>a < b</p>", "Illegal character in the text", 12),
            ("<p><p>a</p></p>", "Can not nest a \"p\" tag inside another \"p\" tag", 10),
            ("<br></br>", "Void tag: br has an illegal ending tag", 11),
            ("<p a=b/>", "Attribute \"a\" has missing quotes surrounding the value", 7),
            ("<p a='b/>", "Attribute \"a\" has unmatched quotes on attribute value", 7),
            ("<p a=b'/>", "Attribute \"a\" has unmatched quotes on attribute value", 7),
            ("<li\">a</li>", "Tag attribute not properly space delimited: \"li\"", 7),
            ("<html>", "Tag \"html\" found after \"body\"", 7),
            (
                "<link rel='stylesheet'/>",
                "Missing or incorrect type=\"text/css\" in css link tag",
                7,
            ),
        ] {
            assert_eq!(first(&page(body)), (said.to_string(), 4, column), "{body}");
        }
    }

    #[test]
    fn each_mistake_is_told_and_what_follows_from_it_is_not() {
        // A `^` is before each place where one is.
        for (marked, all) in [
            (
                "<p>a ^> b</p>^<p a=b>c</p><p>d^</i></p>",
                &["Illegal", "Attribute", "Improperly"][..],
            ),
            // Two tags in the wrong order are one mistake.
            ("<p><b><i>a^</b></i></p><p>b</p>", &["Improperly"]),
            ("<p>a^<p>b</p><p>c</p>", &["Can"]),
            ("<p><b>a^<p>b</p><p>c</p></b></p>", &["Can"]),
            ("<p>a<br>b^</p><p>c<br>d^</p>", &["Improperly", "Improperly"]),
            ("<p>a ^< b</p><p>c</p>^</i>", &["Illegal", "Improperly"]),
            ("^<pumavidainteiradexadrez>a</p><p>c</p>", &["Tag"]),
            ("<p>a^</ p><p>c</p>", &["Illegal"]),
            ("^<p a='b>a</p><p>b^</i></p>", &["Attribute", "Improperly"]),
            ("<p><i>a^</p><p>b</i></p>", &["Improperly"]),
            ("<div><p><i>a^</p></div><p>b^</i></p>", &["Improperly", "Improperly"]),
            ("<p>a ^& b ^&nada; <a href='x?a^&b'>c</a></p>", &["The", "The", "The"]),
        ] {
            let flaws = check(&page(&marked.replace('^', "")));
            let word = |flaw: &Flaw| flaw.message.split([' ', ':']).next().unwrap().to_string();
            assert_eq!(flaws.iter().map(word).collect::<Vec<_>>(), all, "{marked}");
            let places = marked.match_indices('^').enumerate().map(|(nth, (at, _))| at - nth + 7);
            let columns: Vec<_> = flaws.iter().map(|flaw| flaw.column).collect();
            assert_eq!(columns, places.collect::<Vec<_>>(), "{marked}");
        }
        assert_eq!(check(&page(&"<p>a</i></p>".repeat(MOST + 1))).len(), MOST);
    }

    #[test]
    fn what_a_page_lacks_is_told_all_at_once() {
        let flaws = check("<p>a</p>");
        assert_eq!(flaws.len(), 4);
        assert!(flaws.iter().all(|flaw| (flaw.line, flaw.column) == (1, 1)));
        let twice = page("a").replacen("<head>", "<head></head><head>", 1);
        assert_eq!(first(&twice).0, "Missing or multiple \"head\" tags");
    }

    #[test]
    fn what_only_xml_minds_is_told_too() {
        let (said, line, column) = first(&page("<p>a & b</p>"));
        assert!(said.starts_with("The code cannot be read as XML: "), "{said}");
        assert_eq!((line, column), (4, 12));
        // The page of an EPUB 2 has names for more letters.
        let page = page("<p>&nbsp;&eacute;</p>");
        assert_eq!(check(&page).len(), 2);
        let old = "<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.1//EN\" \"x.dtd\">";
        assert_eq!(check(&page.replace("<!DOCTYPE html>", old)), []);
    }

    #[test]
    fn nothing_is_too_broken_to_be_checked() {
        let text = page("é<p a=\"ç\" b='<i>&x;&;</p><!-- ü<![CDATA[ş]]><?ñ");
        for (cut, _) in text.char_indices() {
            check(&text[cut..]);
            assert!(!check(&text[..cut]).is_empty());
        }
    }

    #[test]
    fn the_chapters_are_checked_in_reading_order() {
        let opf = "<package version='3.0'><manifest><item id='b' href='b.xhtml'/></manifest>\
            <spine><itemref idref='b'/></spine></package>";
        let good = page("a");
        let files = [
            ("l.opf", opf),
            ("a.xhtml", "<p>&nada;</p>"),
            ("b.xhtml", "<p>"),
            ("c.xhtml", good.as_str()),
        ];
        let book = Book::new(files.map(|(path, data)| (path.into(), data.into())).into());
        let mut paths: Vec<_> = book.flaws().into_iter().map(|(path, _)| path).collect();
        paths.dedup();
        assert_eq!((paths, book.broken()), (vec!["b.xhtml".into(), "a.xhtml".into()], 2));
    }
}
