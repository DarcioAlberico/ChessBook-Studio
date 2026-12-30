//! Which elements of a page a selector of a style sheet is of.

use crate::tree::Tree;

/// What only the reader knows, such as where the mouse is.
const UNKNOWN: [&str; 16] = [
    "active",
    "any-link",
    "checked",
    "disabled",
    "enabled",
    "focus",
    "focus-visible",
    "focus-within",
    "hover",
    "link",
    "optional",
    "required",
    "target",
    "visited",
    "lang",
    "has",
];

/// The parts of an element that may be named as if they were states of it.
const OLD_PARTS: [&str; 4] = ["before", "after", "first-line", "first-letter"];

/// The elements of a page, with what a selector may ask of each.
pub(crate) struct Page<'a>(Vec<Node<'a>>);

struct Node<'a> {
    name: &'a str,
    id: String,
    classes: Vec<String>,
    /// Without the prefixes of their names.
    attributes: Vec<(&'a str, String)>,
    parent: Option<usize>,
    /// The one before it in the same parent.
    before: Option<usize>,
    /// Its place among those, from the start and from the end, counted from one.
    places: [i64; 2],
    /// The same among the ones of its name.
    own_places: [i64; 2],
    is_empty: bool,
}

/// `ns:name` and `name` are the same here.
fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

impl<'a> Page<'a> {
    pub fn new(tree: &Tree<'a>) -> Page<'a> {
        let mut nodes: Vec<Node> = Vec::with_capacity(tree.elements.len());
        // The last child of each so far; the first is of the page itself.
        let mut last = vec![None; tree.elements.len() + 1];
        for (place, element) in tree.elements.iter().enumerate() {
            let attributes: Vec<_> =
                tree.attributes(element).map(|(name, value)| (local(name), value)).collect();
            let value = |key| attributes.iter().find(|(name, _)| *name == key).map(|(_, it)| it);
            let family = element.parent.map_or(0, |parent| parent + 1);
            nodes.push(Node {
                name: element.name,
                id: value("id").cloned().unwrap_or_default(),
                classes: value("class")
                    .map(|it| it.split_whitespace().map(str::to_string).collect())
                    .unwrap_or_default(),
                attributes,
                parent: element.parent,
                before: last[family].replace(place),
                places: [1, 1],
                own_places: [1, 1],
                is_empty: element.inner.is_empty(),
            });
        }
        let mut page = Page(nodes);
        for end in last.into_iter().flatten() {
            page.number(end);
        }
        page
    }

    /// Tells the ones of a parent their places, given the last.
    fn number(&mut self, last: usize) {
        let mut family: Vec<usize> =
            std::iter::successors(Some(last), |place| self.0[*place].before).collect();
        for side in [1, 0] {
            let mut own = std::collections::HashMap::new();
            for (index, place) in family.iter().enumerate() {
                let node = &mut self.0[*place];
                let count = own.entry(node.name).or_insert(0);
                *count += 1;
                node.places[side] = index as i64 + 1;
                node.own_places[side] = *count;
            }
            family.reverse();
        }
    }

    /// Whether some element is one of a selector's.
    pub fn has(&self, selector: &Selector) -> bool {
        (0..self.0.len()).any(|place| selector.is_of(self, place, false))
    }
}

/// How an element is to be from the next one named.
#[derive(Clone, Copy)]
enum Joint {
    Inside,
    Child,
    After,
    Later,
}

enum Test {
    Name(String),
    Id(String),
    Class(String),
    Attribute { name: String, sign: char, value: String, ignores_case: bool },
    Place { step: i64, first: i64, from_end: bool, is_own: bool },
    Root,
    Empty,
    Is(Vec<Selector>),
    Not(Vec<Selector>),
    Unknown,
}

/// The elements it names, from the outermost on, and how each is from the one
/// before it.
pub(crate) struct Selector(Vec<(Joint, Vec<Test>)>);

impl Selector {
    /// Reads one, or gives `None` when it says something that is not known.
    pub fn read(text: &str) -> Option<Selector> {
        let mut reader = Reader(text.trim());
        let selector = reader.selector()?;
        reader.0.is_empty().then_some(selector)
    }

    /// Whether an element is one of its, or for what cannot be known may be. If
    /// `certain`, only when it is.
    fn is_of(&self, page: &Page, place: usize, certain: bool) -> bool {
        !self.0.is_empty() && self.fits(page, place, self.0.len() - 1, certain)
    }

    fn fits(&self, page: &Page, place: usize, at: usize, certain: bool) -> bool {
        let (joint, tests) = &self.0[at];
        if !tests.iter().all(|test| test.is_of(page, place, certain)) {
            return false;
        }
        if at == 0 {
            return true;
        }
        let fits = |place: usize| self.fits(page, place, at - 1, certain);
        let parent = |place: &usize| page.0[*place].parent;
        let before = |place: &usize| page.0[*place].before;
        match joint {
            Joint::Child => parent(&place).is_some_and(fits),
            Joint::After => before(&place).is_some_and(fits),
            Joint::Inside => std::iter::successors(parent(&place), parent).any(fits),
            Joint::Later => std::iter::successors(before(&place), before).any(fits),
        }
    }
}

impl Test {
    fn is_of(&self, page: &Page, place: usize, certain: bool) -> bool {
        let node = &page.0[place];
        match self {
            Test::Name(name) => name == "*" || node.name.eq_ignore_ascii_case(name),
            Test::Id(id) => node.id == *id,
            Test::Class(class) => node.classes.contains(class),
            Test::Attribute { name, sign, value, ignores_case } => {
                let is_it = |present: &str| {
                    let small = |text: &str| {
                        if *ignores_case { text.to_lowercase() } else { text.to_string() }
                    };
                    let (present, value) = (small(present), small(value));
                    match sign {
                        '=' => present == value,
                        '~' => present.split_whitespace().any(|word| word == value),
                        '|' => {
                            let rest = present.strip_prefix(&value);
                            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
                        }
                        '^' => !value.is_empty() && present.starts_with(&value),
                        '$' => !value.is_empty() && present.ends_with(&value),
                        '*' => !value.is_empty() && present.contains(&value),
                        _ => true,
                    }
                };
                let mut own = node.attributes.iter().filter(|(own, _)| own == name);
                own.any(|(_, present)| is_it(present))
            }
            Test::Place { step, first, from_end, is_own } => {
                let places = if *is_own { node.own_places } else { node.places };
                let far = places[usize::from(*from_end)] - first;
                if *step == 0 { far == 0 } else { far % step == 0 && far / step >= 0 }
            }
            Test::Root => node.parent.is_none(),
            Test::Empty => node.is_empty,
            Test::Is(ones) => ones.iter().any(|one| one.is_of(page, place, certain)),
            Test::Not(ones) => !ones.iter().any(|one| one.is_of(page, place, !certain)),
            Test::Unknown => !certain,
        }
    }
}

struct Reader<'a>(&'a str);

impl<'a> Reader<'a> {
    fn take(&mut self, sign: char) -> bool {
        let rest = self.0.strip_prefix(sign);
        self.0 = rest.unwrap_or(self.0);
        rest.is_some()
    }

    fn skip_space(&mut self) -> bool {
        let rest = self.0.trim_start();
        let is_there = rest.len() < self.0.len();
        self.0 = rest;
        is_there
    }

    fn name(&mut self) -> Option<String> {
        let mut name = String::new();
        while let Some(letter) = self.0.chars().next() {
            if letter == '\\' {
                name.push(self.escaped()?);
            } else if letter.is_alphanumeric() || matches!(letter, '-' | '_') || !letter.is_ascii()
            {
                name.push(letter);
                self.0 = &self.0[letter.len_utf8()..];
            } else {
                break;
            }
        }
        (!name.is_empty()).then_some(name)
    }

    /// `\.` or `\2e `.
    fn escaped(&mut self) -> Option<char> {
        let rest = &self.0[1..];
        let digits = rest.bytes().take(6).take_while(u8::is_ascii_hexdigit).count();
        if digits == 0 {
            let letter = rest.chars().next()?;
            self.0 = &rest[letter.len_utf8()..];
            return Some(letter);
        }
        let letter = char::from_u32(u32::from_str_radix(&rest[..digits], 16).ok()?)?;
        let rest = &rest[digits..];
        self.0 = rest.strip_prefix(char::is_whitespace).unwrap_or(rest);
        Some(letter)
    }

    fn value(&mut self) -> Option<String> {
        let Some(quote) = self.0.chars().next().filter(|it| matches!(it, '"' | '\'')) else {
            return self.name();
        };
        self.0 = &self.0[1..];
        let mut value = String::new();
        loop {
            let letter = self.0.chars().next()?;
            if letter == '\\' {
                value.push(self.escaped()?);
                continue;
            }
            self.0 = &self.0[letter.len_utf8()..];
            if letter == quote {
                return Some(value);
            }
            value.push(letter);
        }
    }

    fn selector(&mut self) -> Option<Selector> {
        let mut all = vec![(Joint::Inside, self.tests()?)];
        loop {
            let has_space = self.skip_space();
            let joint = match self.0.chars().next() {
                None | Some(',' | ')') => return Some(Selector(all)),
                Some('>') => Joint::Child,
                Some('+') => Joint::After,
                Some('~') => Joint::Later,
                Some(_) if has_space => Joint::Inside,
                Some(_) => return None,
            };
            if !matches!(joint, Joint::Inside) {
                self.0 = &self.0[1..];
                self.skip_space();
            }
            all.push((joint, self.tests()?));
        }
    }

    /// What is asked of one element.
    fn tests(&mut self) -> Option<Vec<Test>> {
        let mut tests = Vec::new();
        loop {
            let first = self.0.chars().next();
            match first {
                Some('*') => {
                    self.take('*');
                    if !self.take('|') {
                        tests.push(Test::Name("*".into()));
                    }
                }
                Some('#') => {
                    self.take('#');
                    tests.push(Test::Id(self.name()?));
                }
                Some('.') => {
                    self.take('.');
                    tests.push(Test::Class(self.name()?));
                }
                Some('[') => {
                    self.take('[');
                    tests.push(self.attribute()?);
                }
                Some(':') => {
                    self.take(':');
                    tests.push(self.state()?);
                }
                // A name comes first, but for its prefix.
                _ => match self.name() {
                    Some(_) if self.take('|') => {}
                    Some(name) => tests.push(Test::Name(name)),
                    None => return (!tests.is_empty()).then_some(tests),
                },
            }
        }
    }

    fn attribute(&mut self) -> Option<Test> {
        self.skip_space();
        if self.take('*') && !self.take('|') {
            return None;
        }
        let mut name = self.name()?;
        if self.0.starts_with('|') && !self.0.starts_with("|=") {
            self.take('|');
            name = self.name()?;
        }
        let name = local(&name).to_string();
        self.skip_space();
        let (mut sign, mut value, mut ignores_case) = (' ', String::new(), false);
        if !self.0.starts_with(']') {
            sign = self.0.chars().next().filter(|sign| "=~|^$*".contains(*sign))?;
            self.take(sign);
            if sign != '=' && !self.take('=') {
                return None;
            }
            self.skip_space();
            value = self.value()?;
            self.skip_space();
            ignores_case = self.take('i') || self.take('I');
            self.skip_space();
        }
        self.take(']').then_some(Test::Attribute { name, sign, value, ignores_case })
    }

    /// What comes after a `:`.
    fn state(&mut self) -> Option<Test> {
        let is_part = self.take(':');
        let name = self.name()?.to_lowercase();
        if matches!(name.as_str(), "not" | "is" | "where" | "matches") && self.take('(') {
            let mut ones = Vec::new();
            loop {
                self.skip_space();
                ones.push(self.selector()?);
                if self.take(')') {
                    break;
                }
                self.take(',').then_some(())?;
            }
            return Some(if name == "not" { Test::Not(ones) } else { Test::Is(ones) });
        }
        let said = if self.take('(') { Some(self.parenthesis()?) } else { None };
        // The part is there if the element is.
        if is_part || OLD_PARTS.contains(&name.as_str()) {
            return Some(Test::Name("*".into()));
        }
        let place =
            |(step, first), from_end, is_own| Some(Test::Place { step, first, from_end, is_own });
        match (name.as_str(), said) {
            ("root", None) => Some(Test::Root),
            ("empty", None) => Some(Test::Empty),
            ("first-child", None) => place((0, 1), false, false),
            ("last-child", None) => place((0, 1), true, false),
            ("first-of-type", None) => place((0, 1), false, true),
            ("last-of-type", None) => place((0, 1), true, true),
            ("only-child" | "only-of-type", None) => {
                let is_own = name.ends_with("type");
                let sides = [false, true].map(|from_end| place((0, 1), from_end, is_own));
                Some(Test::Is(vec![Selector(vec![(
                    Joint::Inside,
                    sides.into_iter().flatten().collect(),
                )])]))
            }
            ("nth-child", Some(said)) => place(steps(said)?, false, false),
            ("nth-last-child", Some(said)) => place(steps(said)?, true, false),
            ("nth-of-type", Some(said)) => place(steps(said)?, false, true),
            ("nth-last-of-type", Some(said)) => place(steps(said)?, true, true),
            (name, _) if UNKNOWN.contains(&name) => Some(Test::Unknown),
            _ => None,
        }
    }

    /// What there is up to the parenthesis that closes.
    fn parenthesis(&mut self) -> Option<&'a str> {
        let mut depth = 1;
        let end = self.0.find(|letter| {
            depth += i32::from(letter == '(') - i32::from(letter == ')');
            depth == 0
        })?;
        let said = &self.0[..end];
        self.0 = &self.0[end + 1..];
        Some(said)
    }
}

/// `2n+1`, `odd` or `3`.
fn steps(said: &str) -> Option<(i64, i64)> {
    let said: String = said.to_lowercase().split_whitespace().collect();
    match said.as_str() {
        "odd" => return Some((2, 1)),
        "even" => return Some((2, 0)),
        _ => {}
    }
    let Some((step, first)) = said.split_once('n') else {
        return Some((0, said.parse().ok()?));
    };
    let step = match step {
        "" | "+" => 1,
        "-" => -1,
        step => step.parse().ok()?,
    };
    Some((step, if first.is_empty() { 0 } else { first.parse().ok()? }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "<html><head><title/></head><body class='livro'>\
        <h1 id='a.b' epub:type='title chapter'>x</h1><p class='um dois'>x</p>\
        <p lang='pt-BR'><b/>y<i>z</i></p><div><img src='F/a.PNG'/></div></body></html>";

    /// Whether it is of some element, unless it cannot be read.
    fn has(selector: &str) -> Option<bool> {
        Some(Page::new(&Tree::new(PAGE)).has(&Selector::read(selector)?))
    }

    #[test]
    fn a_selector_is_of_what_it_says() {
        for selector in [
            "p",
            "*",
            "P.um",
            ".um.dois",
            "#a\\.b",
            "#a\\2e b",
            "body > p + p",
            "h1 ~ div img",
            "html img",
            "[lang]",
            "p[lang|=pt]",
            "[epub|type~=\"chapter\"]",
            "img[src$='.png' i]",
            "img[src^=F]",
            "[src*='/a']",
            "p:nth-child(3)",
            "p:nth-of-type(2n)",
            "p:nth-child( odd )",
            "p:nth-last-child(-n+3)",
            "div:last-child",
            "img:only-child",
            "b:empty",
            "html:root",
            "p:not(.um)",
            ":is(h2, h1):first-child",
            "p:hover",
            "p:not(:hover)",
            "p::first-line",
            "h1:before",
            "p:lang(pt)",
            "xhtml|p",
            "*|p",
        ] {
            assert_eq!(has(selector), Some(true), "{selector}");
        }
    }

    #[test]
    fn a_selector_is_of_nothing_else() {
        for selector in [
            "h2",
            ".tres",
            "p.livro",
            "b > i",
            "p + h1",
            "div > p",
            "[lang=pt]",
            "img[src$='.png']",
            "p:first-child",
            "p:nth-child(4n+4)",
            "p:only-of-type",
            "body:root",
            "p:not(p)",
            "h2:hover",
            "p:not(.um, [lang])",
        ] {
            assert_eq!(has(selector), Some(false), "{selector}");
        }
    }

    #[test]
    fn what_is_not_known_is_not_guessed() {
        for selector in ["", "p:novo", "p >", "p[", "p:nth-child(x)", "&gt; b", "p:not(", "p!", "."]
        {
            assert_eq!(has(selector), None, "{selector}");
        }
    }
}
