//! The declarations of a style, in an attribute or in a rule of a sheet, and
//! where a sheet says how an element looks.

use std::ops::Range;

/// A declaration and its two parts, without the blanks around them.
struct Declaration {
    whole: Range<usize>,
    name: Range<usize>,
    value: Range<usize>,
}

/// `css` with what is only text to it out of sight, each byte in its place: the
/// comments blank, and the strings and what is in parentheses filled.
fn mask(css: &str) -> String {
    let mut masked = String::with_capacity(css.len());
    let hide = |text: &str, sign: &str, masked: &mut String| {
        masked.push_str(&sign.repeat(text.len()));
    };
    let mut rest = css;
    while let Some(first) = rest.chars().next() {
        let length = if let Some(comment) = rest.strip_prefix("/*") {
            let length = comment.find("*/").map_or(rest.len(), |end| end + 4);
            hide(&rest[..length], " ", &mut masked);
            length
        } else if matches!(first, '"' | '\'') {
            let mut escaped = false;
            let end = rest[1..].find(|letter: char| {
                let ends = !escaped && (letter == first || letter == '\n');
                escaped = !escaped && letter == '\\';
                ends
            });
            let length = end.map_or(rest.len(), |end| end + 2);
            hide(&rest[..length], "_", &mut masked);
            length
        } else if first == '(' {
            // One that is never closed hides nothing.
            let end = rest.find([')', '{', '}']).filter(|end| rest[*end..].starts_with(')'));
            let length = end.map_or(1, |end| end + 1);
            hide(&rest[..length], "_", &mut masked);
            length
        } else {
            masked.push(first);
            first.len_utf8()
        };
        rest = &rest[length..];
    }
    masked
}

fn trim(text: &str, range: Range<usize>) -> Range<usize> {
    let inside = &text[range.clone()];
    let start = range.start + inside.len() - inside.trim_start().len();
    start..start + inside.trim().len()
}

fn declarations(body: &str) -> Vec<Declaration> {
    let masked = mask(body);
    let mut found = Vec::new();
    let mut at = 0;
    for part in masked.split_inclusive(';') {
        let end = at + part.len();
        let whole = trim(&masked, at..end);
        let said = trim(&masked, at..end - usize::from(part.ends_with(';')));
        at = end;
        if let Some(colon) = masked[said.clone()].find(':') {
            let name = trim(&masked, said.start..said.start + colon);
            let value = trim(&masked, said.start + colon + 1..said.end);
            found.push(Declaration { whole, name, value });
        }
    }
    found
}

/// The declarations with this one among them, or without it when they had it
/// already. The others stay as they are written.
pub(crate) fn turn(body: &str, name: &str, value: &str) -> String {
    let all = declarations(body);
    let own = || all.iter().filter(|it| body[it.name.clone()].eq_ignore_ascii_case(name));
    let Some(last) = own().next_back() else {
        let new = format!("{name}: {value};");
        return match all.last() {
            Some(last) => {
                let (before, after) = body.split_at(last.whole.end);
                let joint = if before.ends_with(';') { "" } else { ";" };
                let start = body[..last.whole.start].trim_end().len();
                let blank = match &body[start..last.whole.start] {
                    "" => " ",
                    blank => blank,
                };
                format!("{before}{joint}{blank}{new}{after}")
            }
            None if body.contains('\n') => format!("{}\n    {new}\n", body.trim_end()),
            None => format!("{} {new} ", body.trim_end()),
        };
    };
    let mut new = body.to_string();
    if body[last.value.clone()].eq_ignore_ascii_case(value) {
        for Declaration { whole, .. } in own().collect::<Vec<_>>().into_iter().rev() {
            let start = new[..whole.start].trim_end().len();
            new.replace_range(start..whole.end, "");
        }
    } else {
        // The last is the one that counts.
        new.replace_range(last.value.clone(), value);
    }
    new
}

/// What is between the braces of the rule at `at`, or of the one that begins in
/// the line of `at` or right under it.
pub(crate) fn rule(css: &str, at: usize) -> Option<Range<usize>> {
    let masked = mask(css);
    let open = masked[..at].rfind(['{', '}']).filter(|open| masked[*open..].starts_with('{'));
    let start = open.or_else(|| {
        let line = masked[..at].rfind('\n').map_or(0, |end| end + 1);
        let end = masked[at..].find('\n').map_or(masked.len(), |end| at + end);
        masked[line..end].find('{').map(|brace| line + brace).or_else(|| {
            let is_named = !masked[line..end].trim().is_empty();
            let next = masked[end..].trim_start();
            (is_named && next.starts_with('{')).then(|| masked.len() - next.len())
        })
    })?;
    let end = start + 1 + masked[start + 1..].find(['{', '}'])?;
    masked[end..].starts_with('}').then_some(start + 1..end)
}

/// Each selector of a sheet, and where it begins.
fn selectors(css: &str) -> Vec<(usize, String)> {
    let masked = mask(css);
    let mut found = Vec::new();
    let mut start = 0;
    for (at, sign) in masked.match_indices(['{', '}', ';']) {
        let whole = &masked[start..at];
        if sign == "{" && !whole.trim_start().starts_with('@') {
            let mut place = start;
            for one in whole.split(',') {
                let own = trim(&masked, place..place + one.len());
                found.push((own.start, masked[own].to_string()));
                place += one.len() + 1;
            }
        }
        start = at + 1;
    }
    found
}

/// The name and the classes of a selector of one element, if it says no more.
fn parts(selector: &str) -> Option<(&str, Vec<&str>)> {
    let is_more = |letter: char| letter.is_whitespace() || ">+~#:[*_(".contains(letter);
    let mut parts = selector.split('.');
    let name = parts.next()?;
    let has_more = selector.replace('_', "").contains(is_more);
    (!has_more).then(|| (name, parts.collect()))
}

/// Where a sheet says how an element looks, or the ones of a class when one is
/// given: the first rule that is of nothing else, or else, if `is_loose`, the
/// first that is of more.
pub fn definition(css: &str, element: &str, class: &str, is_loose: bool) -> Option<usize> {
    let is_own = |selector: &str| match parts(selector) {
        Some((name, classes)) if class.is_empty() => name == element && classes.is_empty(),
        Some((name, classes)) => classes == [class] && (name.is_empty() || name == element),
        None => false,
    };
    let has = |selector: &str| {
        let mut ones = selector.split([' ', '>', '+', '~', '\n', '\t']);
        ones.any(|one| {
            let one = one.split([':', '[', '#']).next().unwrap_or_default();
            let (name, classes) = one.split_once('.').unwrap_or((one, ""));
            if class.is_empty() {
                return name == element;
            }
            (name.is_empty() || name == element) && classes.split('.').any(|it| it == class)
        })
    };
    let all = selectors(css);
    let found = all.iter().find(|(_, selector)| is_own(selector));
    found.or_else(|| all.iter().find(|(_, it)| is_loose && has(it))).map(|(at, _)| *at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_declaration_comes_changes_and_goes() {
        for (body, expected) in [
            ("", " text-align: left; "),
            ("\n", "\n    text-align: left;\n"),
            ("color: red", "color: red; text-align: left;"),
            ("a: b; text-align:center;c: d", "a: b; text-align:left;c: d"),
            ("a: b; TEXT-ALIGN: Left; c: d;", "a: b; c: d;"),
            ("text-align: left", ""),
            // The last of two is the one that counts.
            ("text-align: left; text-align: right", "text-align: left; text-align: left"),
            (
                "\n  a: b;\n  /* text-align: left; */\n",
                "\n  a: b;\n  text-align: left;\n  /* text-align: left; */\n",
            ),
            (
                "\n  a: url(x;text-align: left);\n",
                "\n  a: url(x;text-align: left);\n  text-align: left;\n",
            ),
            ("a: \"é;\"", "a: \"é;\"; text-align: left;"),
        ] {
            assert_eq!(turn(body, "text-align", "left"), expected, "{body}");
        }
    }

    #[test]
    fn the_rule_is_the_one_around_or_the_one_that_begins_here() {
        let css = "p { a: b }\n.x\n{\n c: d; /* } */\n}\n@media x { h1 { e: f } }\n\nq";
        let read = |needle: &str| rule(css, css.find(needle).unwrap()).map(|it| &css[it]);
        assert_eq!(read("p {"), Some(" a: b "));
        assert_eq!(read("b }"), Some(" a: b "));
        assert_eq!(read(".x"), Some("\n c: d; /* } */\n"));
        assert_eq!(read("*/"), Some("\n c: d; /* } */\n"));
        assert_eq!(read("e: f"), Some(" e: f "));
        // Inside no rule: around it there are others.
        assert_eq!(read("@media"), None);
        assert_eq!(read("q"), None);
        assert_eq!(rule("p { a: b", 4), None);
    }

    #[test]
    fn the_definition_is_of_the_element_and_its_class() {
        let css = "@import 'p.css';\n/* p {} */ @media x { h1, p { a: b } }\n\
            p.nota { c: d } .solta, q { }\ndiv.caixa > p.perto:first-child { } i.a.b {}";
        let find = |element, class, is_loose| {
            definition(css, element, class, is_loose).map(|at| &css[at..at + 4])
        };
        assert_eq!(find("p", "", false), Some("p { "));
        assert_eq!(find("p", "nota", false), Some("p.no"));
        assert_eq!(find("h1", "nota", true), None);
        assert_eq!(find("h1", "solta", false), Some(".sol"));
        assert_eq!(find("q", "", false), Some("q { "));
        assert_eq!(find("p", "perto", false), None);
        assert_eq!(find("p", "perto", true), Some("div."));
        assert_eq!(find("i", "b", true), Some("i.a."));
        assert_eq!(find("h9", "", true), None);
    }
}
