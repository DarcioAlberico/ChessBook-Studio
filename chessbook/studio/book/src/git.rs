//! As much of git as the checkpoints take: files kept by their content, and
//! names for how they were at some time. What it writes any git can read, and
//! it reads what git packed.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use sha1::{Digest, Sha1};

/// How far a chain of differences may go before it is taken for a circle.
const DEEPEST: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Id([u8; 20]);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    Commit,
    Tree,
    Blob,
    Tag,
}

const KINDS: [(Kind, &str); 4] =
    [(Kind::Commit, "commit"), (Kind::Tree, "tree"), (Kind::Blob, "blob"), (Kind::Tag, "tag")];

/// The files of a moment, by their paths.
pub(crate) type Files = BTreeMap<String, Id>;

pub(crate) struct Repo {
    /// Where the files are, with `.git` among them.
    folder: PathBuf,
    packs: OnceCell<Vec<Pack>>,
}

struct Pack {
    /// Where each object begins.
    places: BTreeMap<Id, usize>,
    data: Vec<u8>,
}

impl std::fmt::Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl std::fmt::Debug for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self}")
    }
}

impl Id {
    pub fn read(text: &str) -> Option<Id> {
        let text = text.trim();
        if text.len() != 40 || !text.is_ascii() {
            return None;
        }
        let mut id = [0; 20];
        for (at, byte) in id.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[at * 2..at * 2 + 2], 16).ok()?;
        }
        Some(Id(id))
    }

    fn of(kind: Kind, data: &[u8]) -> Id {
        let mut hash = Sha1::new();
        hash.update(header(kind, data.len()));
        hash.update(data);
        Id(hash.finalize().into())
    }

    fn at(data: &[u8], place: usize) -> Option<Id> {
        Some(Id(data.get(place..place + 20)?.try_into().ok()?))
    }
}

fn header(kind: Kind, length: usize) -> String {
    let name = KINDS.iter().find(|(it, _)| *it == kind).map_or("", |(_, name)| name);
    format!("{name} {length}\0")
}

fn explain(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |error| format!("{}: {error}", path.display())
}

/// Writes a file whole or not at all.
fn write_whole(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(explain(folder))?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let beside = path.with_file_name(name);
    let done = fs::write(&beside, data).and_then(|()| fs::rename(&beside, path));
    done.map_err(|error| {
        // The failure to report is the other one.
        let _ = fs::remove_file(&beside);
        explain(path)(error)
    })
}

/// Whether a file of this path stays inside a folder, and out of what is
/// git's.
fn is_inside(path: &str) -> bool {
    let is_good = |part: &str| {
        !matches!(part, "" | "." | "..")
            && !part.eq_ignore_ascii_case(".git")
            && !part.contains(['\\', ':', '\0'])
    };
    path.split('/').all(is_good)
}

impl Repo {
    /// Begins one in a folder, which is made for it.
    pub fn create(folder: &Path) -> Result<Repo, String> {
        let git = folder.join(".git");
        for name in ["objects/info", "objects/pack", "refs/heads", "refs/tags", "info"] {
            let path = git.join(name);
            fs::create_dir_all(&path).map_err(explain(&path))?;
        }
        let config = "[core]\n\trepositoryformatversion = 0\n\tfilemode = false\n\tbare = false\n\
                      \tautocrlf = false\n";
        write_whole(&git.join("config"), config.as_bytes())?;
        write_whole(&git.join("description"), b"Checkpoints of a book\n")?;
        // The last, for it is what makes it a repository.
        write_whole(&git.join("HEAD"), b"ref: refs/heads/master\n")?;
        Repo::open(folder)
    }

    pub fn exists(folder: &Path) -> bool {
        folder.join(".git/HEAD").is_file()
    }

    pub fn open(folder: &Path) -> Result<Repo, String> {
        let config = folder.join(".git/config");
        let said = fs::read_to_string(&config).map_err(explain(&config))?.to_lowercase();
        if said.contains("[extensions]") {
            return Err(format!("{}: unknown kind of repository", folder.display()));
        }
        Ok(Repo { folder: folder.to_path_buf(), packs: OnceCell::new() })
    }

    fn git(&self, name: &str) -> PathBuf {
        self.folder.join(".git").join(name)
    }

    fn damaged(&self, id: Id) -> String {
        format!("{}: the object {id} is missing or damaged", self.folder.display())
    }

    pub fn read(&self, id: Id) -> Result<(Kind, Vec<u8>), String> {
        let found = match self.read_loose(id)? {
            Some(found) => Some(found),
            None => self.packs()?.iter().find_map(|pack| {
                let place = *pack.places.get(&id)?;
                pack.read(place, self, 0)
            }),
        };
        // What is not what it was is not to go back into a book.
        found.filter(|(kind, data)| Id::of(*kind, data) == id).ok_or_else(|| self.damaged(id))
    }

    pub fn read_as(&self, id: Id, wanted: Kind) -> Result<Vec<u8>, String> {
        match self.read(id)? {
            (kind, data) if kind == wanted => Ok(data),
            _ => Err(self.damaged(id)),
        }
    }

    fn loose(&self, id: Id) -> PathBuf {
        let name = id.to_string();
        self.git("objects").join(&name[..2]).join(&name[2..])
    }

    fn read_loose(&self, id: Id) -> Result<Option<(Kind, Vec<u8>)>, String> {
        let path = self.loose(id);
        let packed = match fs::read(&path) {
            Ok(packed) => packed,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(explain(&path)(error)),
        };
        let mut whole = Vec::new();
        let read = ZlibDecoder::new(&packed[..]).read_to_end(&mut whole);
        read.map_err(|_| self.damaged(id))?;
        let end = whole.iter().position(|byte| *byte == 0).ok_or_else(|| self.damaged(id))?;
        let said = String::from_utf8_lossy(&whole[..end]).into_owned();
        let kind = said.split(' ').next().unwrap_or_default();
        let kind = KINDS.iter().find(|(_, name)| *name == kind).map(|(kind, _)| *kind);
        let kind = kind.ok_or_else(|| self.damaged(id))?;
        whole.drain(..=end);
        Ok(Some((kind, whole)))
    }

    fn packs(&self) -> Result<&[Pack], String> {
        if let Some(packs) = self.packs.get() {
            return Ok(packs);
        }
        let folder = self.git("objects/pack");
        let mut packs = Vec::new();
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|it| it == "idx") {
                let index = fs::read(&path).map_err(explain(&path))?;
                let places = places(&index)
                    .ok_or_else(|| format!("{}: unknown kind of index", path.display()))?;
                let path = path.with_extension("pack");
                packs.push(Pack { places, data: fs::read(&path).map_err(explain(&path))? });
            }
        }
        Ok(self.packs.get_or_init(|| packs))
    }

    pub fn write(&self, kind: Kind, data: &[u8]) -> Result<Id, String> {
        let id = Id::of(kind, data);
        let path = self.loose(id);
        if path.is_file() || self.packs()?.iter().any(|pack| pack.places.contains_key(&id)) {
            return Ok(id);
        }
        let mut packed = ZlibEncoder::new(Vec::new(), Compression::default());
        let done = packed
            .write_all(header(kind, data.len()).as_bytes())
            .and_then(|()| packed.write_all(data))
            .and_then(|()| packed.finish());
        write_whole(&path, &done.map_err(explain(&path))?)?;
        Ok(id)
    }

    /// What the names under `refs/` lead to, such as `tags/V0001`.
    fn refs(&self) -> Result<BTreeMap<String, Id>, String> {
        let mut found = BTreeMap::new();
        for line in fs::read_to_string(self.git("packed-refs")).unwrap_or_default().lines() {
            if let Some((id, name)) = line.split_once(' ')
                && let (Some(id), Some(name)) = (Id::read(id), name.trim().strip_prefix("refs/"))
            {
                found.insert(name.to_string(), id);
            }
        }
        let root = self.git("refs");
        let mut ahead = vec![(root.clone(), String::new())];
        while let Some((folder, start)) = ahead.pop() {
            for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
                let name = format!("{start}{}", entry.file_name().to_string_lossy());
                let path = entry.path();
                if path.is_dir() {
                    ahead.push((path, format!("{name}/")));
                } else if let Some(id) =
                    Id::read(&fs::read_to_string(&path).map_err(explain(&path))?)
                {
                    // It goes before the packed one.
                    found.insert(name, id);
                }
            }
        }
        Ok(found)
    }

    pub fn tags(&self) -> Result<BTreeMap<String, Id>, String> {
        let refs = self.refs()?.into_iter();
        Ok(refs
            .filter_map(|(name, id)| Some((name.strip_prefix("tags/")?.to_string(), id)))
            .collect())
    }

    pub fn set_tag(&self, name: &str, id: Id) -> Result<(), String> {
        write_whole(&self.git("refs/tags").join(name), format!("{id}\n").as_bytes())
    }

    /// The branch that is the present one, or the commit when there is none.
    fn head_name(&self) -> Result<Result<String, Id>, String> {
        let path = self.git("HEAD");
        let said = fs::read_to_string(&path).map_err(explain(&path))?;
        match said.trim().strip_prefix("ref:").map(|name| name.trim().strip_prefix("refs/")) {
            Some(Some(name)) if is_inside(name) => Ok(Ok(name.to_string())),
            None if Id::read(&said).is_some() => Id::read(&said).map(Err).ok_or_else(String::new),
            _ => Err(format!("{}: {}", path.display(), said.trim())),
        }
    }

    /// The last commit, if there is any.
    pub fn head(&self) -> Result<Option<Id>, String> {
        Ok(match self.head_name()? {
            Ok(name) => self.refs()?.get(&name).copied(),
            Err(id) => Some(id),
        })
    }

    pub fn set_head(&self, id: Id) -> Result<(), String> {
        let path = match self.head_name()? {
            Ok(name) => self.git("refs").join(name),
            Err(_) => self.git("HEAD"),
        };
        write_whole(&path, format!("{id}\n").as_bytes())
    }

    /// The files of a tree and of the ones in it.
    pub fn files(&self, tree: Id) -> Result<Files, String> {
        let mut files = Files::new();
        let mut ahead = vec![(tree, String::new())];
        while let Some((tree, folder)) = ahead.pop() {
            let data = self.read_as(tree, Kind::Tree)?;
            let mut rest = &data[..];
            while !rest.is_empty() {
                let entry = entry(rest).ok_or_else(|| self.damaged(tree))?;
                let path = format!("{folder}{}", entry.name);
                if entry.mode == "40000" {
                    ahead.push((entry.id, format!("{path}/")));
                } else if entry.mode.starts_with("100") {
                    files.insert(path, entry.id);
                }
                rest = &rest[entry.length..];
            }
        }
        Ok(files)
    }

    pub fn write_tree(&self, files: &Files) -> Result<Id, String> {
        let whole: Vec<(&str, Id)> = files.iter().map(|(path, id)| (path.as_str(), *id)).collect();
        self.write_folder(&whole)
    }

    /// Writes the tree of files whose paths begin in it.
    fn write_folder(&self, files: &[(&str, Id)]) -> Result<Id, String> {
        let mut folders: BTreeMap<&str, Vec<(&str, Id)>> = BTreeMap::new();
        // Git has a folder where its name with a "/" goes.
        let mut entries: BTreeMap<String, (&str, &str, Id)> = BTreeMap::new();
        for (path, id) in files {
            match path.split_once('/') {
                Some((folder, rest)) => folders.entry(folder).or_default().push((rest, *id)),
                None => {
                    entries.insert(path.to_string(), ("100644", path, *id));
                }
            }
        }
        for (name, inside) in folders {
            let id = self.write_folder(&inside)?;
            entries.insert(format!("{name}/"), ("40000", name, id));
        }
        let mut data = Vec::new();
        for (mode, name, id) in entries.into_values() {
            data.extend_from_slice(format!("{mode} {name}\0").as_bytes());
            data.extend_from_slice(&id.0);
        }
        self.write(Kind::Tree, &data)
    }

    /// Has the folder and the list of what is in it be these files, as after a
    /// checkout. `old` are the ones there were.
    pub fn check_out<'a>(
        &self,
        old: &Files,
        new: &Files,
        data: impl Fn(&str) -> &'a [u8],
    ) -> Result<(), String> {
        if let Some(path) = new.keys().find(|path| !is_inside(path)) {
            return Err(format!("{path}: not a path of a file"));
        }
        // Whoever has the list open is at work.
        let lock = self.git("index.lock");
        let open = fs::OpenOptions::new().write(true).create_new(true).open(&lock);
        let mut index = open.map_err(explain(&lock))?;
        let done = self
            .write_files(old, new, &data)
            .and_then(|()| index.write_all(&list(new, &data)).map_err(explain(&lock)));
        drop(index);
        let done = done.and_then(|()| fs::rename(&lock, self.git("index")).map_err(explain(&lock)));
        if done.is_err() {
            let _ = fs::remove_file(&lock);
        }
        done
    }

    fn write_files<'a>(
        &self,
        old: &Files,
        new: &Files,
        data: impl Fn(&str) -> &'a [u8],
    ) -> Result<(), String> {
        for path in old.keys().filter(|path| !new.contains_key(*path) && is_inside(path)) {
            let file = self.folder.join(path);
            match fs::remove_file(&file) {
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    return Err(explain(&file)(error));
                }
                _ => {}
            }
            // The folders that are left empty go too, and the others stay.
            let folders = Path::new(path).ancestors().skip(1);
            for folder in folders.filter(|it| !it.as_os_str().is_empty()) {
                if fs::remove_dir(self.folder.join(folder)).is_err() {
                    break;
                }
            }
        }
        for (path, id) in new {
            let file = self.folder.join(path);
            let is_long = |about: fs::Metadata| about.len() == data(path).len() as u64;
            // What was put there is still there, unless it was cut short.
            if old.get(path) == Some(id) && fs::metadata(&file).is_ok_and(is_long) {
                continue;
            }
            write_whole(&file, data(path))?;
        }
        Ok(())
    }

    /// Writes what is not git's beside the files.
    pub fn write_beside(&self, name: &str, text: &str) -> Result<(), String> {
        write_whole(&self.folder.join(name), text.as_bytes())
    }
}

struct Entry<'a> {
    mode: &'a str,
    name: &'a str,
    id: Id,
    length: usize,
}

/// The first entry of a tree.
fn entry(data: &[u8]) -> Option<Entry<'_>> {
    let end = data.iter().position(|byte| *byte == 0)?;
    let (mode, name) = std::str::from_utf8(&data[..end]).ok()?.split_once(' ')?;
    Some(Entry { mode, name, id: Id::at(data, end + 1)?, length: end + 21 })
}

/// The list git keeps of the files in the folder. It does not say when each
/// was written, for whoever reads it to look at the file itself.
fn list<'a>(files: &Files, data: &impl Fn(&str) -> &'a [u8]) -> Vec<u8> {
    let mut list = b"DIRC\0\0\0\x02".to_vec();
    list.extend((files.len() as u32).to_be_bytes());
    for (path, id) in files {
        let start = list.len();
        list.extend([0; 24]);
        list.extend(0o100_644_u32.to_be_bytes());
        list.extend([0; 8]);
        list.extend((data(path).len() as u32).to_be_bytes());
        list.extend(id.0);
        list.extend((path.len().min(0xFFF) as u16).to_be_bytes());
        list.extend(path.as_bytes());
        // Up to seven more, and always one.
        let length = (list.len() - start + 8) / 8 * 8;
        list.resize(start + length, 0);
    }
    let sum = Sha1::digest(&list);
    list.extend(sum);
    list
}

/// Where the objects of a pack begin, as its index says.
fn places(index: &[u8]) -> Option<BTreeMap<Id, usize>> {
    let number = |at: usize| {
        let bytes = index.get(at..at + 4)?.try_into().ok()?;
        usize::try_from(u32::from_be_bytes(bytes)).ok()
    };
    if !index.starts_with(b"\xFFtOc\0\0\0\x02") {
        return None;
    }
    let count = number(8 + 255 * 4)?;
    let ids = 8 + 256 * 4;
    let short = ids + count * 24;
    let long = short + count * 4;
    let place = |at: usize| {
        let place = number(short + at * 4)?;
        if place < 1 << 31 {
            return Some(place);
        }
        let at = long + (place - (1 << 31)) * 8;
        usize::try_from(((number(at)? as u64) << 32) | number(at + 4)? as u64).ok()
    };
    (0..count).map(|at| Some((Id::at(index, ids + at * 20)?, place(at)?))).collect()
}

impl Pack {
    fn read(&self, place: usize, repo: &Repo, depth: usize) -> Option<(Kind, Vec<u8>)> {
        if depth > DEEPEST {
            return None;
        }
        let mut at = place;
        let mut next = || {
            at += 1;
            self.data.get(at - 1).copied()
        };
        let mut byte = next()?;
        let kind = byte >> 4 & 7;
        let (mut length, mut shift) = (usize::from(byte & 15), 4);
        while byte & 0x80 != 0 {
            byte = next()?;
            length |= usize::from(byte & 0x7F).checked_shl(shift)?;
            shift += 7;
        }
        let whole = |at: usize| {
            let mut data = Vec::new();
            let rest = ZlibDecoder::new(self.data.get(at..)?);
            rest.take(length as u64 + 1).read_to_end(&mut data).ok()?;
            (data.len() == length).then_some(data)
        };
        let kind = match kind {
            1 => Kind::Commit,
            2 => Kind::Tree,
            3 => Kind::Blob,
            4 => Kind::Tag,
            // Written as what changes in another, by how far back it is or by
            // its id.
            6 => {
                let mut byte = next()?;
                let mut back = usize::from(byte & 0x7F);
                while byte & 0x80 != 0 {
                    byte = next()?;
                    back = (back.checked_add(1)?.checked_mul(128)?) | usize::from(byte & 0x7F);
                }
                let (kind, base) =
                    self.read(place.checked_sub(back).filter(|_| back > 0)?, repo, depth + 1)?;
                return Some((kind, changed(&base, &whole(at)?)?));
            }
            7 => {
                let id = Id::at(&self.data, at)?;
                let (kind, base) = match self.places.get(&id) {
                    Some(place) => self.read(*place, repo, depth + 1)?,
                    None => repo.read_loose(id).ok()??,
                };
                return Some((kind, changed(&base, &whole(at + 20)?)?));
            }
            _ => return None,
        };
        Some((kind, whole(at)?))
    }
}

/// What a text becomes with the changes said of it.
fn changed(base: &[u8], said: &[u8]) -> Option<Vec<u8>> {
    let mut bytes = said.iter().copied();
    let mut length = || {
        let (mut length, mut shift) = (0_usize, 0);
        loop {
            let byte = bytes.next()?;
            length |= usize::from(byte & 0x7F).checked_shl(shift)?;
            shift += 7;
            if byte & 0x80 == 0 {
                return Some(length);
            }
        }
    };
    if length()? != base.len() {
        return None;
    }
    let length = length()?;
    let mut new = Vec::new();
    while let Some(order) = bytes.next() {
        if order & 0x80 != 0 {
            // A stretch of the other, whose place and length leave out the
            // bytes that are zero.
            let mut number = |bits: std::ops::Range<u8>| {
                let mut number = 0;
                for (place, bit) in bits.enumerate() {
                    if order & (1 << bit) != 0 {
                        number |= usize::from(bytes.next()?) << (8 * place);
                    }
                }
                Some(number)
            };
            let start = number(0..4)?;
            let length = number(4..7)?;
            let length = if length == 0 { 0x10000 } else { length };
            new.extend_from_slice(base.get(start..start.checked_add(length)?)?);
        } else if order == 0 {
            return None;
        } else {
            let before = new.len();
            new.extend(bytes.by_ref().take(usize::from(order)));
            if new.len() - before != usize::from(order) {
                return None;
            }
        }
    }
    (new.len() == length).then_some(new)
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;

    /// A folder that goes away with the test.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let name = format!("studio-git-{}-{name}", std::process::id());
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

    #[test]
    fn an_object_has_the_id_git_gives_it() {
        assert_eq!(
            Id::of(Kind::Blob, b"hello\n").to_string(),
            "ce013625030ba8dba906f756967f9e9ca394464a"
        );
        assert_eq!(Id::of(Kind::Tree, b"").to_string(), "4b825dc642cb6eb9a060e54bf8d69288fbee4904");
        let id = Id::of(Kind::Blob, b"x");
        assert_eq!(Id::read(&format!("{id}\n")), Some(id));
        assert_eq!(Id::read("ref: refs/heads/a"), None);
        assert_eq!(Id::read(&"é".repeat(20)), None);
    }

    #[test]
    fn the_files_come_back_from_their_tree() {
        let folder = Folder::new("arvore");
        let repo = Repo::create(&folder.0).unwrap();
        let ids: Files = ["b.txt", "b/a.txt", "b/c/d.txt", "b-c", "é"]
            .into_iter()
            .map(|path| (path.to_string(), repo.write(Kind::Blob, path.as_bytes()).unwrap()))
            .collect();
        let tree = repo.write_tree(&ids).unwrap();
        assert_eq!(repo.files(tree).unwrap(), ids);
        let names: Vec<String> = {
            let data = repo.read_as(tree, Kind::Tree).unwrap();
            let (mut rest, mut names) = (&data[..], Vec::new());
            while let Some(entry) = entry(rest) {
                names.push(entry.name.to_string());
                rest = &rest[entry.length..];
            }
            names
        };
        // "b/" is between "b.txt" and what comes after.
        assert_eq!(names, ["b-c", "b.txt", "b", "é"]);
        let id = ids["b-c"];
        fs::write(repo.loose(id), b"estragado").unwrap();
        assert!(repo.read(id).unwrap_err().contains("damaged"));
    }

    #[test]
    fn the_folder_follows_and_nothing_goes_out_of_it() {
        let folder = Folder::new("pasta");
        let repo = Repo::create(&folder.0).unwrap();
        let of = |paths: &[&str]| -> Files {
            paths.iter().map(|path| (path.to_string(), Id::of(Kind::Blob, b"x"))).collect()
        };
        let (one, two) = (of(&["a/b/c", "d"]), of(&["a/e"]));
        repo.check_out(&Files::new(), &one, |_| b"x").unwrap();
        fs::write(folder.0.join("solto"), "").unwrap();
        repo.check_out(&one, &two, |_| b"x").unwrap();
        assert!(folder.0.join("a/e").is_file() && folder.0.join("solto").is_file());
        assert!(!folder.0.join("a/b").exists() && !folder.0.join("d").exists());
        for path in ["../fora", "a/../../fora", ".git/config", "a//b", "C:/x", "a\\..\\b", ""] {
            assert!(repo.check_out(&two, &of(&[path]), |_| b"x").is_err(), "{path}");
        }
        fs::write(folder.0.join(".git/index.lock"), "").unwrap();
        assert!(repo.check_out(&two, &one, |_| b"x").is_err());
        assert!(folder.0.join("a/e").is_file() && folder.0.join(".git/index.lock").is_file());
    }

    #[test]
    fn a_text_is_made_of_what_changes_in_another() {
        // Eight of the base from its fifth on, and "xy".
        let said = [12, 10, 0x91, 4, 8, 2, b'x', b'y'];
        assert_eq!(changed(b"abcdefghijkl", &said).unwrap(), b"efghijklxy");
        assert_eq!(changed(b"abc", &said), None);
        assert_eq!(changed(b"abcdefghijkl", &said[..6]), None);
        assert_eq!(changed(b"abcdefghijkl", &[12, 10, 0x91, 5, 8]), None);
    }

    /// Runs the real git, if this machine has it.
    fn git(folder: &Path, args: &[&str]) -> Option<String> {
        let mut git = std::process::Command::new("git");
        let git = git.arg("-C").arg(folder).args(args);
        let done = git.env("GIT_CONFIG_NOSYSTEM", "1").output().ok()?;
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        Some(String::from_utf8_lossy(&done.stdout).into_owned())
    }

    #[test]
    fn git_reads_what_is_written_and_what_it_packs_is_read() {
        let folder = Folder::new("real");
        let repo = Repo::create(&folder.0).unwrap();
        let texts: Vec<String> = (0..5)
            .map(|number| {
                let lines = (0..400).map(|line| format!("linha {line} {}\n", line * number / 390));
                lines.collect()
            })
            .collect();
        let mut old = Files::new();
        let mut parent = None;
        let mut commits = Vec::new();
        for text in &texts {
            let id = repo.write(Kind::Blob, text.as_bytes()).unwrap();
            let files: Files = [("a/é.txt".to_string(), id), ("z".to_string(), id)].into();
            repo.check_out(&old, &files, |_| text.as_bytes()).unwrap();
            let mut commit = format!("tree {}\n", repo.write_tree(&files).unwrap());
            if let Some(parent) = parent {
                let _ = writeln!(commit, "parent {parent}");
            }
            commit.push_str(
                "author A <a@b> 1700000000 -0300\ncommitter A <a@b> 1700000000 -0300\n\nx",
            );
            let id = repo.write(Kind::Commit, commit.as_bytes()).unwrap();
            repo.set_head(id).unwrap();
            (old, parent) = (files, Some(id));
            commits.push(id);
        }
        repo.set_tag("V0001", commits[0]).unwrap();
        let Some(said) = git(&folder.0, &["fsck", "--strict", "--full"]) else { return };
        assert_eq!(said, "");
        assert_eq!(git(&folder.0, &["status", "--porcelain"]).unwrap(), "");
        git(&folder.0, &["gc", "--quiet", "--prune=now"]).unwrap();
        assert!(!repo.loose(commits[0]).exists());
        let repo = Repo::open(&folder.0).unwrap();
        assert_eq!(repo.head().unwrap(), parent);
        assert_eq!(repo.tags().unwrap()["V0001"], commits[0]);
        for (commit, text) in commits.iter().zip(&texts) {
            let commit = String::from_utf8(repo.read_as(*commit, Kind::Commit).unwrap()).unwrap();
            let files = repo.files(Id::read(&commit[5..45]).unwrap()).unwrap();
            assert_eq!(repo.read(files["a/é.txt"]).unwrap().1, text.as_bytes());
        }
    }
}
