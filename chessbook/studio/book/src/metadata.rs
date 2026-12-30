//! What the package document says of the book itself, such as its title and who
//! wrote it.

use std::collections::HashSet;
use std::ops::Range;

use crate::escape::escape;
use crate::links::splice;
use crate::tree::{Change, Element, Tree, free_id};
use crate::{Book, Refusal};

const DC: &str = "http://purl.org/dc/elements/1.1/";
const OPF: &str = "http://www.idpf.org/2007/opf";

/// How an entry is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// `<dc:title>Finais</dc:title>`
    Element,
    /// `<meta property="dcterms:modified">2026</meta>`
    Property,
    /// `<meta name="calibre:series" content="Finais"/>`
    Name,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub form: Form,
    pub name: String,
    pub value: String,
    pub details: Vec<Detail>,
    /// Whether it is the identifier of the book, which has to have one.
    pub is_identifier: bool,
    /// Which of the entries it was when they were read.
    origin: Option<usize>,
}

/// What is said of an entry, by an attribute or in an EPUB 3 by an element that
/// refines it. A `scheme` or an `altlang` speaks of the detail before it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    pub name: String,
    pub value: String,
    /// The other attributes of the element, as they are written.
    rest: String,
}

impl Detail {
    pub fn new(name: &str, value: &str) -> Detail {
        Detail { name: name.into(), value: value.into(), rest: String::new() }
    }
}

impl Entry {
    pub fn new(form: Form, name: &str, value: &str, details: Vec<Detail>) -> Entry {
        let (name, value) = (name.into(), value.into());
        Entry { form, name, value, details, is_identifier: false, origin: None }
    }

    fn id(&self) -> Option<&str> {
        self.details.iter().find(|it| it.name == "id").map(|it| it.value.as_str())
    }
}

/// Where in the source an entry is: the element, and the ones that refine it.
struct Place {
    main: Range<usize>,
    refining: Vec<Range<usize>>,
}

impl Book {
    /// The metadata as they are written.
    pub fn metadata_source(&self) -> String {
        let source = self.opf_text();
        let whole = Tree::xml(&source).find("metadata").map(|metadata| metadata.whole.clone());
        whole.map_or(String::new(), |whole| source[whole].to_string())
    }

    pub fn metadata(&self) -> Result<Vec<Entry>, Refusal> {
        self.check_package()?;
        let source = self.opf_text();
        Ok(read(&Tree::xml(&source)).into_iter().map(|(entry, _)| entry).collect())
    }

    /// Has the package document say this of the book. What it said and is not
    /// different stays as it is written.
    pub fn set_metadata(&mut self, entries: &[Entry]) -> Result<(), Refusal> {
        self.check_package()?;
        let source = self.opf_text();
        let new = write(&source, entries, self.package.is_epub3())
            .ok_or_else(|| Refusal::Package("no <metadata>".into()))?;
        if new != source {
            self.write_opf(new);
            self.touch();
        }
        Ok(())
    }
}

/// The elements that say something, without the ones made of others.
fn sayings<'a, 't>(tree: &'t Tree<'a>) -> Vec<&'t Element<'a>> {
    let Some(metadata) = tree.find("metadata") else { return Vec::new() };
    let is_group = |element: &Element| tree.inside(element).next().is_some();
    tree.inside(metadata).filter(|element| !is_group(element)).collect()
}

fn read(tree: &Tree) -> Vec<(Entry, Place)> {
    let named = tree.find("package").and_then(|package| tree.value(package, "unique-identifier"));
    let (refining, main): (Vec<_>, Vec<_>) = sayings(tree)
        .into_iter()
        .partition(|element| element.name == "meta" && tree.value(element, "refines").is_some());
    let mut entries: Vec<(Entry, Place)> = Vec::new();
    for element in main {
        let value = |key| tree.value(element, key);
        let text = || tree.content(element.inner.clone()).trim().to_string();
        let (form, name, value, used): (_, _, _, &[&str]) = if element.name != "meta" {
            if element.name == "link" {
                continue;
            }
            (Form::Element, format!("{}{}", element.prefix, element.name), text(), &[])
        } else if let Some(property) = value("property") {
            (Form::Property, property, text(), &["property"])
        } else if let Some(name) = value("name") {
            (Form::Name, name, value("content").unwrap_or_default(), &["name", "content"])
        } else {
            continue;
        };
        let details = tree
            .attributes(element)
            .filter(|(name, _)| !used.contains(name) && !name.starts_with("xmlns"))
            .map(|(name, value)| Detail::new(name, &value));
        let mut entry = Entry::new(form, &name, &value, details.collect());
        entry.is_identifier =
            element.name == "identifier" && named.is_some() && { entry.id() == named.as_deref() };
        entry.origin = Some(entries.len());
        entries.push((entry, Place { main: element.whole.clone(), refining: Vec::new() }));
    }
    for element in refining {
        let refined = tree.value(element, "refines").unwrap_or_default();
        let is_it = |(entry, _): &&mut (Entry, Place)| entry.id() == refined.strip_prefix('#');
        let Some((entry, place)) = entries.iter_mut().find(is_it) else { continue };
        let value = tree.content(element.inner.clone()).trim().to_string();
        let mut detail = Detail::new(&tree.value(element, "property").unwrap_or_default(), &value);
        let mut more = Vec::new();
        for (name, value) in tree.attributes(element) {
            match name {
                "refines" | "property" => {}
                "scheme" => more.push(Detail::new("scheme", &value)),
                "xml:lang" => more.push(Detail::new("altlang", &value)),
                _ => detail.rest.push_str(&format!(" {name}=\"{}\"", escape(&value))),
            }
        }
        entry.details.push(detail);
        entry.details.append(&mut more);
        place.refining.push(element.whole.clone());
    }
    entries
}

/// Writes entries anew, in the way of a package document.
struct Writer<'a> {
    tree: &'a Tree<'a>,
    is_epub3: bool,
    taken: HashSet<String>,
}

impl Writer<'_> {
    /// The elements of an entry, with `space` between them.
    fn write(&mut self, entry: &Entry, old: Option<&Place>, space: &str) -> String {
        let Entry { form, name, details, .. } = entry;
        let mut attributes = String::new();
        let mut refining: Vec<(&Detail, String)> = Vec::new();
        for detail in details.iter().filter(|detail| !detail.value.trim().is_empty()) {
            let value = escape(&detail.value);
            let name = detail.name.as_str();
            let written = match name {
                "" => continue,
                "altlang" => format!(" xml:lang=\"{value}\""),
                _ => format!(" {name}=\"{value}\""),
            };
            let is_attribute = !self.is_epub3
                || *form == Form::Name
                || matches!(name, "id" | "dir" | "lang" | "xml:lang" | "refines")
                || name.starts_with("opf:")
                || name.starts_with("xsi:");
            match refining.last_mut() {
                Some((_, more)) if matches!(name, "scheme" | "altlang") => more.push_str(&written),
                None if is_attribute || matches!(name, "scheme" | "altlang") => {
                    attributes.push_str(&written);
                }
                _ if is_attribute => attributes.push_str(&written),
                _ => refining.push((detail, String::new())),
            }
        }
        let id = entry.id().filter(|id| !id.trim().is_empty()).map(str::to_string);
        let id = id.unwrap_or_else(|| {
            let bare = name.rsplit(':').next().unwrap_or(name);
            let id = free_id(bare, &mut self.taken);
            if !refining.is_empty() || entry.is_identifier {
                attributes.push_str(&format!(" id=\"{id}\""));
            }
            id
        });
        // What its prefixes stand for, when only it says so.
        let mut declared = String::new();
        if let Some(old) = old {
            let tag = &self.tree.text[old.main.clone()];
            for (name, value) in crate::markup::attributes(tag) {
                // Of the first tag, which is all there is before its text.
                if name.starts_with("xmlns") && value.end <= tag.find('>').unwrap_or(0) {
                    declared.push_str(&format!(" {name}=\"{}\"", &tag[value]));
                }
            }
        }
        for (prefix, uri) in [("dc", DC), ("opf", OPF)] {
            let key = format!("xmlns:{prefix}");
            let mut above =
                self.tree.elements.iter().filter(|element| {
                    matches!(element.name, "package" | "metadata" | "dc-metadata")
                });
            let is_used = prefix == "dc" && name.starts_with("dc:")
                || prefix == "opf" && attributes.contains(" opf:");
            if is_used
                && !declared.contains(&key)
                && above.all(|element| self.tree.written(element, &key).is_none())
            {
                declared.push_str(&format!(" {key}=\"{uri}\""));
            }
        }
        // Quotes need no escape in a text.
        let text = |value: &str| escape(value.trim()).replace("&quot;", "\"");
        let prefix = self.tree.find("metadata").map_or("", |metadata| metadata.prefix);
        let (value, said) = (text(&entry.value), escape(name));
        let attributes = format!("{declared}{attributes}");
        let mut written = match form {
            Form::Element => format!("<{name}{attributes}>{value}</{name}>"),
            Form::Property => {
                format!("<{prefix}meta property=\"{said}\"{attributes}>{value}</{prefix}meta>")
            }
            Form::Name => {
                let value = escape(&entry.value);
                format!("<{prefix}meta name=\"{said}\" content=\"{value}\"{attributes}/>")
            }
        };
        for (Detail { name, value, rest }, more) in refining {
            let (name, value) = (escape(name), text(value));
            written.push_str(&format!(
                "{space}<{prefix}meta refines=\"#{}\" property=\"{name}\"{more}{rest}>{value}\
                 </{prefix}meta>",
                escape(&id)
            ));
        }
        written
    }
}

/// The package document with these entries, or `None` when it has no place for
/// them.
fn write(source: &str, entries: &[Entry], is_epub3: bool) -> Option<String> {
    let tree = Tree::xml(source);
    let metadata = tree.find("metadata")?;
    let old = read(&tree);
    let is_kept = |entry: &&Entry| {
        entry.origin.is_some_and(|place| old[place].0 == **entry) || !entry.value.trim().is_empty()
    };
    let entries: Vec<&Entry> = entries.iter().filter(is_kept).collect();
    let taken = tree.ids().map(|(_, id)| id).collect();
    let mut writer = Writer { tree: &tree, is_epub3, taken };
    let mut changes: Vec<Change> = Vec::new();
    let mut gone = |range: &Range<usize>| {
        changes.push((crate::opf::with_space(source, range.clone()), String::new()));
    };
    // The places of the ones that stay, for them to be in their new order.
    let mut places: Vec<Range<usize>> = Vec::new();
    for (place, (entry, Place { main, refining })) in old.iter().enumerate() {
        match entries.iter().find(|entry| entry.origin == Some(place)) {
            None => {
                gone(main);
                refining.iter().for_each(&mut gone);
            }
            Some(new) => {
                places.push(main.clone());
                if **new != *entry {
                    refining.iter().for_each(&mut gone);
                }
            }
        }
    }
    places.sort_by_key(|range| range.start);
    let space = match places.first().map(|range| crate::opf::with_space(source, range.clone())) {
        Some(range) => source[range.start..places[0].start].to_string(),
        None => {
            let outside = tree.space(metadata);
            format!("{}  ", &outside[outside.rfind('\n').unwrap_or(0)..])
        }
    };
    // The ones before the first that stays go before it.
    let mut texts = vec![String::new()];
    for entry in entries.iter().copied() {
        let origin = entry.origin.map(|place| &old[place]);
        let text = match origin {
            Some((same, place)) if same == entry => source[place.main.clone()].to_string(),
            _ => writer.write(entry, origin.map(|(_, place)| place), &space),
        };
        if origin.is_some() {
            texts.push(text);
        } else if let [before] = &mut texts[..] {
            let after = if places.is_empty() { "" } else { &space };
            let space = if places.is_empty() { &space } else { "" };
            before.push_str(&format!("{space}{text}{after}"));
        } else if let Some(last) = texts.last_mut() {
            last.push_str(&format!("{space}{text}"));
        }
    }
    let before = texts.remove(0);
    if let Some(first) = texts.first_mut() {
        first.insert_str(0, &before);
        changes.extend(places.into_iter().zip(texts));
    } else if !before.is_empty() {
        changes.push(tree.append(metadata, &before));
    }
    // The package names its identifier by its id.
    let id = |entry: &Entry| entry.id().filter(|_| entry.is_identifier).map(str::to_string);
    let was = old.iter().find_map(|(entry, _)| id(entry));
    let now = entries.iter().find_map(|entry| id(entry));
    if let Some(now) = now.filter(|now| was.as_ref().is_some_and(|was| was != now)) {
        changes.extend(tree.set(tree.find("package")?, "unique-identifier", Some(&now)));
    }
    Some(splice(source, changes))
}

/// The package document with `now`, such as `2026-12-26T09:30:00Z`, as the
/// moment of the last change.
pub(crate) fn dated(source: &str, is_epub3: bool, now: &str) -> Option<String> {
    let mut entries: Vec<Entry> =
        read(&Tree::xml(source)).into_iter().map(|(entry, _)| entry).collect();
    let is_event = |detail: &Detail| {
        detail.name.rsplit(':').next() == Some("event") && detail.value == "modification"
    };
    let is_date = |entry: &&mut Entry| {
        if is_epub3 {
            entry.form == Form::Property && entry.name == "dcterms:modified"
        } else {
            entry.form == Form::Element
                && entry.name.rsplit(':').next() == Some("date")
                && entry.details.iter().any(is_event)
        }
    };
    let value = if is_epub3 { now } else { now.split('T').next()? };
    if let Some(date) = entries.iter_mut().find(is_date) {
        date.value = value.to_string();
    } else if is_epub3 {
        entries.push(Entry::new(Form::Property, "dcterms:modified", value, Vec::new()));
    } else {
        let event = vec![Detail::new("opf:event", "modification")];
        entries.push(Entry::new(Form::Element, "dc:date", value, event));
    }
    write(source, &entries, is_epub3)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: &str = r##"<package version="3.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="id">urn:uuid:1</dc:identifier>
    <!-- fica -->
    <dc:title>Finais &amp; "jogos"</dc:title>
    <dc:creator   id="a">Capablanca</dc:creator>
    <meta refines="#a" property="role" scheme="marc:relators" id="r">aut</meta>
    <meta property="dcterms:modified">2020-01-01T00:00:00Z</meta>
    <meta name="cover" content="capa"/>
    <link rel="record" href="x"/>
  </metadata>
</package>"##;

    const OLD: &str = "<package version='2.0'><metadata xmlns:dc='d' xmlns:opf='o'>\
        <dc:title>T</dc:title><dc:creator opf:role='aut'>C</dc:creator></metadata></package>";

    fn entries(source: &str) -> Vec<Entry> {
        read(&Tree::xml(source)).into_iter().map(|(entry, _)| entry).collect()
    }

    #[test]
    fn what_is_said_of_the_book_is_read() {
        let entries = entries(NEW);
        let all: Vec<_> = entries.iter().map(|it| (it.name.as_str(), it.value.as_str())).collect();
        let expected = [
            ("dc:identifier", "urn:uuid:1"),
            ("dc:title", "Finais & \"jogos\""),
            ("dc:creator", "Capablanca"),
            ("dcterms:modified", "2020-01-01T00:00:00Z"),
            ("cover", "capa"),
        ];
        assert_eq!(all, expected);
        assert!(entries[0].is_identifier && !entries[1].is_identifier);
        let details: Vec<_> =
            entries[2].details.iter().map(|it| (it.name.as_str(), it.value.as_str())).collect();
        assert_eq!(details, [("id", "a"), ("role", "aut"), ("scheme", "marc:relators")]);
    }

    #[test]
    fn only_what_changes_is_written_again() {
        let mut entries = entries(NEW);
        assert_eq!(write(NEW, &entries, true).unwrap(), NEW);
        entries[1].value = "Aberturas <1>".into();
        let expected = NEW.replace("Finais &amp; \"jogos\"", "Aberturas &lt;1&gt;");
        assert_eq!(write(NEW, &entries, true).unwrap(), expected);
        entries[2].value = "Lasker".into();
        let expected = expected.replace("<dc:creator   id=\"a\">Capa", "<dc:creator id=\"a\">Capa");
        assert_eq!(write(NEW, &entries, true).unwrap(), expected.replace("Capablanca", "Lasker"));
    }

    #[test]
    fn entries_come_and_go_and_change_places() {
        let mut all = entries(NEW);
        all.swap(1, 2);
        all.remove(2);
        let details = vec![Detail::new("role", "edt"), Detail::new("scheme", "marc:relators")];
        all.insert(1, Entry::new(Form::Element, "dc:contributor", "Eu", details));
        all.insert(0, Entry::new(Form::Element, "dc:language", "pt", Vec::new()));
        all.push(Entry::new(Form::Property, "dcterms:created", " ", Vec::new()));
        let new = write(NEW, &all, true).unwrap();
        let expected = r##"<package version="3.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:language>pt</dc:language>
    <dc:identifier id="id">urn:uuid:1</dc:identifier>
    <dc:contributor id="contributor1">Eu</dc:contributor>
    <meta refines="#contributor1" property="role" scheme="marc:relators">edt</meta>
    <!-- fica -->
    <dc:creator   id="a">Capablanca</dc:creator>
    <meta refines="#a" property="role" scheme="marc:relators" id="r">aut</meta>
    <meta property="dcterms:modified">2020-01-01T00:00:00Z</meta>
    <meta name="cover" content="capa"/>
    <link rel="record" href="x"/>
  </metadata>
</package>"##;
        assert_eq!(new, expected);
    }

    #[test]
    fn the_identifier_of_the_book_is_followed() {
        let mut entries = entries(NEW);
        entries[0].details[0].value = "novo".into();
        let new = write(NEW, &entries, true).unwrap();
        assert!(
            new.contains("unique-identifier=\"novo\"")
                && new.contains("<dc:identifier id=\"novo\">")
        );
    }

    #[test]
    fn an_older_book_says_it_by_attributes() {
        let mut entries = entries(OLD);
        assert_eq!(entries[1].details[0], Detail::new("opf:role", "aut"));
        entries[1].details.push(Detail::new("opf:file-as", "C, \"J\""));
        entries.push(Entry::new(Form::Name, "calibre:series", "S", Vec::new()));
        let new = write(OLD, &entries, false).unwrap();
        let expected = "<dc:creator opf:role=\"aut\" opf:file-as=\"C, &quot;J&quot;\">C</dc:creator>\
             <meta name=\"calibre:series\" content=\"S\"/></metadata>";
        assert!(new.contains(expected), "{new}");
    }

    #[test]
    fn the_moment_of_the_last_change_is_written() {
        let now = "2026-12-26T09:30:00Z";
        let expected = NEW.replace("2020-01-01T00:00:00Z", now);
        assert_eq!(dated(NEW, true, now).unwrap(), expected);
        let once = dated(OLD, false, now).unwrap();
        let date = "<dc:date opf:event=\"modification\">2026-12-26</dc:date></metadata>";
        assert!(once.contains(date), "{once}");
        assert_eq!(dated(&once, false, now).unwrap(), once);
        // With nothing to follow, and no prefix to use.
        let bare = "<package>\n  <metadata/>\n</package>";
        let date = format!(
            "<metadata>\n    <dc:date xmlns:dc=\"{DC}\" xmlns:opf=\"{OPF}\" \
             opf:event=\"modification\">2026-12-26</dc:date>\n  </metadata>"
        );
        assert!(dated(bare, false, now).unwrap().contains(&date));
        assert_eq!(dated("<package/>", true, now), None);
    }
}
