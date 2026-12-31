//! What is done to the files of the book: to add, name, move, order and take
//! them out, with every link still leading where it did.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use crate::escape::escape;
use crate::fonts::{self, Hiding};
use crate::links::{self, Language, redirect, splice};
use crate::opf::{self, Listed};
use crate::package::{CONTAINER, elements, parse};
use crate::{Book, File, Kind, archive, kind, path};

/// What a file may not have in its name, or some system could not keep it.
const FORBIDDEN: &str = "<>:\"/\\|?*";

/// Why something was not done. Nothing changed then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    EmptyName,
    /// A letter no name may have.
    Letter(char),
    /// There is such a file already.
    Taken(String),
    Folder(String),
    /// The book is not one without this file, or not with it elsewhere.
    Fixed(String),
    Contents,
    Navigation,
    LastChapter,
    /// The mistakes in a file leave no way to know where to write.
    Broken(String),
    /// An EPUB 3 without the file that would say it.
    NoNavigation,
    NoNcx,
    /// What was asked is only of an EPUB 3.
    NotEpub3,
    /// The navigation is of the whole book, and one file.
    NavigationCut,
    /// There is no cutting a file here.
    Position,
    /// There is nothing to put a chapter together with.
    Alone,
    /// The package document says nothing of the file.
    Unlisted(String),
    /// A regular expression is wrong, and how.
    Pattern(String),
    /// The package document cannot be read, and why.
    Package(String),
    /// The book has no identifier to hide its fonts with.
    Identifier,
    /// A file that is not in the book, and why it is not to be.
    Outside(String),
}

impl Refusal {
    /// In English, with `%1` for what [`Refusal::value`] gives.
    pub fn message(&self) -> &'static str {
        match self {
            Refusal::EmptyName => "The filename cannot be empty.",
            Refusal::Letter(_) => "A filename cannot contains the character \"%1\".",
            Refusal::Taken(_) => "The filename \"%1\" is already in use.",
            Refusal::Folder(_) => "The folder \"%1\" is not valid.",
            Refusal::Fixed(_) => "The file %1 has to stay where it is.",
            Refusal::Contents => "The NCX cannot be removed.",
            Refusal::Navigation => "The Nav document cannot be removed.",
            Refusal::LastChapter => {
                "You cannot remove all html files.\nThere always has to be at least one."
            }
            Refusal::Broken(_) => "Correct the mistakes in the code of %1 first.",
            Refusal::NoNavigation => "The book has no Nav document.",
            Refusal::NoNcx => "The book has no NCX.",
            Refusal::NotEpub3 => "Not Available for epub2.",
            Refusal::NavigationCut => "The Nav document cannot be split or merged.",
            Refusal::Position => "File cannot be split at this position.",
            Refusal::Alone => {
                "One resource selected and there is no previous resource to merge into."
            }
            Refusal::Unlisted(_) => "The package document (OPF) does not have the file %1.",
            Refusal::Pattern(_) => "Error in the regular expression: %1",
            Refusal::Package(_) => "Correct the package document (OPF) first: %1",
            Refusal::Identifier => "The book has no identifier to hide its fonts with.",
            Refusal::Outside(_) => "The file cannot be added: %1",
        }
    }

    pub fn value(&self) -> String {
        match self {
            Refusal::Letter(letter) => letter.to_string(),
            Refusal::Taken(value)
            | Refusal::Folder(value)
            | Refusal::Fixed(value)
            | Refusal::Broken(value)
            | Refusal::Unlisted(value)
            | Refusal::Pattern(value)
            | Refusal::Package(value)
            | Refusal::Outside(value) => value.clone(),
            _ => String::new(),
        }
    }
}

/// A file as it goes to disk, with its path.
pub(crate) type Packed = (String, Arc<[u8]>);

/// A file to add.
pub(crate) struct New {
    pub path: String,
    pub data: Vec<u8>,
}

impl Book {
    /// Whether the book needs the file as and where it is.
    pub fn is_fixed(&self, path: &str) -> bool {
        path == archive::MIMETYPE || path.starts_with("META-INF/")
    }

    /// Puts files under other paths and has every link follow them. The keys are
    /// the paths they have.
    pub fn move_files(&mut self, moves: &BTreeMap<String, String>) -> Result<(), Refusal> {
        self.check_package()?;
        let moves: BTreeMap<&str, &str> = moves
            .iter()
            .filter(|(from, to)| from != to && self.contains(from))
            .map(|(from, to)| (from.as_str(), to.as_str()))
            .collect();
        if moves.is_empty() {
            return Ok(());
        }
        self.check_moves(&moves)?;
        let changed: Vec<(String, String)> = self
            .paths()
            .filter_map(|path| Some((path.to_string(), self.with_moved_links(path, &moves)?)))
            .collect();
        for (path, text) in changed {
            self.write_text(&path, text);
        }
        let files: Vec<_> = moves
            .iter()
            .filter_map(|(from, to)| {
                Some((to.to_string(), self.files.remove(*from)?, self.hidden.remove(*from)))
            })
            .collect();
        for (path, file, hiding) in files {
            if let Some(hiding) = hiding {
                self.hidden.insert(path.clone(), hiding);
            }
            self.files.insert(path, file);
        }
        if let Some(to) = self.opf.as_deref().and_then(|opf| moves.get(opf)) {
            self.opf = Some(to.to_string());
        }
        self.touch();
        Ok(())
    }

    fn check_moves(&self, moves: &BTreeMap<&str, &str>) -> Result<(), Refusal> {
        if let Some(fixed) = moves.keys().find(|path| self.is_fixed(path)) {
            return Err(Refusal::Fixed(fixed.to_string()));
        }
        let staying = self.paths().filter(|path| !moves.contains_key(path));
        let mut taken: HashSet<String> = staying.map(str::to_lowercase).collect();
        for to in moves.values() {
            check_path(to)?;
            if !taken.insert(to.to_lowercase()) {
                return Err(Refusal::Taken(path::name(to).into()));
            }
        }
        Ok(())
    }

    /// The text of a file once `moves` are done, if any of its links changes.
    fn with_moved_links(&self, path: &str, moves: &BTreeMap<&str, &str>) -> Option<String> {
        let language = self.language(path)?;
        fn moved<'a>(moves: &BTreeMap<&str, &'a str>, path: &'a str) -> &'a str {
            moves.get(path).copied().unwrap_or(path)
        }
        // What these say is from the root of the book.
        let is_outside = path.starts_with("META-INF/");
        let (old, new) = if is_outside {
            ("", "")
        } else {
            (path::folder(path), path::folder(moved(moves, path)))
        };
        redirect(&self.text(path)?, language, |address| {
            let target = self.target(old, address)?;
            let now = moved(moves, &target);
            let still_leads_there =
                || path::resolve(new, address).is_some_and(|target| target == now);
            if now == target && (old == new || still_leads_there()) {
                None
            } else if path == CONTAINER {
                // It is no address.
                Some(escape(now))
            } else if address.starts_with('/') {
                Some(format!("/{}", path::encode(now)))
            } else {
                Some(path::encode(&path::relative(new, now)))
            }
        })
    }

    /// Where a link in `folder` leads. Some books escape the name in the archive
    /// as well.
    pub(crate) fn target(&self, folder: &str, address: &str) -> Option<String> {
        let raw = format!("{folder}{address}");
        if self.contains(&raw) { Some(raw) } else { path::resolve(folder, address) }
    }

    /// How the links of a file are written, if it may have any.
    pub(crate) fn language(&self, path: &str) -> Option<Language> {
        match self.kind(path) {
            Kind::Style => Some(Language::Css),
            Kind::Chapter | Kind::Drawing | Kind::Package | Kind::Contents => {
                Some(Language::Markup)
            }
            Kind::Other if self.media_type(path).ends_with("xml") => Some(Language::Markup),
            _ => None,
        }
    }

    /// The other files with a link to one of `paths`, but for the ones that
    /// [`Book::remove`] clears of them.
    pub fn linking_to(&self, paths: &[String]) -> Vec<&str> {
        let is_other = |path: &&str| {
            !paths.iter().any(|it| it == path)
                && self.opf() != Some(path)
                && self.package.nav() != Some(path)
                && self.kind(path) != Kind::Contents
                && !path.starts_with("META-INF/")
        };
        let links = |path: &&str| {
            let (Some(language), Some(text)) = (self.language(path), self.text(path)) else {
                return false;
            };
            links::links(&text, language).iter().any(|link| {
                let target = self.target(path::folder(path), &link.address);
                target.is_some_and(|target| paths.contains(&target))
            })
        };
        self.paths().filter(is_other).filter(links).collect()
    }

    /// Adds files and lists them, the chapters after the chapter `after` or else
    /// last.
    pub(crate) fn add(&mut self, new: Vec<New>, after: Option<&str>) -> Result<(), Refusal> {
        self.check_package()?;
        let mut taken: HashSet<String> = self.paths().map(str::to_lowercase).collect();
        for New { path, .. } in &new {
            check_path(path)?;
            if !taken.insert(path.to_lowercase()) {
                return Err(Refusal::Taken(path::name(path).into()));
            }
        }
        let folder = path::folder(self.opf().unwrap_or_default());
        let listed: Vec<Listed> = new
            .iter()
            .map(|New { path, .. }| Listed {
                name: path::name(path),
                href: path::encode(&path::relative(folder, path)),
                media_type: kind::media_type(path),
                is_chapter: Kind::of(path, None) == Kind::Chapter,
            })
            .collect();
        let after = after.and_then(|path| self.package.item(path)).map(|item| item.id.as_str());
        let source = opf::add(&self.opf_text(), &listed, after).map_err(Refusal::Package)?;
        self.write_opf(source);
        for New { path, data } in new {
            self.files.insert(path, File { data: data.into(), edited: None });
        }
        self.touch();
        Ok(())
    }

    /// Adds a file with nothing in it yet and gives its path. A chapter goes
    /// after `after` and beside it.
    pub fn add_blank(&mut self, kind: Kind, after: Option<&str>) -> Result<String, Refusal> {
        self.add_blank_as(kind, after, None)
    }

    /// The same, with this text in the place of the usual.
    pub fn add_blank_as(
        &mut self,
        kind: Kind,
        after: Option<&str>,
        text: Option<&str>,
    ) -> Result<String, Refusal> {
        let (name, data) = match kind {
            Kind::Style => ("Style0001.css", ""),
            Kind::Script => ("Script0001.js", ""),
            Kind::Drawing => ("Image0001.svg", BLANK_DRAWING),
            _ if self.package.is_epub3() => ("Section0001.xhtml", BLANK_CHAPTER_3),
            _ => ("Section0001.xhtml", BLANK_CHAPTER_2),
        };
        let beside = after.filter(|_| Kind::of(name, None) == Kind::Chapter);
        let folder = match beside {
            Some(chapter) => path::folder(chapter).to_string(),
            None => self.folder_for(Kind::of(name, None)),
        };
        let path = format!("{folder}{}", self.free_name(name, &[]));
        let data = text.unwrap_or(data).into();
        self.add(vec![New { path: path.clone(), data }], after)?;
        Ok(path)
    }

    /// Adds a copy of a file, after it and beside it, and gives its path.
    pub fn add_copy(&mut self, path: &str) -> Result<String, Refusal> {
        let data = self.bytes(path).unwrap_or_default().to_vec();
        let copy = format!("{}{}", path::folder(path), self.free_name(path::name(path), &[]));
        self.add(vec![New { path: copy.clone(), data }], Some(path))?;
        Ok(copy)
    }

    /// Puts another content in a file.
    pub fn replace(&mut self, path: &str, data: Vec<u8>) {
        if let Some(file) = self.files.get_mut(path) {
            *file = File { data: data.into(), edited: None };
            self.touch();
        }
    }

    /// Whether the files may be taken out together.
    pub fn check_removal(&self, paths: &[String]) -> Result<(), Refusal> {
        self.check_package()?;
        for path in paths {
            if self.is_fixed(path) || self.opf() == Some(path) {
                return Err(Refusal::Fixed(path.clone()));
            }
            if self.package.is_epub3() {
                if self.package.nav() == Some(path) {
                    return Err(Refusal::Navigation);
                }
            } else if self.kind(path) == Kind::Contents {
                return Err(Refusal::Contents);
            }
        }
        let is_chapter = |path: &str| self.kind(path) == Kind::Chapter;
        let mut left = self.paths().filter(|path| !paths.iter().any(|gone| gone == path));
        if paths.iter().any(|path| is_chapter(path)) && !left.any(is_chapter) {
            return Err(Refusal::LastChapter);
        }
        Ok(())
    }

    /// Takes files out, and with them what the package document, the table of
    /// contents and the landmarks say of them. Other links to them stay, leading
    /// nowhere.
    pub fn remove(&mut self, paths: &[String]) -> Result<(), Refusal> {
        self.check_removal(paths)?;
        self.whole(|book| book.take_out(paths))
    }

    fn take_out(&mut self, paths: &[String]) -> Result<(), Refusal> {
        let contents = self.contents_without(paths);
        let items = self.package.items.iter().filter(|item| paths.contains(&item.path));
        let ids: HashSet<&str> = items.map(|item| item.id.as_str()).collect();
        let is_lost = |folder: &str, address: &str| {
            let address = address.split(['#', '?']).next().unwrap_or_default();
            self.target(folder, address).is_some_and(|target| paths.contains(&target))
        };
        let folder = path::folder(self.opf().unwrap_or_default());
        let source = opf::remove(&self.opf_text(), &ids, |address| is_lost(folder, address))
            .map_err(Refusal::Package)?;
        let nav = self.package.nav().and_then(|nav| {
            let folder = path::folder(nav);
            let text = without_landmarks(&self.text(nav)?, |address| is_lost(folder, address))?;
            Some((nav.to_string(), text))
        });
        if let Some((nav, text)) = nav {
            self.write_text(&nav, text);
        }
        self.write_opf(source);
        for path in paths {
            self.files.remove(path);
            self.hidden.remove(path);
        }
        self.touch();
        if let Some(contents) = contents {
            self.set_contents(&contents, "")?;
        }
        Ok(())
    }

    /// Has these chapters read in this order.
    pub fn reorder(&mut self, chapters: &[String]) -> Result<(), Refusal> {
        self.check_package()?;
        let ids: Vec<&str> = chapters
            .iter()
            .filter_map(|path| self.package.item(path))
            .map(|item| item.id.as_str())
            .collect();
        let source = opf::reorder(&self.opf_text(), &ids).map_err(Refusal::Package)?;
        if source != self.opf_text() {
            self.write_opf(source);
            self.touch();
        }
        Ok(())
    }

    /// How a font is hidden when the book is saved.
    pub fn hiding(&self, path: &str) -> Option<Hiding> {
        self.hidden.get(path).copied()
    }

    /// Has a font hidden when the book is saved, or no longer.
    pub fn hide(&mut self, path: &str, hiding: Option<Hiding>) -> Result<(), Refusal> {
        if self.hiding(path) == hiding || !self.contains(path) {
            return Ok(());
        }
        if let Some(hiding) = hiding {
            self.check_package()?;
            if hiding == Hiding::Adobe && self.package.uuid.is_none() {
                let uuid = uuid::Uuid::new_v4().to_string();
                let source = opf::identify(&self.opf_text(), &uuid).map_err(Refusal::Package)?;
                self.write_opf(source.ok_or(Refusal::Identifier)?);
                self.read_package();
            }
            hiding.key(&self.package).ok_or(Refusal::Identifier)?;
            self.hidden.insert(path.to_string(), hiding);
        } else {
            self.hidden.remove(path);
        }
        self.touch();
        Ok(())
    }

    /// Brings back the fonts the book came with hidden, unless not all of them
    /// can be. The book then goes on with them as they are.
    pub(crate) fn reveal(&mut self) {
        let Some(hidden) = self.text(archive::ENCRYPTION).and_then(|text| fonts::read(&text))
        else {
            return;
        };
        let keyed: Option<Vec<_>> = hidden
            .into_iter()
            .filter(|(path, _)| self.contains(path))
            .map(|(path, hiding)| Some((path, hiding, hiding.key(&self.package)?)))
            .collect();
        for (path, hiding, key) in keyed.into_iter().flatten() {
            if let Some(file) = self.files.get_mut(&path) {
                let mut data = file.data.to_vec();
                hiding.mix(&mut data, &key);
                file.data = data.into();
                self.hidden.insert(path, hiding);
                // It is written again when the book is saved.
                self.files.remove(archive::ENCRYPTION);
            }
        }
    }

    /// The files as they go to disk.
    pub(crate) fn packed(&self) -> Result<Vec<Packed>, Refusal> {
        let mut files = Vec::with_capacity(self.files.len() + 1);
        for (path, file) in &self.files {
            let mut data = file.bytes();
            if let Some(hiding) = self.hiding(path) {
                let key = hiding.key(&self.package).ok_or(Refusal::Identifier)?;
                let mut hidden = data.to_vec();
                hiding.mix(&mut hidden, &key);
                data = hidden.into();
            }
            files.push((path.clone(), data));
        }
        if !self.hidden.is_empty() {
            files
                .push((archive::ENCRYPTION.into(), fonts::write(&self.hidden).into_bytes().into()));
        }
        Ok(files)
    }

    /// `name`, or one like it with the next number when some file of the book or
    /// one of `others` has it.
    pub fn free_name(&self, name: &str, others: &[String]) -> String {
        let names: Vec<String> = self
            .paths()
            .chain(others.iter().map(String::as_str))
            .map(|path| path::name(path).to_lowercase())
            .collect();
        if !names.contains(&name.to_lowercase()) {
            return name.to_string();
        }
        let (stem, extension) = split(name);
        let bare = stem.trim_end_matches(|letter: char| letter.is_ascii_digit());
        let (start, end) = (bare.to_lowercase(), extension.to_lowercase());
        let numbers = names.iter().filter_map(|name| {
            let digits = name.strip_prefix(&start)?.strip_suffix(&end)?;
            Some((digits.parse::<u64>().ok()?, digits.len()))
        });
        let (number, width) = numbers.max().unwrap_or((0, 4));
        // Which has no number yet, or the largest there can be.
        let next = number.checked_add(1).unwrap_or(1);
        format!("{bare}{next:0width$}{extension}")
    }

    /// Where the files of a kind go: with the others, or where Sigil would have
    /// them.
    pub fn folder_for(&self, kind: Kind) -> String {
        let is_alike = |other| match kind {
            Kind::Image | Kind::Drawing => matches!(other, Kind::Image | Kind::Drawing),
            _ => other == kind,
        };
        let mut used: HashMap<&str, usize> = HashMap::new();
        for path in self.paths().filter(|path| !self.is_fixed(path) && is_alike(self.kind(path))) {
            *used.entry(path::folder(path)).or_default() += 1;
        }
        let most = used.into_iter().max_by_key(|(folder, count)| (*count, folder.len()));
        if let Some((folder, _)) = most {
            return folder.to_string();
        }
        if let Some(home) = self.homes.iter().find(|(home, _)| is_alike(**home)) {
            return home.1.clone();
        }
        let root = path::folder(self.opf().unwrap_or_default());
        if self.package.spine.iter().any(|chapter| path::folder(chapter) == root) {
            return root.to_string();
        }
        let name = match kind {
            Kind::Chapter => "Text",
            Kind::Style => "Styles",
            Kind::Image | Kind::Drawing => "Images",
            Kind::Font => "Fonts",
            Kind::Audio => "Audio",
            Kind::Video => "Video",
            _ => "Misc",
        };
        format!("{root}{name}/")
    }

    /// The folders that have something of the book.
    pub fn folders(&self) -> Vec<&str> {
        let mut folders: Vec<&str> =
            self.paths().filter(|path| !self.is_fixed(path)).map(path::folder).collect();
        folders.sort_unstable();
        folders.dedup();
        folders
    }

    pub(crate) fn check_package(&self) -> Result<(), Refusal> {
        self.problem().map_or(Ok(()), |problem| Err(Refusal::Package(problem.into())))
    }

    pub(crate) fn opf_text(&self) -> String {
        self.opf().and_then(|opf| self.text(opf)).unwrap_or_default()
    }

    pub(crate) fn write_opf(&mut self, source: String) {
        if let Some(opf) = self.opf.clone() {
            self.write_text(&opf, source);
        }
    }

    pub(crate) fn write_text(&mut self, path: &str, text: String) {
        if let Some(file) = self.files.get_mut(path) {
            file.edited = Some(text);
        }
    }

    /// Has the book be read again, and be known as changed since it was saved.
    pub fn touch(&mut self) {
        self.revision += 1;
        self.read_package();
    }
}

/// Whether a file may have this name.
pub fn check_name(name: &str) -> Result<(), Refusal> {
    let is_forbidden = |letter: &char| FORBIDDEN.contains(*letter) || letter.is_control();
    match name.chars().find(is_forbidden) {
        Some(letter) => Err(Refusal::Letter(letter)),
        None if name.trim().is_empty() || name.starts_with('.') => Err(Refusal::EmptyName),
        None => Ok(()),
    }
}

/// The folder as it is part of a path, with its final `/`, or nothing for the
/// root.
pub fn check_folder(folder: &str) -> Result<String, Refusal> {
    let bare = folder.trim();
    let bare = bare.strip_suffix('/').unwrap_or(bare);
    let is_wrong = |part: &str| check_name(part).is_err() || part.trim() != part;
    let is_reserved = bare.to_lowercase().split('/').next() == Some("meta-inf");
    if bare.is_empty() {
        Ok(String::new())
    } else if is_reserved || bare.split('/').any(is_wrong) {
        Err(Refusal::Folder(folder.trim().into()))
    } else {
        Ok(format!("{bare}/"))
    }
}

fn check_path(path: &str) -> Result<(), Refusal> {
    check_name(path::name(path))?;
    check_folder(path::folder(path)).map(|_| ())
}

/// New names for files: the one given, or for several of them one with the next
/// number for each. An extension that is not given stays, and one alone is all
/// that changes.
pub fn renamed(paths: &[String], name: &str) -> BTreeMap<String, String> {
    let name = name.trim();
    let (stem, extension) = if name.starts_with('.') { ("", name) } else { split(name) };
    let bare = stem.trim_end_matches(|letter: char| letter.is_ascii_digit());
    let digits = &stem[bare.len()..];
    let (first, width) = digits.parse().map_or((1, 4), |first: usize| (first, digits.len()));
    let new_name = |(place, path): (usize, &String)| {
        let (old, kept) = split(path::name(path));
        let extension = if extension.is_empty() { kept } else { extension };
        let stem = if stem.is_empty() {
            old.to_string()
        } else if paths.len() == 1 {
            stem.to_string()
        } else {
            format!("{bare}{:0width$}", first.saturating_add(place))
        };
        let name = if name.is_empty() { String::new() } else { format!("{stem}{extension}") };
        (path.clone(), format!("{}{name}", path::folder(path)))
    };
    paths.iter().enumerate().map(new_name).collect()
}

/// A name and its extension, which has the dot.
fn split(name: &str) -> (&str, &str) {
    name.split_at(name.rfind('.').filter(|at| *at > 0).unwrap_or(name.len()))
}

/// The navigation document without the landmarks that are lost, if it has any.
fn without_landmarks(source: &str, is_lost: impl Fn(&str) -> bool) -> Option<String> {
    let document = parse(source).ok()?;
    let landmarks = elements(document.root_element(), "nav").find(|nav| {
        let is_type = |name: &str, value: &str| {
            name == "type" && value.split_whitespace().any(|it| it == "landmarks")
        };
        nav.attributes().any(|attribute| is_type(attribute.name(), attribute.value()))
    })?;
    let leads_nowhere = |entry: &roxmltree::Node| {
        elements(*entry, "a").any(|link| link.attribute("href").is_some_and(&is_lost))
    };
    let (lost, left): (Vec<_>, Vec<_>) =
        elements(landmarks, "li").partition(|entry| leads_nowhere(entry));
    if lost.is_empty() {
        return None;
    }
    // A list may not be empty.
    let lost = if left.is_empty() { vec![landmarks] } else { lost };
    let gone = |node: roxmltree::Node| (opf::with_space(source, node.range()), String::new());
    Some(splice(source, lost.into_iter().map(gone).collect()))
}

const BLANK_DRAWING: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<svg xmlns="http://www.w3.org/2000/svg" version="1.1" viewBox="0 0 100 100">
</svg>
"#;

/// These are Sigil's.
pub(crate) const BLANK_CHAPTER_2: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.1//EN"
  "http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd">

<html xmlns="http://www.w3.org/1999/xhtml">
<head>
  <title></title>
</head>

<body>
  <p>&nbsp;</p>
</body>
</html>
"#;
pub(crate) const BLANK_CHAPTER_3: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>

<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<head>
  <title></title>
</head>

<body>
  <p>&#160;</p>
</body>
</html>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    const OPF: &str = r#"<package version="3.0" unique-identifier="i"><metadata>
  <identifier id="i">um livro</identifier></metadata>
<manifest>
  <item id="n" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
  <item id="a" href="Texto/a.xhtml" media-type="application/xhtml+xml"/>
  <item id="b" href="Texto/b%20b.xhtml" media-type="application/xhtml+xml"/>
  <item id="e" href="e.css" media-type="text/css"/>
  <item id="f" href="Fig/f.png" media-type="image/png"/>
  <item id="t" href="Fontes/t.ttf" media-type="font/ttf"/>
</manifest>
<spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#;

    const NAV: &str = r#"<nav xmlns:epub="e" epub:type="toc"><li><a href="Texto/a.xhtml#x">A</a></li></nav>
<nav xmlns:epub="e" epub:type="landmarks"><ol>
  <li><a href="Texto/a.xhtml">A</a></li>
  <li><a href="Texto/b%20b.xhtml">B</a></li>
</ol></nav>"#;

    fn book() -> Book {
        let nav = format!("<html>{NAV}</html>");
        let files = [
            ("mimetype", "application/epub+zip"),
            (
                "META-INF/container.xml",
                "<container><rootfile full-path='O/livro.opf'/></container>",
            ),
            ("O/livro.opf", OPF),
            ("O/nav.xhtml", nav.as_str()),
            (
                "O/Texto/a.xhtml",
                "<link href='../e.css'/><a href='b%20b.xhtml#n'>b</a><a href='#x'/>\
                 <img src='../Fig/f.png'/><a href='http://a/b.xhtml'/>",
            ),
            ("O/Texto/b b.xhtml", "<a href='a.xhtml'>a</a><a href='b%20b.xhtml#m'/>"),
            ("O/e.css", "p{background:url(Fig/f.png)} @font-face{src:url('Fontes/t.ttf')}"),
            ("O/Fig/f.png", "png"),
            ("O/Fontes/t.ttf", "uma fonte"),
        ];
        Book::new(files.map(|(path, data)| (path.into(), data.into())).into())
    }

    fn moved(from: &str, to: &str) -> BTreeMap<String, String> {
        [(from.to_string(), to.to_string())].into()
    }

    /// Where every link of the book leads, to compare books by.
    fn targets(book: &Book) -> Vec<(String, Vec<Option<String>>)> {
        let of = |path: &str| {
            let language = book.language(path)?;
            let is_outside = path.starts_with("META-INF/");
            let folder = if is_outside { "" } else { path::folder(path) };
            let links = links::links(&book.text(path)?, language).into_iter();
            Some(links.map(|link| path::resolve(folder, &link.address)).collect())
        };
        book.paths().filter_map(|path| Some((path.to_string(), of(path)?))).collect()
    }

    #[test]
    fn a_renamed_file_takes_the_links_to_it_and_nothing_else_changes() {
        let mut book = book();
        book.move_files(&moved("O/Texto/b b.xhtml", "O/Texto/capítulo.xhtml")).unwrap();
        assert!(!book.contains("O/Texto/b b.xhtml"));
        assert_eq!(
            book.text("O/Texto/a.xhtml").unwrap(),
            "<link href='../e.css'/><a href='cap%C3%ADtulo.xhtml#n'>b</a><a href='#x'/>\
             <img src='../Fig/f.png'/><a href='http://a/b.xhtml'/>"
        );
        assert_eq!(
            book.text("O/Texto/capítulo.xhtml").unwrap(),
            "<a href='a.xhtml'>a</a><a href='cap%C3%ADtulo.xhtml#m'/>"
        );
        let opf = OPF.replace("b%20b", "cap%C3%ADtulo");
        assert_eq!(book.text("O/livro.opf").unwrap(), opf);
        assert_eq!(book.package().spine[1], "O/Texto/capítulo.xhtml");
        // The style sheet has no link to it, so it is as it came.
        assert!(book.files["O/e.css"].edited.is_none() && book.is_modified());
    }

    #[test]
    fn every_link_leads_to_the_same_file_wherever_it_goes() {
        let mut book = book();
        let before = targets(&book);
        // The package document too, and two files that trade names.
        let moves = BTreeMap::from([
            ("O/livro.opf", "P & Q/x/livro.opf"),
            ("O/Texto/a.xhtml", "O/Texto/b b.xhtml"),
            ("O/Texto/b b.xhtml", "O/Texto/a.xhtml"),
            ("O/e.css", "e.css"),
            ("O/Fig/f.png", "O/Texto/f.png"),
            ("O/Fontes/t.ttf", "O/Fontes/T.ttf"),
        ]);
        let named = |(from, to): (&&str, &&str)| (from.to_string(), to.to_string());
        let moves: BTreeMap<String, String> = moves.iter().map(named).collect();
        book.move_files(&moves).unwrap();
        let now = |path: String| moves.get(&path).cloned().unwrap_or(path);
        let mut expected: Vec<_> = before
            .into_iter()
            .map(|(path, targets)| {
                (now(path), targets.into_iter().map(|target| target.map(now)).collect::<Vec<_>>())
            })
            .collect();
        expected.sort();
        assert_eq!(targets(&book), expected);
        assert_eq!((book.opf(), book.problem()), (Some("P & Q/x/livro.opf"), None));
        assert_eq!(book.package().spine, ["O/Texto/b b.xhtml", "O/Texto/a.xhtml"]);
        // It is found again from the container.
        let files = book.files.iter().map(|(path, file)| (path.clone(), file.bytes().to_vec()));
        assert_eq!(Book::new(files.collect()).opf(), Some("P & Q/x/livro.opf"));
    }

    #[test]
    fn a_name_that_cannot_be_is_refused_and_nothing_changes() {
        let mut book = book();
        let from = "O/Texto/a.xhtml";
        for (to, refusal) in [
            ("O/Texto/B B.xhtml", Refusal::Taken("B B.xhtml".into())),
            ("O/Texto/", Refusal::EmptyName),
            ("O/Texto/a?.xhtml", Refusal::Letter('?')),
            ("META-INF/a.xhtml", Refusal::Folder("META-INF/".into())),
            ("../a.xhtml", Refusal::Folder("../".into())),
            ("O//a.xhtml", Refusal::Folder("O//".into())),
        ] {
            assert_eq!(book.move_files(&moved(from, to)), Err(refusal));
        }
        let container = moved("META-INF/container.xml", "container.xml");
        assert!(matches!(book.move_files(&container), Err(Refusal::Fixed(_))));
        assert!(!book.is_modified());
        // The same name in other letters is no other file.
        book.move_files(&moved(from, "O/Texto/A.xhtml")).unwrap();
        book.set_text("O/livro.opf", "<package>");
        let refused = book.move_files(&moved("O/Texto/A.xhtml", from));
        assert!(matches!(refused, Err(Refusal::Package(_))));
    }

    #[test]
    fn files_are_named_together() {
        let paths = ["O/a.xhtml", "O/b.htm"].map(String::from);
        let names = |name| renamed(&paths, name).into_values().collect::<Vec<_>>();
        assert_eq!(names("Parte09"), ["O/Parte09.xhtml", "O/Parte10.htm"]);
        assert_eq!(names("x.html"), ["O/x0001.html", "O/x0002.html"]);
        assert_eq!(names(".html"), ["O/a.html", "O/b.html"]);
        assert_eq!(renamed(&paths[..1], " c ")["O/a.xhtml"], "O/c.xhtml");
        assert_eq!(renamed(&paths[..1], "c.d.html")["O/a.xhtml"], "O/c.d.html");
        assert_eq!(renamed(&paths[..1], "")["O/a.xhtml"], "O/");
        assert_eq!(check_folder(" O/x/ ").unwrap(), "O/x/");
        assert_eq!(check_folder("").unwrap(), "");
    }

    #[test]
    fn a_new_file_goes_where_the_others_are_and_after_the_present_one() {
        let mut book = book();
        let chapter = book.add_blank(Kind::Chapter, Some("O/Texto/a.xhtml")).unwrap();
        assert_eq!(chapter, "O/Texto/Section0001.xhtml");
        assert_eq!(book.package().spine[1], chapter);
        assert!(parse(&book.text(&chapter).unwrap()).is_ok());
        let second = book.add_blank(Kind::Chapter, None).unwrap();
        assert_eq!((second.as_str(), book.package().spine.len()), ("O/Texto/Section0002.xhtml", 4));
        assert_eq!(book.add_blank(Kind::Style, None).unwrap(), "O/Style0001.css");
        assert_eq!(book.add_blank(Kind::Drawing, None).unwrap(), "O/Fig/Image0001.svg");
        // There is none yet.
        assert_eq!(book.add_blank(Kind::Script, None).unwrap(), "O/Misc/Script0001.js");
        let copy = book.add_copy("O/Texto/b b.xhtml").unwrap();
        assert_eq!(copy, "O/Texto/b b0001.xhtml");
        assert_eq!(book.text(&copy), book.text("O/Texto/b b.xhtml"));
        assert_eq!(book.package().spine[3], copy);
        assert_eq!(book.media_type("O/Misc/Script0001.js"), "text/javascript");
        assert_eq!(book.problem(), None);
    }

    #[test]
    fn a_file_is_taken_out_with_what_is_said_of_it() {
        let mut book = book();
        let gone = ["O/Texto/b b.xhtml".to_string(), "O/Fig/f.png".into()];
        assert_eq!(book.linking_to(&gone), ["O/Texto/a.xhtml", "O/e.css"]);
        book.remove(&gone).unwrap();
        assert_eq!(book.package().spine, ["O/Texto/a.xhtml"]);
        assert!(
            gone.iter().all(|path| !book.contains(path) && book.package().item(path).is_none())
        );
        let nav = book.text("O/nav.xhtml").unwrap();
        assert!(!nav.contains("b%20b") && nav.matches("Texto/a.xhtml").count() == 2, "{nav}");
        for (path, refusal) in [
            ("O/nav.xhtml", Refusal::Navigation),
            ("O/livro.opf", Refusal::Fixed("O/livro.opf".into())),
            ("mimetype", Refusal::Fixed("mimetype".into())),
        ] {
            assert_eq!(book.remove(&[path.into()]), Err(refusal));
        }
        // The last landmark takes its list with it.
        book.remove(&["O/Texto/a.xhtml".into()]).unwrap();
        assert!(!book.text("O/nav.xhtml").unwrap().contains("landmarks"));
    }

    #[test]
    fn the_last_chapter_and_the_contents_of_an_older_book_stay() {
        let opf = "<package version='2.0'><manifest><item id='a' href='a.xhtml'/>\
            <item id='n' href='toc.ncx'/></manifest><spine toc='n'/></package>";
        let files = [("a.opf", opf), ("a.xhtml", "<p/>"), ("toc.ncx", "<ncx/>")];
        let mut book = Book::new(files.map(|(path, data)| (path.into(), data.into())).into());
        assert_eq!(book.remove(&["a.xhtml".into()]), Err(Refusal::LastChapter));
        assert_eq!(book.remove(&["toc.ncx".into()]), Err(Refusal::Contents));
    }

    #[test]
    fn a_hidden_font_is_seen_here_and_hidden_on_disk() {
        let font = "O/Fontes/t.ttf";
        let packed = |book: &Book| {
            let files = book.packed().unwrap().into_iter();
            files.map(|(path, data)| (path, data.to_vec())).collect::<BTreeMap<_, _>>()
        };
        for hiding in [Hiding::Idpf, Hiding::Adobe] {
            let mut book = book();
            book.hide(font, Some(hiding)).unwrap();
            assert!(book.is_modified() && book.problem().is_none());
            let on_disk = packed(&book);
            assert_ne!(on_disk[font], b"uma fonte");
            let mut again = Book::new(on_disk.clone());
            assert_eq!(&*again.bytes(font).unwrap(), b"uma fonte");
            assert_eq!(again.hiding(font), Some(hiding));
            assert!(!again.contains(archive::ENCRYPTION) && !again.is_modified());
            assert_eq!(packed(&again), on_disk);
            again.move_files(&moved(font, "O/outra.ttf")).unwrap();
            let moved = Book::new(packed(&again));
            assert_eq!(&*moved.bytes("O/outra.ttf").unwrap(), b"uma fonte");
            again.hide("O/outra.ttf", None).unwrap();
            assert_eq!(packed(&again)["O/outra.ttf"], b"uma fonte");
            assert!(!packed(&again).contains_key(archive::ENCRYPTION));
        }
    }

    #[test]
    fn a_font_hidden_with_a_lost_key_is_kept_as_it_came() {
        let mut files: BTreeMap<String, Vec<u8>> = [
            ("a.opf".to_string(), OPF.replace("um livro", "").into_bytes()),
            ("t.ttf".to_string(), b"misturada".to_vec()),
        ]
        .into();
        let hidden = BTreeMap::from([("t.ttf".to_string(), Hiding::Idpf)]);
        files.insert(archive::ENCRYPTION.into(), fonts::write(&hidden).into_bytes());
        let mut book = Book::new(files.clone());
        assert_eq!(book.hiding("t.ttf"), None);
        assert_eq!(book.hide("t.ttf", Some(Hiding::Idpf)), Err(Refusal::Identifier));
        // The one that says it is hidden still follows it.
        book.move_files(&moved("t.ttf", "Fontes/t.ttf")).unwrap();
        let encryption = book.text(archive::ENCRYPTION).unwrap();
        assert!(encryption.contains("URI=\"Fontes/t.ttf\""), "{encryption}");
    }

    #[test]
    fn the_chapters_are_read_in_the_order_given() {
        let mut book = book();
        let order = ["O/Texto/b b.xhtml", "O/nav.xhtml", "O/Texto/a.xhtml"].map(String::from);
        book.reorder(&order).unwrap();
        assert_eq!(book.package().spine, order);
        let revision = book.revision();
        book.reorder(&order).unwrap();
        assert_eq!(book.revision(), revision);
    }
}
