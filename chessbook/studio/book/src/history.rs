//! The checkpoints of a book: how it was each time the user asked to have it
//! kept. They are the ones of Sigil, in its own repositories, so that both
//! programs have the same.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use time::{OffsetDateTime, UtcOffset};

use crate::diff::count;
use crate::fonts::uuid;
use crate::git::{Files, Id, Kind, Repo};
use crate::{Book, File, Refusal, archive, create, opf, package, text};

/// Who Sigil says made them.
const AUTHOR: &str = "Sigil <sigil@sigil-ebook.com>";

/// What Sigil has git leave alone in its folders.
const IGNORED: &str = ".DS_Store\n*~\n*.orig\n*.bak\n.bookinfo\n.gitignore\n.gitattributes\n";
const ATTRIBUTES: &str = ".git export-ignore\n.gitattributes export-ignore\n\
                          .gitignore export-ignore\n.bookinfo export-ignore\n";

/// What Sigil leaves out of a book that comes back: its fonts are kept as they
/// are, with nothing hidden.
const LEFT_OUT: [&str; 5] =
    ["encryption.xml", "rights.xml", ".gitignore", ".gitattributes", ".bookinfo"];

/// The files of a book as they were, by their paths.
pub type Kept = BTreeMap<String, Vec<u8>>;

#[derive(Clone, Debug, PartialEq)]
pub struct Checkpoint {
    /// Such as `V0001`.
    pub name: String,
    pub description: String,
    /// In the hour of the place it was made in.
    pub date: String,
}

/// The checkpoints of one book.
pub struct History {
    folder: PathBuf,
    id: String,
}

/// A book there are checkpoints of.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub id: String,
    pub file: String,
    pub title: String,
    pub modified: String,
    /// The last checkpoint.
    pub last: String,
}

/// What is not the same in a checkpoint and in the book.
#[derive(Debug, Default, PartialEq)]
pub struct Differences {
    pub only_old: Vec<String>,
    pub only_new: Vec<String>,
    pub changed: Vec<String>,
}

/// What a commit or a tag says, line by line and then in words.
struct Said {
    lines: Vec<(String, String)>,
    text: String,
}

impl Said {
    fn read(data: &[u8]) -> Said {
        let data = String::from_utf8_lossy(data);
        let (head, text) = data.split_once("\n\n").unwrap_or((&data, ""));
        let line = |line: &str| {
            let (name, value) = line.split_once(' ')?;
            Some((name.to_string(), value.to_string()))
        };
        Said { lines: head.lines().filter_map(line).collect(), text: text.trim_end().to_string() }
    }

    fn get(&self, name: &str) -> &str {
        self.lines.iter().find(|(own, _)| own == name).map_or("", |(_, value)| value)
    }

    fn id(&self, name: &str) -> Option<Id> {
        Id::read(self.get(name))
    }

    /// When whoever is named here did it.
    fn date(&self, name: &str) -> String {
        let mut words = self.get(name).rsplit(' ');
        let zone = words.next().unwrap_or_default();
        let time = words.next().and_then(|time| time.parse().ok());
        time.and_then(|time| date(time, zone)).unwrap_or_default()
    }
}

/// `2026-12-27 10:20:30 -0300`
fn date(time: i64, zone: &str) -> Option<String> {
    let number = |range| zone.get(range).and_then(|it: &str| it.parse::<i32>().ok());
    let minutes = number(1..3).unwrap_or(0) * 60 + number(3..5).unwrap_or(0);
    let seconds = if zone.starts_with('-') { -minutes * 60 } else { minutes * 60 };
    let place = UtcOffset::from_whole_seconds(seconds).ok()?;
    let there = OffsetDateTime::from_unix_timestamp(time).ok()?.checked_to_offset(place)?;
    let (hour, minute, second) = there.to_hms();
    Some(format!("{} {hour:02}:{minute:02}:{second:02} {zone}", there.date()))
}

/// Now, as git writes it.
fn now() -> String {
    let now = OffsetDateTime::now_utc();
    // Some systems do not tell it to a program with threads.
    let minutes = UtcOffset::current_local_offset().map_or(0, UtcOffset::whole_minutes);
    let sign = if minutes < 0 { '-' } else { '+' };
    let minutes = minutes.abs();
    format!("{} {sign}{:02}{:02}", now.unix_timestamp(), minutes / 60, minutes % 60)
}

/// The books there are checkpoints of, in the folder of all of them.
pub fn known(folder: &Path) -> Vec<Known> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut known: Vec<Known> = entries
        .filter_map(|entry| {
            let id = entry.file_name().to_str()?.strip_prefix("epub_")?.to_string();
            let info = fs::read(entry.path().join(".bookinfo")).ok()?;
            let info = String::from_utf8_lossy(&info).into_owned();
            let mut lines = info.lines().map(str::to_string);
            let mut next = || lines.next().unwrap_or_default();
            Some(Known { id, file: next(), title: next(), modified: next(), last: next() })
        })
        .collect();
    known.sort_by(|one, other| (&one.file, &one.id).cmp(&(&other.file, &other.id)));
    known
}

impl History {
    /// Of the book with this identifier, among the ones in a folder.
    pub fn new(folder: &Path, id: &str) -> History {
        History { folder: folder.join(format!("epub_{id}")), id: id.to_string() }
    }

    fn open(&self) -> Result<Option<Repo>, String> {
        Repo::exists(&self.folder).then(|| Repo::open(&self.folder)).transpose()
    }

    fn repo(&self) -> Result<Repo, String> {
        self.open()?.ok_or_else(|| format!("{}: no checkpoints", self.folder.display()))
    }

    /// In the order they were made.
    pub fn checkpoints(&self) -> Result<Vec<Checkpoint>, String> {
        let Some(repo) = self.open()? else { return Ok(Vec::new()) };
        let tags = repo.tags()?.into_iter();
        tags.map(|(name, id)| {
            let (kind, data) = repo.read(id)?;
            let said = Said::read(&data);
            let who = if kind == Kind::Tag { "tagger" } else { "author" };
            Ok(Checkpoint { name, date: said.date(who), description: said.text })
        })
        .collect()
    }

    /// Keeps the book as it is now, and gives the name of the checkpoint.
    /// `file` is what the book is called on disk.
    pub fn save(&self, book: &Book, file: &str) -> Result<String, String> {
        let present = self.open()?;
        let is_first = present.is_none();
        let repo = match present {
            Some(repo) => repo,
            None => Repo::create(&self.folder)?,
        };
        if is_first {
            repo.write_beside(".gitignore", IGNORED)?;
            repo.write_beside(".gitattributes", ATTRIBUTES)?;
        }
        let mut data: BTreeMap<&str, std::sync::Arc<[u8]>> =
            book.paths().filter_map(|path| Some((path, book.bytes(path)?))).collect();
        data.insert(archive::MIMETYPE, (*b"application/epub+zip").into());
        let mut files = Files::new();
        for (path, data) in &data {
            files.insert(path.to_string(), repo.write(Kind::Blob, data)?);
        }
        let head = repo.head()?;
        let old = match head {
            Some(head) => repo.files(tree(&repo, head)?)?,
            None => Files::new(),
        };
        let tags = repo.tags()?;
        let is_free = |number: &usize| !tags.contains_key(&format!("V{number:04}"));
        let number = (tags.len() + 1..).find(is_free).unwrap_or_default();
        let name = format!("V{number:04}");
        let (title, description) = if is_first {
            ("Initial Commit".to_string(), "First Tag".to_string())
        } else {
            (format!("updating to {name}"), format!("Tag: {name}"))
        };
        let now = now();
        let mut commit = format!("tree {}\n", repo.write_tree(&files)?);
        if let Some(head) = head {
            let _ = writeln!(commit, "parent {head}");
        }
        let _ = write!(commit, "author {AUTHOR} {now}\ncommitter {AUTHOR} {now}\n\n{title}\n");
        let commit = repo.write(Kind::Commit, commit.as_bytes())?;
        let tag = format!(
            "object {commit}\ntype commit\ntag {name}\ntagger {AUTHOR} {now}\n\n{description}\n"
        );
        let tag = repo.write(Kind::Tag, tag.as_bytes())?;
        // Only now is what there was no longer what counts.
        repo.check_out(&old, &files, |path| data.get(path).map_or(&[], |data| data))?;
        repo.set_head(commit)?;
        repo.set_tag(&name, tag)?;
        let title = book.package().title.replace(['\r', '\n'], " ");
        let file = file.replace(['\r', '\n'], " ");
        let info = format!("{file}\n{title}\n{}\n{name}\n{}\n", create::now(), self.id);
        repo.write_beside(".bookinfo", &info)?;
        Ok(name)
    }

    /// The commit a checkpoint is of.
    fn commit(repo: &Repo, name: &str) -> Result<Id, String> {
        let id = *repo.tags()?.get(name).ok_or_else(|| format!("{name}: no such checkpoint"))?;
        Ok(match repo.read(id)? {
            (Kind::Tag, data) => {
                Said::read(&data).id("object").ok_or_else(|| format!("{name}: damaged"))?
            }
            _ => id,
        })
    }

    /// The book as it was.
    pub fn files(&self, name: &str) -> Result<Kept, String> {
        let repo = self.repo()?;
        let files = repo.files(tree(&repo, History::commit(&repo, name)?)?)?;
        let is_kept = |path: &str| !LEFT_OUT.contains(&path.rsplit('/').next().unwrap_or_default());
        files
            .into_iter()
            .filter(|(path, _)| is_kept(path))
            .map(|(path, id)| Ok((path, repo.read_as(id, Kind::Blob)?)))
            .collect()
    }

    /// Says something else of a checkpoint. When it was made stays.
    pub fn describe(&self, name: &str, description: &str) -> Result<(), String> {
        let repo = self.repo()?;
        let id = *repo.tags()?.get(name).ok_or_else(|| format!("{name}: no such checkpoint"))?;
        let (kind, data) = repo.read(id)?;
        let head = if kind == Kind::Tag {
            let data = String::from_utf8_lossy(&data).into_owned();
            data.split("\n\n").next().unwrap_or_default().to_string()
        } else {
            // It was only a name, with nothing to say of itself.
            let said = Said::read(&data);
            format!("object {id}\ntype commit\ntag {name}\ntagger {}", said.get("committer"))
        };
        let tag = format!("{head}\n\n{}\n", description.trim());
        repo.set_tag(name, repo.write(Kind::Tag, tag.as_bytes())?)
    }

    /// Everything that was kept, the last first, with the files that changed.
    pub fn log(&self) -> Result<String, String> {
        let repo = self.repo()?;
        let mut log = String::new();
        for Checkpoint { name, description, date } in self.checkpoints()?.iter().rev() {
            let _ = writeln!(log, "{name}  {date}\n    {}", description.replace('\n', "\n    "));
        }
        let mut next = repo.head()?;
        let mut present = match next {
            Some(id) => repo.files(tree(&repo, id)?)?,
            None => Files::new(),
        };
        while let Some(id) = next {
            let commit = Said::read(&repo.read_as(id, Kind::Commit)?);
            next = commit.id("parent");
            let before = match next {
                Some(id) => repo.files(tree(&repo, id)?)?,
                None => Files::new(),
            };
            let _ = writeln!(log, "\n{}\n{}  {}", "-".repeat(50), commit.date("author"), id);
            let _ = writeln!(log, "    {}\n", commit.text.replace('\n', "\n    "));
            changes(&repo, &before, &present, &mut log)?;
            present = before;
        }
        Ok(log)
    }

    /// Forgets every checkpoint of the book.
    pub fn remove(&self) -> Result<(), String> {
        let explain = |error: std::io::Error| format!("{}: {error}", self.folder.display());
        // Git writes what it keeps to be read only, which some systems take to
        // be a reason not to delete it.
        let mut ahead = vec![self.folder.clone()];
        while let Some(folder) = ahead.pop() {
            for entry in fs::read_dir(&folder).map_err(explain)?.flatten() {
                let Ok(kind) = entry.file_type() else { continue };
                if kind.is_dir() {
                    ahead.push(entry.path());
                } else if kind.is_file()
                    && let Ok(about) = entry.metadata()
                    && about.permissions().readonly()
                {
                    let mut permissions = about.permissions();
                    #[allow(clippy::permissions_set_readonly_false)]
                    permissions.set_readonly(false);
                    let _ = fs::set_permissions(entry.path(), permissions);
                }
            }
        }
        fs::remove_dir_all(&self.folder).map_err(explain)
    }
}

/// The files of a commit, as one tree.
fn tree(repo: &Repo, commit: Id) -> Result<Id, String> {
    let said = Said::read(&repo.read_as(commit, Kind::Commit)?);
    said.id("tree").ok_or_else(|| format!("{commit}: damaged"))
}

/// Writes what changed from some files to others.
fn changes(repo: &Repo, old: &Files, new: &Files, log: &mut String) -> Result<(), String> {
    let mut paths: Vec<&String> = old.keys().chain(new.keys()).collect();
    paths.sort_unstable();
    paths.dedup();
    for path in paths.into_iter().filter(|path| old.get(*path) != new.get(*path)) {
        let read = |files: &Files| match files.get(path) {
            Some(id) => repo.read_as(*id, Kind::Blob),
            None => Ok(Vec::new()),
        };
        let (before, now) = (read(old)?, read(new)?);
        let said = match (as_text(path, &before), as_text(path, &now)) {
            (Some(before), Some(now)) => {
                let (come, gone) = count(&before, &now);
                format!("+{come} -{gone}")
            }
            _ => format!("{} -> {} bytes", before.len(), now.len()),
        };
        let sign = match (old.contains_key(path), new.contains_key(path)) {
            (false, _) => "+",
            (_, false) => "-",
            _ => " ",
        };
        let _ = writeln!(log, "  {sign} {path}  {said}");
    }
    Ok(())
}

/// The text of a file, if it is one.
pub fn as_text(path: &str, data: &[u8]) -> Option<String> {
    let kind = crate::kind::Kind::of(path, None);
    use crate::kind::Kind::{Audio, Font, Image, Video};
    if matches!(kind, Audio | Font | Image | Video) || data.contains(&0) {
        return None;
    }
    text::decode(data)
}

impl Book {
    /// The identifier its checkpoints are kept by, if it has one.
    pub fn id(&self) -> Option<&str> {
        self.package().book_id.as_deref()
    }

    /// The same, giving it one if it has none.
    pub fn need_id(&mut self) -> Result<String, Refusal> {
        self.check_package()?;
        if self.id().is_none() {
            let new = ::uuid::Uuid::new_v4().to_string();
            let source = opf::identify(&self.opf_text(), &new).map_err(Refusal::Package)?;
            self.write_opf(source.ok_or(Refusal::Identifier)?);
            self.touch();
        }
        self.id().map(str::to_string).ok_or(Refusal::Identifier)
    }

    /// Has the book be as it was. What it hides of its fonts stays hidden.
    pub fn restore(&mut self, files: Kept) -> Result<(), Refusal> {
        if package::locate(&files).is_none() {
            return Err(Refusal::Package("no OPF".into()));
        }
        self.opf = package::locate(&files);
        let kept = self.files.remove(archive::ENCRYPTION);
        self.files = files
            .into_iter()
            .map(|(path, data)| (path, File { data: data.into(), edited: None }))
            .collect();
        if let Some(kept) = kept {
            // It is there only for what could not be brought back.
            self.files.insert(archive::ENCRYPTION.into(), kept);
        }
        let files = &self.files;
        self.hidden.retain(|path, _| files.contains_key(path));
        self.touch();
        Ok(())
    }

    /// What changed since the book was as `old`.
    pub fn differences(&self, old: &Kept) -> Differences {
        let mut differences = Differences::default();
        let is_kept = |path: &&str| !matches!(*path, archive::MIMETYPE | archive::ENCRYPTION);
        for path in old.keys().map(String::as_str).filter(is_kept) {
            let (before, now) = (&old[path], self.bytes(path));
            match now {
                None => differences.only_old.push(path.into()),
                Some(now) if *before == *now => {}
                Some(now) => {
                    // The ends of the lines are not the user's.
                    let text = as_text(path, before);
                    if text.is_none() || text != as_text(path, &now) {
                        differences.changed.push(path.into());
                    }
                }
            }
        }
        let new = self.paths().filter(is_kept).filter(|path| !old.contains_key(*path));
        differences.only_new = new.map(str::to_string).collect();
        differences
    }
}

/// An identifier as Sigil takes one to be a UUID, without what it may begin
/// with.
pub(crate) fn book_id(identifier: &str) -> Option<String> {
    let bare = identifier.trim().replace("urn:uuid:", "");
    let is_written =
        bare.len() == 36 && [8, 13, 18, 23].iter().all(|at| bare.as_bytes()[*at] == b'-');
    let digits = uuid(&bare).filter(|_| is_written)?;
    digits.bytes().any(|digit| digit != b'0').then_some(bare)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0a1b2c3d-0000-4000-8000-00000000000F";

    /// A folder that goes away with the test.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let name = format!("studio-history-{}-{name}", std::process::id());
            let path = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&path);
            Folder(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn book() -> Book {
        let opf = format!(
            "<package version='3.0' xmlns:dc='d'><metadata><dc:identifier>978-0</dc:identifier>\
             <dc:identifier>urn:uuid:{ID}</dc:identifier><dc:title>Um\nlivro</dc:title></metadata>\
             <manifest><item id='a' href='a.xhtml'/><item id='b' href='b.xhtml'/></manifest>\
             <spine><itemref idref='a'/></spine></package>"
        );
        let files: [(&str, &[u8]); 5] = [
            ("O/livro.opf", opf.as_bytes()),
            ("O/a.xhtml", b"<p>um</p>\r\n<p>dois</p>\r\n"),
            ("O/b.xhtml", b"<p>b</p>"),
            ("O/F/f.png", b"\x89PNG\0\xff"),
            ("mimetype", b"outro"),
        ];
        Book::new(files.map(|(path, data)| (path.into(), data.into())).into())
    }

    #[test]
    fn a_book_comes_back_as_it_was_kept() {
        let folder = Folder::new("volta");
        let mut book = book();
        assert_eq!(book.id(), Some(ID));
        let history = History::new(&folder.0, ID);
        assert_eq!(history.checkpoints().unwrap(), []);
        assert_eq!(history.save(&book, "livro").unwrap(), "V0001");
        book.set_text("O/a.xhtml", "<p>um</p>\n<p>três</p>\n");
        book.remove(&["O/b.xhtml".into()]).unwrap();
        assert_eq!(history.save(&book, "livro").unwrap(), "V0002");
        let kept = history.checkpoints().unwrap();
        let said: Vec<_> = kept.iter().map(|it| (&*it.name, &*it.description)).collect();
        assert_eq!(said, [("V0001", "First Tag"), ("V0002", "Tag: V0002")]);
        assert!(kept[0].date.starts_with("20"), "{}", kept[0].date);

        let old = history.files("V0001").unwrap();
        let differences = book.differences(&old);
        assert_eq!(differences.only_old, ["O/b.xhtml"]);
        assert_eq!(differences.changed, ["O/a.xhtml", "O/livro.opf"]);
        assert_eq!(book.differences(&history.files("V0002").unwrap()), Differences::default());

        book.restore(old).unwrap();
        assert!(book.is_modified() && book.contains("O/b.xhtml"));
        assert_eq!(&*book.bytes("O/a.xhtml").unwrap(), b"<p>um</p>\r\n<p>dois</p>\r\n");
        assert_eq!(book.package().spine, ["O/a.xhtml"]);
        assert!(history.files("V0009").is_err());
        // It only takes what is a book.
        assert!(book.restore(Kept::new()).is_err() && book.contains("O/b.xhtml"));
    }

    #[test]
    fn a_checkpoint_is_described_and_the_log_tells_what_changed() {
        let folder = Folder::new("registro");
        let mut book = book();
        let history = History::new(&folder.0, ID);
        history.save(&book, "livro").unwrap();
        let before = history.checkpoints().unwrap();
        history.describe("V0001", "antes da revisão\n").unwrap();
        let after = history.checkpoints().unwrap();
        assert_eq!((&*after[0].description, &after[0].date), ("antes da revisão", &before[0].date));
        assert!(history.files("V0001").unwrap().contains_key("O/a.xhtml"));
        assert!(history.describe("V0002", "x").is_err());
        book.set_text("O/a.xhtml", "<p>um</p>\n<p>três</p>\n<p/>\n");
        history.save(&book, "livro").unwrap();
        let log = history.log().unwrap();
        assert!(log.starts_with("V0002  20") && log.contains("\n    antes da revisão\n"), "{log}");
        assert!(log.contains("  O/a.xhtml  +2 -1\n"), "{log}");
        assert!(log.contains("+ O/F/f.png  0 -> 6 bytes\n"), "{log}");
        assert!(log.find("updating to V0002") < log.find("Initial Commit"));
    }

    #[test]
    fn the_books_there_are_checkpoints_of_are_known_and_forgotten() {
        let folder = Folder::new("lista");
        assert_eq!(known(&folder.0), []);
        let history = History::new(&folder.0, ID);
        history.save(&book(), "meu livro").unwrap();
        fs::create_dir_all(folder.0.join("tempwork")).unwrap();
        let known_now = known(&folder.0);
        assert_eq!(known_now.len(), 1);
        let Known { id, file, title, last, .. } = &known_now[0];
        assert_eq!([id, file, title, last], [ID, "meu livro", "Um livro", "V0001"]);
        history.remove().unwrap();
        assert_eq!(known(&folder.0), []);
        assert_eq!(history.checkpoints().unwrap(), []);
    }

    #[test]
    fn a_book_with_no_identifier_is_given_one() {
        let files = [
            (
                "livro.opf",
                "<package version='3.0' xmlns:dc='d'><metadata>\
             <dc:identifier>0a1b2c3d000040008000000000000000</dc:identifier></metadata></package>",
            ),
            ("a.xhtml", "<p/>"),
        ];
        let mut book = Book::new(files.map(|(path, data)| (path.into(), data.into())).into());
        assert_eq!(book.id(), None);
        let id = book.need_id().unwrap();
        assert_eq!((id.len(), book.id(), book.is_modified()), (36, Some(id.as_str()), true));
        assert_eq!(book.need_id().unwrap(), id);
        assert_eq!(book_id("00000000-0000-0000-0000-000000000000"), None);
    }

    #[test]
    fn a_date_is_told_in_the_hour_of_its_place() {
        assert_eq!(date(1_700_000_000, "-0330").unwrap(), "2023-11-14 18:43:20 -0330");
        assert_eq!(date(0, "+0000").unwrap(), "1970-01-01 00:00:00 +0000");
        assert_eq!(date(i64::MAX, "+0000"), None);
    }
}
