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

/// What is wrong with a chapter. The first mistake in a tag hides what comes
/// after it, but the lack of a part of the page does not hide another.
pub fn check(text: &str) -> Vec<Flaw> {
    let mut check = Check { text, open: Vec::new(), seen: [0; 3], declared: 0, has_doctype: false };
    if let Err(flaw) = check.tags() {
        return vec![*flaw];
    }
    let mut flaws = Vec::new();
    for (count, (_, message)) in check.seen.iter().zip(ONCE) {
        if *count != 1 {
            flaws.push(flaw(text, 0, message, ["", ""]));
        }
    }
    if check.declared != 1 {
        let message = "Missing or multiple \"xml declaration header\"";
        flaws.push(flaw(text, 0, message, ["", ""]));
    }
    if flaws.is_empty() {
        flaws.extend(misread(text));
    }
    flaws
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
    let options = ParsingOptions { allow_dtd: true, ..ParsingOptions::default() };
    let plain = without_entities(text);
    let error = Document::parse_with_options(&plain, options).err()?;
    let place = error.pos();
    let reason = error.to_string();
    // It says where at the end.
    let reason = reason.split(" at ").next().unwrap_or(&reason);
    Some(Flaw {
        line: usize::try_from(place.row).unwrap_or(1),
        column: usize::try_from(place.col).unwrap_or(1),
        message: "The code cannot be read as XML: %1",
        values: [reason.to_string(), String::new()],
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
    /// The names of the elements that are open.
    open: Vec<String>,
    /// How many there were of each of [`ONCE`].
    seen: [usize; 3],
    declared: usize,
    has_doctype: bool,
}

type Checked = Result<(), Box<Flaw>>;

impl Check<'_> {
    fn fail(&self, at: usize, message: &'static str, values: [&str; 2]) -> Checked {
        Err(Box::new(flaw(self.text, at, message, values)))
    }

    fn tags(&mut self) -> Checked {
        let text = self.text;
        for part in parts(text) {
            let (at, source) = (part.range.start, &text[part.range.clone()]);
            match part.kind {
                Part::Text => {
                    if let Some(found) = source.find('>') {
                        return self.fail(at + found, "Illegal character in the text", ["", ""]);
                    }
                }
                Part::Instruction
                    if source.starts_with("<?xml") && !source.starts_with("<?xml-") =>
                {
                    self.declared += 1;
                    if self.seen[0] > 0 || self.has_doctype {
                        let message =
                            "An xml declaration must come before the \"html\" tag and DOCTYPE";
                        return self.fail(at, message, ["", ""]);
                    }
                }
                Part::Doctype => {
                    self.has_doctype = true;
                    if self.seen[0] > 0 {
                        let message = "A DOCTYPE must come before the \"html\" tag";
                        return self.fail(at, message, ["", ""]);
                    }
                }
                Part::Open | Part::Single | Part::Close => {
                    self.tag(at, source, part.name, part.kind == Part::Close)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn tag(&mut self, at: usize, source: &str, written: &str, closes: bool) -> Checked {
        let name = written.to_lowercase();
        if name.is_empty() {
            return self.fail(at, "Illegal character in the text", ["", ""]);
        }
        if name.chars().count() > LONGEST_NAME {
            return self.fail(at, "Tag name not properly delimited: \"%1\"", [&name, ""]);
        }
        let rest = &source[1 + usize::from(closes) + written.len()..];
        if rest.starts_with(['"', '\'']) {
            let message = "Tag attribute not properly space delimited: \"%1\"";
            return self.fail(at, message, [&name, ""]);
        }
        let is_whole = source.ends_with('>');
        if closes && is_whole {
            return self.close(at, &name);
        }
        let is_closed = source.ends_with("/>");
        let kind = self.attributes(at, rest.trim_end_matches('>').trim_end_matches('/'))?;
        if !is_whole {
            return self.fail(at, "Illegal character in the text", ["", ""]);
        }
        if !is_closed {
            self.begin(at, &name)?;
        }
        if name == "link" && kind.is_sheet && !kind.is_css {
            let message = "Missing or incorrect type=\"text/css\" in css link tag";
            return self.fail(at, message, ["", ""]);
        }
        if !is_closed {
            self.open.push(name);
        }
        Ok(())
    }

    fn close(&mut self, at: usize, name: &str) -> Checked {
        if self.open.last().is_none_or(|last| last != name) {
            let message = "Improperly nested tags: parsing end tag \"%1\" \
                           but current parse path is \"%2\"";
            return self.fail(at, message, [name, &self.open.join(".")]);
        }
        if EMPTY.contains(&name) {
            return self.fail(at, "Void tag: %1 has an illegal ending tag", [name, ""]);
        }
        self.open.pop();
        Ok(())
    }

    /// Minds where the parts of the page begin.
    fn begin(&mut self, at: usize, name: &str) -> Checked {
        if name == "p" && self.open.iter().any(|open| open == "p") {
            let message = "Can not nest a \"p\" tag inside another \"p\" tag";
            return self.fail(at, message, ["", ""]);
        }
        let Some(which) = ONCE.iter().position(|(once, _)| *once == name) else { return Ok(()) };
        self.seen[which] += 1;
        let [html, _, body] = self.seen;
        match name {
            "body" if html == 0 => self.fail(at, "Tag \"%1\" found before \"html\"", [name, ""]),
            "html" | "head" if body > 0 => {
                self.fail(at, "Tag \"%1\" found after \"body\"", [name, ""])
            }
            _ => Ok(()),
        }
    }

    /// Reads what comes after the name in a tag.
    fn attributes(&self, at: usize, source: &str) -> Result<Sheet, Box<Flaw>> {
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
                return Err(Box::new(flaw(self.text, at, message, [&name, ""])));
            };
            let Some(end) = value[1..].find(quote) else {
                let message = "Attribute \"%1\" has unmatched quotes on attribute value";
                return Err(Box::new(flaw(self.text, at, message, [&name, ""])));
            };
            let said = &value[1..=end];
            sheet.is_sheet |= name == "rel" && said == "stylesheet";
            sheet.is_css |= name == "type" && said == "text/css";
            rest = &value[end + 2..];
        }
        Ok(sheet)
    }
}

/// What a link says of what it leads to.
#[derive(Default)]
struct Sheet {
    is_sheet: bool,
    is_css: bool,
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
        assert_eq!(check(&page).len(), 1);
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
