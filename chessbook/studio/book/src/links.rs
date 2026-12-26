//! The links in the source of a file to other files.

use std::borrow::Cow;
use std::ops::Range;

use crate::markup::{self, Kind};

/// A link as it is written, but for the mark or the question at its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Link {
    pub range: Range<usize>,
    /// Where it leads, without the escapes of the markup but with those of the
    /// address.
    pub address: String,
}

/// How the source is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Language {
    Markup,
    Css,
}

/// The attributes that hold one link, whatever the prefix before the name.
const ATTRIBUTES: [&str; 8] =
    ["src", "href", "poster", "data", "altimg", "textref", "full-path", "URI"];

/// The links there are, in their order.
pub(crate) fn links(text: &str, language: Language) -> Vec<Link> {
    let mut found = Vec::new();
    let mut links = Links { text, found: &mut found };
    match language {
        Language::Css => links.css(0..text.len(), false),
        Language::Markup => links.markup(),
    }
    found
}

/// `text` with new addresses for some of its links, or `None` when `new` gives
/// none.
pub(crate) fn redirect(
    text: &str,
    language: Language,
    new: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let changes: Vec<(Range<usize>, String)> = links(text, language)
        .into_iter()
        .filter_map(|link| Some((link.range, new(&link.address)?)))
        .collect();
    (!changes.is_empty()).then(|| splice(text, changes))
}

/// `text` with each range, none of which overlaps another, replaced.
pub(crate) fn splice(text: &str, mut changes: Vec<(Range<usize>, String)>) -> String {
    changes.sort_by_key(|(range, _)| (range.start, range.end));
    let mut new = String::with_capacity(text.len());
    let mut at = 0;
    for (range, replacement) in changes {
        new.push_str(&text[at..range.start]);
        new.push_str(&replacement);
        at = range.end;
    }
    new.push_str(&text[at..]);
    new
}

struct Links<'a> {
    text: &'a str,
    found: &'a mut Vec<Link>,
}

impl Links<'_> {
    fn markup(&mut self) {
        // The element whose content is not markup, while inside it.
        let mut inside = "";
        for part in markup::parts(self.text) {
            match part.kind {
                Kind::Close if part.name == inside => inside = "",
                Kind::Text | Kind::Data | Kind::Comment if inside == "style" => {
                    self.css(part.range, false);
                }
                _ if !inside.is_empty() => {}
                Kind::Open | Kind::Single => {
                    self.tag(part.range, part.name);
                    if part.kind == Kind::Open && matches!(part.name, "style" | "script") {
                        inside = part.name;
                    }
                }
                Kind::Instruction if self.text[part.range.clone()].contains("xml-stylesheet") => {
                    self.tag(part.range, "");
                }
                _ => {}
            }
        }
    }

    fn tag(&mut self, tag: Range<usize>, element: &str) {
        for (name, value) in markup::attributes(&self.text[tag.clone()]) {
            let value = tag.start + value.start..tag.start + value.end;
            match name.rsplit(':').next().unwrap_or(name) {
                "style" => self.css(value, true),
                "srcset" => self.srcset(value),
                // Of anything but an object it is not a link.
                "data" if element != "object" => {}
                name if ATTRIBUTES.contains(&name) => self.link(value, true),
                _ => {}
            }
        }
    }

    /// `a.png 1x, b.png 2x`
    fn srcset(&mut self, range: Range<usize>) {
        let mut at = range.start;
        while at < range.end {
            let rest = &self.text[at..range.end];
            let start = rest
                .find(|letter: char| !letter.is_whitespace() && letter != ',')
                .unwrap_or(rest.len());
            let address = &rest[start..];
            let length = address.find(char::is_whitespace).unwrap_or(address.len());
            let bare = address[..length].trim_end_matches(',').len();
            self.link(at + start..at + start + bare, true);
            let after = &address[length..];
            // Whatever is said of its size, unless the comma came before.
            let skipped = if bare < length { 0 } else { after.find(',').unwrap_or(after.len()) };
            at += start + length + skipped;
        }
    }

    /// Whether the text is the value of an attribute, where quotes and `&` may
    /// be escaped, is told by `escaped`.
    fn css(&mut self, range: Range<usize>, escaped: bool) {
        let text = &self.text[range.clone()];
        let mut at = 0;
        while let Some(rest) = text.get(at..).filter(|rest| !rest.is_empty()) {
            let is_import = starts_with(rest, "@import");
            if rest.starts_with("/*") {
                at += rest.find("*/").map_or(rest.len(), |end| end + 2);
            } else if is_import || starts_with(rest, "url(") {
                at += if is_import { "@import".len() } else { "url(".len() };
                let rest = &text[at..];
                at += rest.len() - rest.trim_start().len();
                let rest = &text[at..];
                if let Some(quote) = quote(rest, escaped) {
                    at += quote.len();
                    let length = text[at..].find(quote).unwrap_or(text.len() - at);
                    self.link(range.start + at..range.start + at + length, escaped);
                    at += length + quote.len();
                } else if !is_import {
                    let length = rest.find(')').unwrap_or(rest.len());
                    let bare = rest[..length].trim_end().len();
                    self.link(range.start + at..range.start + at + bare, escaped);
                    at += length;
                }
            } else if let Some(quote) = quote(rest, escaped) {
                // A string that is no link, whatever is in it.
                at += quote.len();
                at += text[at..].find(quote).map_or(text.len() - at, |end| end + quote.len());
            } else {
                at += rest.chars().next().map_or(1, char::len_utf8);
            }
        }
    }

    fn link(&mut self, range: Range<usize>, escaped: bool) {
        let written = &self.text[range.clone()];
        let start = range.start + (written.len() - written.trim_start().len());
        let written = written.trim();
        let mut before = ' ';
        let end = written.find(|letter: char| {
            // The `#` of `&#233;` is of an escape.
            let ends = letter == '?' || letter == '#' && !(escaped && before == '&');
            before = letter;
            ends
        });
        let written = &written[..end.unwrap_or(written.len())];
        if !written.is_empty() {
            let address = if escaped { unescape(written) } else { written.into() };
            self.found
                .push(Link { range: start..start + written.len(), address: address.into_owned() });
        }
    }
}

fn starts_with(text: &str, start: &str) -> bool {
    text.get(..start.len()).is_some_and(|found| found.eq_ignore_ascii_case(start))
}

fn quote(text: &str, escaped: bool) -> Option<&'static str> {
    let quotes: &[&str] = &["\"", "'", "&quot;", "&#34;", "&apos;", "&#39;"];
    let quotes = if escaped { quotes } else { &quotes[..2] };
    quotes.iter().find(|quote| text.starts_with(**quote)).copied()
}

fn unescape(text: &str) -> Cow<'_, str> {
    if !text.contains('&') {
        return text.into();
    }
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        plain.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(';').unwrap_or(0);
        let letter = match rest.get(1..end.max(1)).unwrap_or_default() {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            name => name
                .strip_prefix('#')
                .and_then(|code| match code.strip_prefix(['x', 'X']) {
                    Some(code) => u32::from_str_radix(code, 16).ok(),
                    None => code.parse().ok(),
                })
                .and_then(char::from_u32),
        };
        plain.push(letter.unwrap_or('&'));
        rest = &rest[if letter.is_some() { end + 1 } else { 1 }..];
    }
    plain.push_str(rest);
    plain.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addresses(text: &str, language: Language) -> Vec<String> {
        links(text, language).into_iter().map(|link| link.address).collect()
    }

    #[test]
    fn the_links_of_a_page_are_found_wherever_they_are() {
        let page = r##"<?xml-stylesheet href="0.css" type="text/css"?>
            <head><link href='1.css'/><style>p{background:url(2.png)} @import "3.css";</style>
            <script>var a = '<img src="no.png"/>';</script></head>
            <!-- <img src="no.png"/> --><p data="no" style="background: url(&quot;4.png&quot;)">
            <a href="5.xhtml#nota">x</a><a href="#nota">x</a><img src = "a&amp;b&#233;.png"/>
            <image xlink:href="6.png"/><video poster="7.jpg"><source src=8.mp4></video>
            <object data="9.svg"/><img srcset="10.png 1x, 11.png 2x,12.png"/></p>"##;
        let expected = [
            "0.css",
            "1.css",
            "2.png",
            "3.css",
            "4.png",
            "5.xhtml",
            "a&bé.png",
            "6.png",
            "7.jpg",
            "8.mp4",
            "9.svg",
            "10.png",
            "11.png",
            "12.png",
        ];
        assert_eq!(addresses(page, Language::Markup), expected);
    }

    #[test]
    fn the_links_of_a_style_sheet_are_not_its_strings_or_comments() {
        let css = r#"/* url(no.png) */ @import '1.css'; @IMPORT url("2.css") print;
            @font-face { src: local("no"), url( 3.otf ) format("opentype"), url('4.svg#f'); }
            p::before { content: "url(no.png)" } q { background: url(data:image/png;base64,x) }"#;
        let expected = ["1.css", "2.css", "3.otf", "4.svg", "data:image/png;base64,x"];
        assert_eq!(addresses(css, Language::Css), expected);
        for broken in ["url(", "url('a", "@import", "@import url(", "/* a", "'"] {
            addresses(broken, Language::Css);
        }
    }

    #[test]
    fn only_the_address_of_a_link_changes() {
        let new = |address: &str| (address == "a b.xhtml").then(|| "c.xhtml".to_string());
        let page = "<a class='x'  href='a b.xhtml#n&amp;1' >é</a><a href=\"d\">";
        let expected = "<a class='x'  href='c.xhtml#n&amp;1' >é</a><a href=\"d\">";
        assert_eq!(redirect(page, Language::Markup, new).unwrap(), expected);
        assert_eq!(redirect("<a href='d'/>", Language::Markup, new), None);
    }

    #[test]
    fn what_looks_like_an_escape_and_is_none_stays() {
        assert_eq!(unescape("a&b&;&#x41;&#zz;&nada;&"), "a&b&;A&#zz;&nada;&");
    }
}
