//! A sheet written again, each rule in lines of its own or all in one.

use std::ops::Range;

use crate::style::mask;

enum Node {
    Comment(String),
    /// A declaration, or a rule that has none, without its `;`.
    Said(String, Option<String>),
    Block {
        head: Vec<String>,
        nodes: Vec<Node>,
    },
}

struct Reader<'a> {
    css: &'a str,
    masked: String,
    at: usize,
}

impl Reader<'_> {
    /// What is there up to the brace that closes it. `None` when the braces do
    /// not match, for there is no telling what was meant.
    fn nodes(&mut self, is_inside: bool) -> Option<Vec<Node>> {
        let mut nodes = Vec::new();
        loop {
            let rest = &self.css[self.at..];
            self.at += rest.len() - rest.trim_start().len();
            let rest = &self.css[self.at..];
            if rest.is_empty() {
                return (!is_inside).then_some(nodes);
            }
            if rest.starts_with("/*") {
                let end = rest.find("*/")? + 2;
                nodes.push(Node::Comment(rest[..end].to_string()));
                self.at += end;
                continue;
            }
            let start = self.at;
            let sign = self.masked[start..].find(['{', '}', ';']).map(|at| start + at);
            let end = sign.unwrap_or(self.css.len());
            self.at = (end + 1).min(self.css.len());
            match sign.map(|at| self.masked.as_bytes()[at]) {
                Some(b'{') => {
                    let head = self.selectors(start..end);
                    nodes.push(Node::Block { head, nodes: self.nodes(true)? });
                }
                Some(b'}') => {
                    nodes.extend(self.said(start..end));
                    return is_inside.then_some(nodes);
                }
                _ => nodes.extend(self.said(start..end)),
            }
        }
    }

    /// The text of a range with one blank for each of its blanks, but for the
    /// ones inside strings and comments.
    fn tidy(&self, range: Range<usize>) -> String {
        let mut text = String::new();
        let mut is_blank = false;
        for (at, letter) in self.css[range.clone()].char_indices() {
            // A comment is blank there, but not here.
            let is_free = self.masked.as_bytes()[range.start + at].is_ascii_whitespace();
            if letter.is_ascii_whitespace() && is_free && !in_comment(&self.css[range.clone()], at)
            {
                is_blank = true;
                continue;
            }
            if std::mem::take(&mut is_blank) && !text.is_empty() {
                text.push(' ');
            }
            text.push(letter);
        }
        text
    }

    fn selectors(&self, range: Range<usize>) -> Vec<String> {
        if self.css[range.clone()].trim_start().starts_with('@') {
            return vec![self.tidy(range)];
        }
        let mut start = range.start;
        let parts = self.masked[range].split(',').map(|part| {
            let own = start..start + part.len();
            start = own.end + 1;
            self.tidy(own)
        });
        parts.collect()
    }

    fn said(&self, range: Range<usize>) -> Option<Node> {
        let text = self.tidy(range.clone());
        if text.is_empty() {
            return None;
        }
        let colon = self.masked[range.clone()].find(':').filter(|_| !text.starts_with('@'));
        Some(match colon.map(|colon| range.start + colon) {
            Some(colon) => {
                Node::Said(self.tidy(range.start..colon), Some(self.tidy(colon + 1..range.end)))
            }
            None => Node::Said(text, None),
        })
    }
}

fn in_comment(text: &str, at: usize) -> bool {
    let open = text[..at].rfind("/*");
    open.is_some_and(|open| text[open + 2..].find("*/").is_none_or(|end| open + 2 + end + 2 > at))
}

/// Writes a sheet again, in as many lines as it takes or with each rule in one.
/// `None` when it has a mistake.
pub fn reformat(css: &str, is_one_line: bool) -> Option<String> {
    let mut reader = Reader { css, masked: mask(css), at: 0 };
    let nodes = reader.nodes(false)?;
    let mut text = String::new();
    for (place, node) in nodes.iter().enumerate() {
        if place > 0 {
            let before =
                matches!(nodes[place - 1], Node::Said(..)) && matches!(node, Node::Said(..));
            text.push_str(if before || is_one_line { "\n" } else { "\n\n" });
        }
        if is_one_line { write_line(node, &mut text) } else { write_lines(node, "", &mut text) }
    }
    if !text.is_empty() {
        text.push('\n');
    }
    Some(text)
}

fn write_lines(node: &Node, indent: &str, text: &mut String) {
    match node {
        Node::Comment(comment) => text.push_str(&format!("{indent}{comment}")),
        Node::Said(name, Some(value)) => text.push_str(&format!("{indent}{name}: {value};")),
        Node::Said(said, None) => text.push_str(&format!("{indent}{said};")),
        Node::Block { head, nodes } => {
            text.push_str(&format!("{indent}{} {{\n", head.join(", ")));
            for node in nodes {
                write_lines(node, &format!("{indent}  "), text);
                text.push('\n');
            }
            text.push_str(&format!("{indent}}}"));
        }
    }
}

fn write_line(node: &Node, text: &mut String) {
    match node {
        Node::Comment(comment) => text.push_str(comment),
        Node::Said(name, Some(value)) => text.push_str(&format!("{name}:{value};")),
        Node::Said(said, None) => text.push_str(&format!("{said};")),
        Node::Block { head, nodes } => {
            text.push_str(&format!("{}{{", head.join(", ")));
            for node in nodes {
                write_line(node, text);
            }
            text.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSS: &str = "@charset \"utf-8\";@import  url(a.css);\n/* os  lances */\n\
        h1, h2>a{color:red;background:url(\"a;b  c.png\")  no-repeat}\n\
        @media print{p{margin:0;/* sem */text-indent:0}}  .peão::after{content:\"}  ;\"}";

    #[test]
    fn a_rule_takes_a_line_for_each_declaration() {
        let expected = "@charset \"utf-8\";\n@import url(a.css);\n\n/* os  lances */\n\n\
            h1, h2>a {\n  color: red;\n  background: url(\"a;b  c.png\") no-repeat;\n}\n\n\
            @media print {\n  p {\n    margin: 0;\n    /* sem */\n    text-indent: 0;\n  }\n}\n\n\
            .peão::after {\n  content: \"}  ;\";\n}\n";
        assert_eq!(reformat(CSS, false).unwrap(), expected);
        assert_eq!(reformat(expected, false).unwrap(), expected);
    }

    #[test]
    fn a_rule_takes_one_line() {
        let expected = "@charset \"utf-8\";\n@import url(a.css);\n/* os  lances */\n\
            h1, h2>a{color:red;background:url(\"a;b  c.png\") no-repeat;}\n\
            @media print{p{margin:0;/* sem */text-indent:0;}}\n\
            .peão::after{content:\"}  ;\";}\n";
        assert_eq!(reformat(CSS, true).unwrap(), expected);
        // And back.
        assert_eq!(reformat(expected, false), reformat(CSS, false));
    }

    #[test]
    fn a_sheet_with_a_mistake_is_left_alone() {
        for css in ["p{color:red", "p{}}", "p{} /* sem fim", "p{color:red;{}"] {
            assert_eq!(reformat(css, false), None, "{css}");
        }
        assert_eq!(reformat("", true).unwrap(), "");
        assert_eq!(reformat("p { }", true).unwrap(), "p{}\n");
        let nested = "p{a:hover{color:red}margin:0}";
        assert_eq!(reformat(nested, true).unwrap(), "p{a:hover{color:red;}margin:0;}\n");
    }
}
