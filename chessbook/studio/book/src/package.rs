//! The package document (OPF): which files the book has and in what order they
//! are read.

use std::collections::{BTreeMap, HashMap};

use roxmltree::{Document, Node, ParsingOptions};

use crate::{fonts, history, path, text};

pub(crate) const CONTAINER: &str = "META-INF/container.xml";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Package {
    pub version: String,
    pub title: String,
    /// The first language it says the book is in, such as `pt-BR`.
    pub language: String,
    pub items: Vec<Item>,
    /// The files in reading order.
    pub spine: Vec<String>,
    /// The identifier the package says is the one of the book.
    pub(crate) identifier: String,
    /// The digits of the first identifier that is a UUID.
    pub(crate) uuid: Option<String>,
    /// The same as Sigil takes it, which is what the checkpoints are kept by.
    pub(crate) book_id: Option<String>,
    /// Where in `items` each file is.
    pub(crate) places: HashMap<String, usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub path: String,
    pub media_type: String,
    pub properties: String,
}

impl Package {
    /// What the package says of a file.
    pub fn item(&self, path: &str) -> Option<&Item> {
        self.places.get(path).map(|place| &self.items[*place])
    }

    /// The navigation document of an EPUB 3.
    pub fn nav(&self) -> Option<&str> {
        let is_nav = |item: &&Item| item.properties.split_whitespace().any(|it| it == "nav");
        self.items.iter().find(is_nav).map(|item| item.path.as_str())
    }

    pub fn is_epub3(&self) -> bool {
        self.version.starts_with('3')
    }

    /// Reads the package document in `folder`. `exists` says whether the book
    /// has a file.
    pub(crate) fn read(
        source: &str,
        folder: &str,
        exists: impl Fn(&str) -> bool,
    ) -> Result<Package, String> {
        let document = parse(source)?;
        let root = document.root_element();
        let item = |node: Node| {
            let href = node.attribute("href")?;
            // Some books escape the name in the archive as well.
            let raw = format!("{folder}{href}");
            let path = if exists(&raw) { raw } else { path::resolve(folder, href)? };
            let value = |name| node.attribute(name).unwrap_or_default().to_string();
            Some(Item {
                id: value("id"),
                path,
                media_type: value("media-type"),
                properties: value("properties"),
            })
        };
        let items: Vec<Item> = elements(root, "item").filter_map(item).collect();
        let by_id: HashMap<&str, &str> =
            items.iter().map(|item| (item.id.as_str(), item.path.as_str())).collect();
        let spine = elements(root, "itemref")
            .filter_map(|entry| by_id.get(entry.attribute("idref")?))
            .map(|path| (*path).to_string())
            .collect();
        let title = elements(root, "title").find_map(|title| title.text()).unwrap_or_default();
        let named = root.attribute("unique-identifier");
        let text = |node: Node| node.text().unwrap_or_default().trim().to_string();
        let identifiers = || elements(root, "identifier");
        let identifier =
            identifiers().find(|node| node.attribute("id") == named && named.is_some());
        let mut places = HashMap::new();
        for (place, item) in items.iter().enumerate() {
            places.entry(item.path.clone()).or_insert(place);
        }
        Ok(Package {
            identifier: identifier.map(text).unwrap_or_default(),
            book_id: identifiers().find_map(|node| history::book_id(node.text()?)),
            uuid: identifiers().find_map(|node| fonts::uuid(node.text()?)),
            places,
            version: root.attribute("version").unwrap_or_default().to_string(),
            title: title.trim().to_string(),
            language: elements(root, "language").next().map(text).unwrap_or_default(),
            spine,
            items,
        })
    }
}

/// The path of the package document: the one the container names, or else the
/// first there is.
pub(crate) fn locate(files: &BTreeMap<String, Vec<u8>>) -> Option<String> {
    let named = files.get(CONTAINER).and_then(|data| text::decode(data)).and_then(|container| {
        let document = parse(&container).ok()?;
        elements(document.root_element(), "rootfile")
            .filter_map(|root| root.attribute("full-path"))
            .flat_map(|path| [path.to_string(), path::decode(path)])
            .find(|path| files.contains_key(path))
    });
    named.or_else(|| files.keys().find(|path| path.to_lowercase().ends_with(".opf")).cloned())
}

pub(crate) fn parse(source: &str) -> Result<Document<'_>, String> {
    let options = ParsingOptions { allow_dtd: true, ..ParsingOptions::default() };
    Document::parse_with_options(source, options).map_err(|error| error.to_string())
}

pub(crate) fn elements<'a>(
    root: Node<'a, 'a>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'a>> {
    root.descendants().filter(move |node| node.tag_name().name() == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_container_names_the_package_and_a_wrong_one_is_searched_for() {
        let container = |path: &str| {
            let xml = format!("<container><rootfile full-path='{path}'/></container>");
            [(CONTAINER, xml), ("a.opf", String::new()), ("O p/b.opf", String::new())]
                .map(|(path, data)| (path.to_string(), data.into_bytes()))
                .into()
        };
        assert_eq!(locate(&container("O%20p/b.opf")).unwrap(), "O p/b.opf");
        assert_eq!(locate(&container("nada.opf")).unwrap(), "O p/b.opf");
        assert_eq!(locate(&BTreeMap::new()), None);
    }

    #[test]
    fn entries_that_lead_nowhere_are_left_out() {
        let source = "<package version='2.0'><manifest><item id='a' href='a%20b.html'/>\
            <item id='x'/><item id='w' href='http://a/b'/></manifest>\
            <spine><itemref idref='a'/><itemref idref='falta'/><itemref/></spine></package>";
        let package = Package::read(source, "O/", |_| false).unwrap();
        assert_eq!((package.items.len(), &package.spine[..]), (1, &["O/a b.html".to_string()][..]));
        let escaped = Package::read(source, "O/", |path| path == "O/a%20b.html").unwrap();
        assert_eq!(escaped.spine, ["O/a%20b.html"]);
    }
}
