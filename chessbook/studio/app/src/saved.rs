//! The clips and the searches the user keeps, in groups. They are the ones of
//! Sigil, in its own files, so that both programs have the same.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::ini;
use crate::outline::{Item, Row, branch};
use crate::spelling::folder;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    Clips,
    Searches,
}

/// A clip, a search, or a group of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    pub name: String,
    pub is_group: bool,
    /// The text of a clip; what a search finds, what it puts there and its
    /// options.
    pub texts: [String; 3],
}

pub type Rows = Vec<Row<Saved>>;

impl Item for Saved {
    fn can_hold(&self) -> bool {
        self.is_group
    }
}

impl Shelf {
    fn file(self) -> &'static str {
        match self {
            Shelf::Clips => "sigil_clips_v6.ini",
            Shelf::Searches => "sigil_searches_v6.ini",
        }
    }

    fn section(self) -> &'static str {
        match self {
            Shelf::Clips => "clip_entries",
            Shelf::Searches => "search_entries",
        }
    }

    /// The names of the texts.
    fn keys(self) -> &'static [&'static str] {
        match self {
            Shelf::Clips => &["Text"],
            Shelf::Searches => &["Find", "Replace", "Controls"],
        }
    }

    /// What there is before the user has any.
    fn examples(self) -> &'static str {
        match self {
            Shelf::Clips => {
                include_str!("../../../../src/Resource_Files/examples/clip_entries.ini")
            }
            Shelf::Searches => {
                include_str!("../../../../src/Resource_Files/examples/search_entries.ini")
            }
        }
    }

    fn read(self, text: &str) -> Rows {
        let mut rows = Rows::new();
        for mut values in ini::read(text, self.section()) {
            let mut texts: [String; 3] = Default::default();
            for (text, key) in texts.iter_mut().zip(self.keys()) {
                *text = values.remove(*key).unwrap_or_default();
            }
            place(&mut rows, &values.remove("Name").unwrap_or_default(), texts);
        }
        rows
    }

    /// The rows as Sigil writes them, in the place of the ones in `text`.
    fn write(self, text: &str, rows: &Rows) -> String {
        let entries = named(rows);
        let entries: Vec<_> = entries
            .iter()
            .map(|(name, saved)| {
                let texts = self.keys().iter().copied().zip(saved.texts.iter().map(String::as_str));
                let texts = texts.filter(|_| !saved.is_group);
                std::iter::once(("Name", name.as_str())).chain(texts).collect()
            })
            .collect();
        ini::write(text, self.section(), &entries)
    }

    /// The rows of a file to import, by its extension.
    pub fn read_file(self, path: &Path) -> Result<Rows, String> {
        let explain = |error: std::io::Error| format!("{}: {error}", path.display());
        let data = std::fs::read(path).map_err(explain)?;
        let text = studio_book::text::decode(&data).unwrap_or_default();
        Ok(match separator(path) {
            Some(separator) => self.read_table(&text, separator),
            None => self.read(&text),
        })
    }

    pub fn write_file(self, path: &Path, rows: &Rows) -> Result<(), String> {
        let text = match separator(path) {
            Some(separator) => self.write_table(rows, separator),
            None => self.write("", rows),
        };
        std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
    }

    fn read_table(self, text: &str, separator: char) -> Rows {
        let mut rows = Rows::new();
        for (index, cells) in cells(text, separator).into_iter().enumerate() {
            let mut cells = cells.into_iter();
            let name = cells.next().filter(|name| !name.trim().is_empty());
            let mut texts: [String; 3] = Default::default();
            texts.iter_mut().take(self.keys().len()).zip(cells).for_each(|(text, it)| *text = it);
            place(&mut rows, &name.unwrap_or(format!("rep{:05}", index + 1)), texts);
        }
        rows
    }

    fn write_table(self, rows: &Rows, separator: char) -> String {
        let cell = |text: &str| {
            let is_quoted = separator == ',' && text.contains([',', '"', '\n']);
            if is_quoted { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_string() }
        };
        let line = |(name, saved): &(String, &Saved)| {
            let texts = saved.texts.iter().take(self.keys().len()).map(|text| cell(text));
            let cells = std::iter::once(cell(name)).chain(texts.filter(|_| !saved.is_group));
            cells.collect::<Vec<_>>().join(&separator.to_string()) + "\n"
        };
        named(rows).iter().map(line).collect()
    }
}

/// What separates the cells of a table, if the file is one.
fn separator(path: &Path) -> Option<char> {
    let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
    match extension.to_string_lossy().as_ref() {
        "csv" => Some(','),
        "txt" => Some('\t'),
        _ => None,
    }
}

/// The lines of a table, each with its cells. Only commas have quotes.
fn cells(text: &str, separator: char) -> Vec<Vec<String>> {
    let mut lines = vec![vec![String::new()]];
    let mut is_quoted = false;
    let mut letters = text.chars().filter(|letter| *letter != '\r').peekable();
    while let Some(letter) = letters.next() {
        let Some(line) = lines.last_mut() else { break };
        let Some(cell) = line.last_mut() else { break };
        if letter == '"' && separator == ',' {
            if letters.next_if_eq(&'"').is_some() {
                cell.push('"');
            } else {
                is_quoted = !is_quoted;
            }
        } else if is_quoted || letter != '\n' && letter != separator {
            cell.push(letter);
        } else if letter == separator {
            line.push(String::new());
        } else {
            lines.push(vec![String::new()]);
        }
    }
    lines.retain(|line| line.iter().any(|cell| !cell.trim().is_empty()));
    lines
}

/// Puts an entry where its name, such as `Group/Sub/name`, says. One whose name
/// ends in `/` is a group.
fn place(rows: &mut Rows, name: &str, texts: [String; 3]) {
    let mut names: Vec<&str> = name.split('/').filter(|name| !name.trim().is_empty()).collect();
    if names.len() > 1 {
        names.iter_mut().for_each(|name| *name = name.trim());
    }
    let own = if name.trim_end().ends_with('/') { None } else { names.pop() };
    let mut within = 0..rows.len();
    let mut depth = 0;
    for group in names {
        let found = within.clone().find(|at| {
            let Row { depth: own, item } = &rows[*at];
            *own == depth && item.is_group && item.name == group
        });
        within = match found {
            Some(at) => {
                let branch = branch(rows, at);
                branch.start + 1..branch.end
            }
            None => {
                let item = Saved { name: group.into(), is_group: true, ..Saved::default() };
                rows.insert(within.end, Row { depth, item });
                within.end + 1..within.end + 1
            }
        };
        depth += 1;
    }
    if let Some(name) = own {
        let item = Saved { name: name.into(), is_group: false, texts };
        rows.insert(within.end, Row { depth, item });
    }
}

/// The entries with their whole names, and the groups that have none.
pub fn named(rows: &Rows) -> Vec<(String, &Saved)> {
    let mut named = Vec::new();
    let mut groups: Vec<&str> = Vec::new();
    for (at, Row { depth, item }) in rows.iter().enumerate() {
        groups.truncate(*depth);
        let own = Some(item.name.trim()).filter(|name| !name.is_empty()).unwrap_or("?");
        let path: String = groups.iter().map(|group| format!("{group}/")).collect();
        if !item.is_group {
            named.push((format!("{path}{own}"), item));
        } else if branch(rows, at).len() == 1 {
            named.push((format!("{path}{own}/"), item));
        }
        groups.push(own);
    }
    named
}

/// One of the files, as it was last read.
pub struct Kept {
    shelf: Shelf,
    path: PathBuf,
    rows: Rows,
    /// What the file says. Nothing when there is none.
    text: Option<String>,
    /// When the file was written, as of the last look.
    seen: Option<Option<SystemTime>>,
}

impl Kept {
    fn new(shelf: Shelf, folder: &Path) -> Kept {
        let path = folder.join(shelf.file());
        Kept { shelf, path, rows: Rows::new(), text: None, seen: None }
    }

    fn file(&self) -> Result<Option<String>, String> {
        match std::fs::read(&self.path) {
            Ok(data) => Ok(Some(String::from_utf8_lossy(&data).into_owned())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("{}: {error}", self.path.display())),
        }
    }

    /// What there is now, even if Sigil wrote it a moment ago.
    pub fn rows(&mut self) -> Result<&Rows, String> {
        let written = std::fs::metadata(&self.path).and_then(|file| file.modified()).ok();
        if self.seen != Some(written) {
            self.text = self.file()?;
            self.rows = self.shelf.read(self.text.as_deref().unwrap_or_default());
            if self.rows.is_empty() {
                self.rows = self.shelf.read(self.shelf.examples());
            }
            self.seen = Some(written);
        }
        Ok(&self.rows)
    }

    /// Writes the rows, unless the file is no longer what it was when they were
    /// read. The next time it is taken to be known.
    pub fn save(&mut self, rows: Rows) -> Result<(), String> {
        let present = self.file()?;
        if present != self.text {
            self.text = present;
            return Err(CHANGED.into());
        }
        let text = self.shelf.write(present.as_deref().unwrap_or_default(), &rows);
        let explain = |error: std::io::Error| format!("{}: {error}", self.path.display());
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder).map_err(explain)?;
        }
        // The old one is whole until the new one is.
        let new = self.path.with_extension(format!("{}.new", std::process::id()));
        let written = std::fs::write(&new, &text).and_then(|()| std::fs::rename(&new, &self.path));
        if let Err(error) = written {
            let _ = std::fs::remove_file(&new);
            return Err(explain(error));
        }
        // It is read again, as any other change.
        (self.text, self.rows, self.seen) = (Some(text), rows, None);
        Ok(())
    }

    /// The name and the text of the clip in a row.
    pub fn at(&mut self, place: usize) -> Result<Option<(String, String)>, String> {
        let row = self.rows()?.get(place).filter(|row| !row.item.is_group);
        Ok(row.map(|row| (row.item.name.clone(), row.item.texts[0].clone())))
    }

    /// The one with a number, which only the ones out of the groups have.
    pub fn numbered(&mut self, number: usize) -> Result<Option<(String, String)>, String> {
        let rows = self.rows()?.iter();
        let mut own = rows.enumerate().filter(|(_, row)| row.depth == 0 && !row.item.is_group);
        let place = number.checked_sub(1).and_then(|before| Some(own.nth(before)?.0));
        place.map_or(Ok(None), |place| self.at(place))
    }
}

/// In English.
pub const CHANGED: &str = "Another program changed the file since it was read. Press OK again to \
                           write over what it did.";

pub struct Shelves {
    pub clips: Kept,
    pub searches: Kept,
}

impl Default for Shelves {
    fn default() -> Shelves {
        Shelves::new(&folder())
    }
}

impl Shelves {
    pub fn new(folder: &Path) -> Shelves {
        let kept = |shelf| Kept::new(shelf, folder);
        Shelves { clips: kept(Shelf::Clips), searches: kept(Shelf::Searches) }
    }

    pub fn of(&mut self, shelf: Shelf) -> &mut Kept {
        match shelf {
            Shelf::Clips => &mut self.clips,
            Shelf::Searches => &mut self.searches,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(rows: &Rows) -> String {
        let row = |Row { depth, item }: &Row<Saved>| {
            let mark = if item.is_group { "/" } else { "" };
            format!("{}{}{mark}", ".".repeat(*depth), item.name)
        };
        rows.iter().map(row).collect::<Vec<_>>().join(" ")
    }

    fn placed(names: &[&str]) -> Rows {
        let mut rows = Rows::new();
        for name in names {
            place(&mut rows, name, [format!("<{name}>"), String::new(), String::new()]);
        }
        rows
    }

    #[test]
    fn the_names_say_the_groups() {
        let rows = placed(&["A/b", "c", "A / D/e", "/A/f", "G/", "A/D//g", " x y"]);
        assert_eq!(show(&rows), "A/ .b .D/ ..e ..g .f c G/  x y");
        let names: Vec<_> = named(&rows).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["A/b", "A/D/e", "A/D/g", "A/f", "c", "G/", "x y"]);
    }

    #[test]
    fn the_entries_come_back_from_each_kind_of_file() {
        let mut rows = placed(&["A/b,c", "d", "E/"]);
        rows[1].item.texts = ["a \"b\",\n".into(), "\\1".into(), "RX DN AH".into()];
        let shelf = Shelf::Searches;
        assert_eq!(shelf.read(&shelf.write("", &rows)), rows);
        assert_eq!(shelf.read_table(&shelf.write_table(&rows, ','), ','), rows);
        rows[1].item.texts[0] = "a \"b\",".into();
        assert_eq!(shelf.read_table(&shelf.write_table(&rows, '\t'), '\t'), rows);
        // A list of what to find and to put there, with no names, as Sigil
        // takes it.
        let rows = shelf.read_table(",um,dois\r\n\r\nx,\"a,b\",c\"\"d\r\n", ',');
        assert_eq!(show(&rows), "rep00001 x");
        assert_eq!(rows[1].item.texts, ["a,b", "c\"d", ""]);
    }

    #[test]
    fn the_examples_of_sigil_are_read_whole() {
        let clips = Shelf::Clips.read(Shelf::Clips.examples());
        assert_eq!(named(&clips).len(), 22);
        assert_eq!(clips[1].item.texts[0], "<p>\\1</p>");
        let searches = Shelf::Searches.read(Shelf::Searches.examples());
        assert_eq!(named(&searches).len(), 32);
        assert_eq!(searches[1].item.texts[0], "([[:alpha:],])</p>\\s*<p\\b[^>]*>");
        assert_eq!(Shelf::Searches.read(&Shelf::Searches.write("", &searches)), searches);
    }

    #[test]
    fn what_another_program_wrote_is_not_lost() {
        let folder = std::env::temp_dir().join(format!("studio-{}-saved", std::process::id()));
        let mut kept = Kept::new(Shelf::Clips, &folder);
        // The examples are there before the file is.
        assert!(show(kept.rows().unwrap()).starts_with("Example Clips/"));
        assert_eq!(kept.save(placed(&["a"])), Ok(()));
        let file = folder.join(Shelf::Clips.file());
        let sigil = Shelf::Clips.write("[outra]\nx=1\n", &placed(&["b", "G/c", "d"]));
        std::fs::write(&file, &sigil).unwrap();
        assert_eq!(kept.save(placed(&["e"])), Err(CHANGED.into()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), sigil);
        kept.seen = None;
        assert_eq!(kept.numbered(2).unwrap().unwrap().0, "d");
        assert_eq!(kept.numbered(3), Ok(None));
        assert_eq!(kept.save(placed(&["e"])), Ok(()));
        assert!(std::fs::read_to_string(&file).unwrap().starts_with("[outra]\nx=1\n"));
        assert_eq!(show(kept.rows().unwrap()), "e");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
