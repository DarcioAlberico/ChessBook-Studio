//! The plugins of Sigil: which ones there are, what is said to one before it
//! runs, and what is done to the book with its answer.

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use roxmltree::Node;

use crate::check::misread;
use crate::files::{New, check_name};
use crate::tree::Tree;
use crate::{Book, File, Kind, Refusal, package, path, text};

/// Where they are, in the folder of the user.
const FOLDER: &str = "plugins";
/// What they keep for themselves, and where their images may be.
const KEPT: &str = "plugins_prefs";

const EPUB: &str = "application/epub+zip";
const OPF: &str = "application/oebps-package+xml";
const NCX: &str = "application/x-dtbncx+xml";

/// What a plugin is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Input,
    Output,
    Edit,
    Validation,
}

/// In the order they are listed.
pub const ROLES: [Role; 4] = [Role::Input, Role::Output, Role::Edit, Role::Validation];

impl Role {
    /// As plugins write it.
    pub fn code(self) -> &'static str {
        match self {
            Role::Input => "input",
            Role::Output => "output",
            Role::Edit => "edit",
            Role::Validation => "validation",
        }
    }

    /// In English.
    pub fn name(self) -> &'static str {
        match self {
            Role::Input => "Input",
            Role::Output => "Output",
            Role::Edit => "Edit",
            Role::Validation => "Validation",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plugin {
    pub name: String,
    pub author: String,
    pub description: String,
    pub role: Role,
    pub version: String,
    /// The Pythons it was written for.
    pub engine: String,
    /// Whether it runs without waiting for the user, and goes by itself after.
    pub starts_alone: bool,
    pub ends_alone: bool,
    pub folder: PathBuf,
}

/// Why a plugin was not added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfit {
    Unreadable,
    NotPlugin,
    Taken,
    Unsupported,
}

impl Unfit {
    /// In English.
    pub fn message(self) -> &'static str {
        match self {
            Unfit::Unreadable => "Error: Plugin Could Not be Unzipped.",
            Unfit::NotPlugin => "Error: Plugin not a valid Sigil plugin.",
            Unfit::Taken => "Warning: A plugin by that name already exists",
            Unfit::Unsupported => {
                "Error: Plugin plugin.xml is invalid or not supported on your operating system."
            }
        }
    }
}

/// The name of this system in the list a plugin may have of its own.
const SYSTEM: &str = if cfg!(windows) {
    "win"
} else if cfg!(target_os = "macos") {
    "osx"
} else {
    "unx"
};

impl Plugin {
    /// The plugin in a folder, if there is one that runs here.
    pub fn read(folder: &Path) -> Option<Plugin> {
        let source = text::decode(&fs::read(folder.join("plugin.xml")).ok()?)?;
        let document = package::parse(&source).ok()?;
        let all = |name: &'static str| {
            let nodes = document.descendants().filter(move |node| node.has_tag_name(name));
            nodes.map(|node| node.text().unwrap_or_default().trim().to_string())
        };
        let first = |name| all(name).next().unwrap_or_default();
        let is_yes = |name| first(name).eq_ignore_ascii_case("true");
        let role = first("type");
        let engine = all("engine").collect::<Vec<_>>().join(",");
        let engines: Vec<&str> = engine.split(',').map(str::trim).collect();
        let systems = first("oslist");
        let plugin = Plugin {
            name: first("name"),
            author: first("author"),
            description: first("description"),
            role: ROLES.into_iter().find(|it| it.code() == role)?,
            version: first("version"),
            starts_alone: is_yes("autostart"),
            ends_alone: is_yes("autoclose"),
            folder: folder.to_path_buf(),
            engine: engines.join(","),
        };
        let is_known = matches!(engines[..], ["python3.4"] | ["python2.7", "python3.4"])
            || engines == ["python3.4", "python2.7"];
        let is_fit = is_known && (systems.is_empty() || systems.contains(SYSTEM));
        (is_fit && !plugin.name.is_empty()).then_some(plugin)
    }

    /// What runs.
    pub fn script(&self) -> PathBuf {
        self.folder.join("plugin.py")
    }

    /// Its image, if it has one.
    pub fn icon(&self, user: &Path) -> Option<PathBuf> {
        let kept = user.join(KEPT).join(&self.name);
        let folders = [kept.as_path(), &self.folder];
        let mut files = folders
            .iter()
            .flat_map(|folder| ["plugin.svg", "plugin.png"].map(|name| folder.join(name)));
        files.find(|file| file.is_file())
    }

    /// Whether it is the user's, and not one that came with the program.
    pub fn is_of(&self, user: &Path) -> bool {
        self.folder.starts_with(user)
    }

    pub fn remove(&self) -> Result<(), String> {
        fs::remove_dir_all(&self.folder).map_err(|error| error.to_string())
    }
}

/// The plugins in a folder, by name.
fn read_all(folder: &Path) -> BTreeMap<String, Plugin> {
    let mut found: BTreeMap<String, Plugin> = BTreeMap::new();
    let folders = fs::read_dir(folder).into_iter().flatten().flatten();
    for plugin in folders.filter_map(|folder| Plugin::read(&folder.path())) {
        // A copy kept beside it has the same name.
        let is_own = plugin.folder.file_name() == Some(OsStr::new(&plugin.name));
        if is_own || !found.contains_key(&plugin.name) {
            found.insert(plugin.name.clone(), plugin);
        }
    }
    found
}

/// The plugins of the user and the ones that came with the program, whose
/// folder is `program`, by name. The user's own takes the place of the other.
pub fn plugins(user: &Path, program: &Path) -> Vec<Plugin> {
    let mut found = read_all(&program.join(FOLDER));
    found.extend(read_all(&user.join(FOLDER)));
    let mut plugins: Vec<Plugin> = found.into_values().collect();
    plugins.sort_by_cached_key(|plugin| plugin.name.to_lowercase());
    plugins
}

/// Adds the plugin that is in a zip.
pub fn install(user: &Path, source: &Path) -> Result<Plugin, Unfit> {
    let name = source.file_stem().unwrap_or_default().to_string_lossy();
    // What comes after is the version. As Sigil takes the name of a file.
    let name = name.split(['_', '.']).next().unwrap_or_default();
    let target = user.join(FOLDER).join(name);
    let file = fs::File::open(source).map_err(|_| Unfit::Unreadable)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| Unfit::Unreadable)?;
    let mut paths = Vec::new();
    for index in 0..zip.len() {
        let entry = zip.by_index(index).map_err(|_| Unfit::Unreadable)?;
        paths.push(entry.enclosed_name().ok_or(Unfit::NotPlugin)?);
    }
    let is_plugin = paths.contains(&Path::new(name).join("plugin.xml"));
    if check_name(name).is_err() || !is_plugin || !paths.iter().all(|it| it.starts_with(name)) {
        return Err(Unfit::NotPlugin);
    }
    if target.exists() {
        return Err(Unfit::Taken);
    }
    let plugin = zip
        .extract(user.join(FOLDER))
        .map_err(|_| Unfit::Unreadable)
        .and_then(|()| Plugin::read(&target).ok_or(Unfit::Unsupported));
    if plugin.is_err() {
        // What there is of it is of no use, and would be in the way.
        let _ = fs::remove_dir_all(&target);
    }
    plugin
}

/// What the program tells a plugin of itself.
#[derive(Clone, Debug, Default)]
pub struct About {
    /// Where the libraries of Sigil are.
    pub program: PathBuf,
    /// The folder of the user.
    pub user: PathBuf,
    /// The folders with dictionaries, where they are not Sigil's own.
    pub dictionaries: Vec<PathBuf>,
    /// Such as `pt_BR`: the ones of the interface and of the spelling.
    pub language: String,
    pub dictionary: String,
    /// The book on disk, if it is there.
    pub file: Option<PathBuf>,
    pub is_dark: bool,
    /// Of the window, the text fields, the text, and of what is selected.
    pub colours: [String; 5],
    pub font: String,
    pub is_automated: bool,
    pub parameter: String,
    pub selected: Vec<String>,
}

/// How serious something a plugin found is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

impl Severity {
    /// In English.
    pub fn name(self) -> &'static str {
        match self {
            Severity::Info => "Info",
            Severity::Warning => "Warning",
            Severity::Error => "Error",
        }
    }
}

/// What a plugin that checks the book has to say of a place in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub severity: Severity,
    pub path: String,
    pub line: Option<usize>,
    pub offset: Option<usize>,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    pub path: String,
    pub media_type: String,
}

/// The answer of a plugin.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub is_success: bool,
    /// What it wrote while it ran.
    pub message: String,
    pub added: Vec<Changed>,
    pub modified: Vec<Changed>,
    pub deleted: Vec<Changed>,
    pub findings: Vec<Finding>,
}

impl Reply {
    /// Reads the answer, which comes after all else the plugin wrote.
    pub fn read(output: &str) -> Result<Reply, String> {
        let start = output.rfind("<?xml ").ok_or("no answer")?;
        let source = &output[start..];
        match package::parse(source) {
            Ok(document) => Ok(Reply::of(document.root_element())),
            // The launcher writes the messages of a check as they are, signs
            // and all.
            Err(error) => {
                let mended = with_escaped_messages(source);
                match package::parse(&mended) {
                    Ok(document) => Ok(Reply::of(document.root_element())),
                    Err(_) => Err(error),
                }
            }
        }
    }

    fn of(root: Node) -> Reply {
        let mut reply = Reply::default();
        for node in root.descendants().filter(Node::is_element) {
            let value = |name| node.attribute(name).unwrap_or_default().to_string();
            let changed =
                || Changed { path: path::decode(&value("href")), media_type: value("media-type") };
            match node.tag_name().name() {
                "result" => reply.is_success = node.text().map(str::trim) == Some("success"),
                "msg" => reply.message = node.text().unwrap_or_default().trim().to_string(),
                "added" => reply.added.push(changed()),
                "modified" => reply.modified.push(changed()),
                "deleted" => reply.deleted.push(changed()),
                "validationresult" => {
                    let severity = match value("type").as_str() {
                        "info" => Severity::Info,
                        "warning" => Severity::Warning,
                        "error" => Severity::Error,
                        _ => continue,
                    };
                    reply.findings.push(Finding {
                        severity,
                        path: value("bookpath"),
                        line: value("linenumber").parse().ok().filter(|line| *line > 0),
                        offset: value("charoffset").parse().ok(),
                        message: value("message"),
                    });
                }
                _ => {}
            }
        }
        reply
    }

    /// The book that a plugin made in place of the open one.
    pub fn made(&self, folder: &Path) -> Option<PathBuf> {
        let made = self.added.iter().find(|it| it.media_type == EPUB)?;
        is_inside(&made.path).then(|| place(folder, &made.path))
    }
}

/// The answer with the signs that XML takes for its own escaped in the messages.
fn with_escaped_messages(source: &str) -> String {
    const START: &str = " message=\"";
    let mut new = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(at) = rest.find(START).map(|at| at + START.len()) {
        new.push_str(&rest[..at]);
        rest = &rest[at..];
        // One may have quotes, and lines, of its own.
        let ends = ["\" />\n<validationresult ", "\" />\n</changes>"];
        let end = ends.iter().filter_map(|end| rest.find(end)).min().unwrap_or(rest.len());
        new.push_str(&crate::escape(&rest[..end]));
        rest = &rest[end..];
    }
    new + rest
}

/// Whether a path stays in the folder it is of.
fn is_inside(path: &str) -> bool {
    path.split('/').all(|part| check_part(part).is_ok())
}

/// The names of the book may begin with a dot, but not lead elsewhere.
fn check_part(part: &str) -> Result<(), Refusal> {
    if part == "." || part == ".." {
        Err(Refusal::EmptyName)
    } else {
        check_name(&format!("x{part}"))
    }
}

/// Where a file of the book is among the ones written in a folder.
pub fn place(folder: &Path, path: &str) -> PathBuf {
    path.split('/').fold(folder.to_path_buf(), |folder, part| folder.join(part))
}

impl Book {
    /// Writes the files in a folder, for another program to read there. Nothing in
    /// them is hidden, and what is as it should be already is let be.
    pub fn lay_out(&self, folder: &Path) -> Result<(), String> {
        for (path, file) in &self.files {
            if !is_inside(path) {
                return Err(format!("{path}: not a path in the book"));
            }
            let target = place(folder, path);
            let bytes = file.bytes();
            if fs::read(&target).is_ok_and(|present| present[..] == bytes[..]) {
                continue;
            }
            let written = target
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs::write(&target, &bytes));
            written.map_err(|error| format!("{path}: {error}"))?;
        }
        Ok(())
    }

    /// What a plugin is told before it runs, as Sigil's launcher reads it.
    pub fn plugin_settings(&self, about: &About) -> String {
        let of = |path: &Path| path.to_string_lossy().replace('\\', "/");
        let mut lines =
            vec![self.opf().unwrap_or_default().to_string(), of(&about.program), of(&about.user)];
        if !cfg!(any(windows, target_os = "macos")) {
            let folders: Vec<String> = about.dictionaries.iter().map(|it| of(it)).collect();
            lines.push(folders.join(":"));
        }
        let yes_or_no = |is| if is { "True" } else { "False" };
        let hidden: Vec<String> = self
            .hidden
            .iter()
            .map(|(path, hiding)| format!("{path}\u{1f}{}", hiding.algorithm()))
            .collect();
        lines.extend([
            about.language.clone(),
            about.dictionary.clone(),
            yes_or_no(self.is_modified()).into(),
            about.file.as_deref().map(of).unwrap_or_default(),
            if about.is_dark { "dark" } else { "light" }.into(),
            about.colours.join(","),
            "detect".into(),
            about.font.clone(),
            if about.is_automated { "InAutomate" } else { "NoAutomate" }.into(),
            // Which would begin another line.
            about.parameter.replace(['\r', '\n'], " "),
            hidden.join("\u{1e}"),
        ]);
        lines.extend(about.selected.iter().cloned());
        lines.join("\n")
    }

    /// The files a plugin wrote that are not as they should be, by path.
    pub fn broken_by(&self, reply: &Reply, folder: &Path) -> Vec<String> {
        let is_wrong = |changed: &&Changed| {
            let text = || text::decode(&fs::read(place(folder, &changed.path)).ok()?);
            match changed.media_type.as_str() {
                "application/xhtml+xml" => text().is_none_or(|text| misread(&text).is_some()),
                OPF => text().is_none_or(|text| package::parse(&text).is_err()),
                NCX => text().is_none_or(|text| !Tree::xml(&text).is_sound),
                _ => false,
            }
        };
        let changed = reply.added.iter().chain(&reply.modified);
        let wrong = changed.filter(|it| is_inside(&it.path)).filter(is_wrong);
        wrong.map(|it| it.path.clone()).collect()
    }

    /// Does to the book what a plugin says, with the files it left in `folder`:
    /// all of it, or nothing.
    pub fn take_reply(&mut self, reply: &Reply, folder: &Path) -> Result<(), Refusal> {
        self.whole(|book| book.do_as_told(reply, folder))
    }

    fn do_as_told(&mut self, reply: &Reply, folder: &Path) -> Result<(), Refusal> {
        let read = |path: &str| {
            if !is_inside(path) {
                return Err(Refusal::Outside(path.into()));
            }
            let data = fs::read(place(folder, path));
            data.map_err(|error| Refusal::Outside(format!("{path}: {error}")))
        };
        let is_epub3 = self.package().is_epub3();
        let own_opf = self.opf().map(str::to_string);
        // As the book is before anything changes.
        let is_kept = |changed: &&Changed| {
            let path = Some(changed.path.as_str());
            path == own_opf.as_deref()
                || path == self.package().nav()
                || !is_epub3 && self.kind(&changed.path) == Kind::Contents
                || changed.path == crate::archive::MIMETYPE
        };
        let deleted: HashSet<String> = reply
            .deleted
            .iter()
            .filter(|changed| !is_kept(changed))
            .map(|changed| changed.path.clone())
            .collect();
        let hiding = self.hidden.values().next().copied();

        let mut added = Vec::new();
        for changed in &reply.added {
            let is_second = self.ncx().is_some_and(|ncx| !deleted.contains(&ncx));
            if changed.media_type == OPF || changed.media_type == NCX && (!is_epub3 || is_second) {
                continue;
            }
            let data = read(&changed.path)?;
            let lower = changed.path.to_lowercase();
            let mut others = self.paths().filter(|path| !deleted.contains(*path));
            if others.any(|path| path != changed.path && path.to_lowercase() == lower) {
                return Err(Refusal::Taken(path::name(&changed.path).into()));
            }
            added.push((changed, data));
        }
        let mut modified = Vec::new();
        for changed in &reply.modified {
            modified.push((changed.path.clone(), read(&changed.path)?));
        }

        let has_new_opf = modified.iter().any(|(path, _)| Some(path) == own_opf.as_ref());
        let listed: Vec<String> = deleted
            .iter()
            .filter(|path| !has_new_opf && self.package().item(path).is_some())
            .cloned()
            .collect();
        if !listed.is_empty() {
            self.remove(&listed)?;
        }
        for path in &deleted {
            self.files.remove(path);
            self.hidden.remove(path);
        }
        let mut new_paths = Vec::new();
        for (changed, data) in added {
            let file = File { data: data.into(), edited: None };
            self.files.insert(changed.path.clone(), file);
            new_paths.push(changed);
        }
        for (path, data) in modified {
            // What was given up for lost is not to come back.
            if !deleted.contains(&path) {
                self.files.insert(path, File { data: data.into(), edited: None });
            }
        }
        self.touch();
        self.list_added(&new_paths)?;
        for changed in new_paths {
            if self.kind(&changed.path) == Kind::Font && hiding.is_some() {
                self.hide(&changed.path, hiding)?;
            }
        }
        if !self.paths().any(|path| self.kind(path) == Kind::Chapter) {
            return Err(Refusal::LastChapter);
        }
        Ok(())
    }

    /// Lists the new files of the book that the plugin did not.
    fn list_added(&mut self, added: &[&Changed]) -> Result<(), Refusal> {
        if self.problem().is_some() {
            // Which the user has been told of.
            return Ok(());
        }
        let is_unlisted = |it: &&&Changed| {
            !it.media_type.is_empty()
                && self.package().item(&it.path).is_none()
                && !it.path.starts_with("META-INF/")
        };
        let paths: Vec<String> =
            added.iter().filter(is_unlisted).map(|it| it.path.clone()).collect();
        let mut new = Vec::new();
        for path in paths {
            if let Some(file) = self.files.remove(&path) {
                new.push(New { path, data: file.data.to_vec() });
            }
        }
        if new.is_empty() { Ok(()) } else { self.add(new, None) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Hiding;
    use crate::contents::tests::{new, old};

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!("plugin-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Folder(path)
        }

        fn write(&self, path: &str, data: &str) {
            let target = place(&self.0, path);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(target, data).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn about(name: &str, more: &str) -> String {
        format!(
            "<?xml version='1.0'?><plugin><name>{name}</name><type>edit</type><author>Ana</author>\
             <version>0.1</version><engine>python3.4</engine>{more}</plugin>"
        )
    }

    #[test]
    fn only_what_runs_here_is_listed() {
        let user = Folder::new("lista");
        user.write("plugins/Zeta/plugin.xml", &about("Zeta", "<autostart>True</autostart>"));
        user.write("plugins/alfa/plugin.xml", &about("alfa", ""));
        user.write("plugins/Alfa.antigo/plugin.xml", &about("alfa", ""));
        user.write("plugins/B/plugin.xml", &about("B", "<oslist>amiga</oslist>"));
        user.write("plugins/C/plugin.xml", &about("C", "<engine>perl</engine>"));
        user.write("plugins/D/plugin.xml", "<plugin>");
        user.write("plugins_prefs/Zeta/plugin.png", "x");
        let found = plugins(&user.0, Path::new("nada"));
        let names: Vec<_> = found.iter().map(|it| (it.name.as_str(), it.starts_alone)).collect();
        assert_eq!(names, [("alfa", false), ("Zeta", true)]);
        assert!(found[0].folder.ends_with("alfa"));
        assert!(found[1].icon(&user.0).unwrap().ends_with("Zeta/plugin.png"));
        assert_eq!(found[0].icon(&user.0), None);
        assert!(plugins(Path::new("nada"), Path::new("nada")).is_empty());
    }

    #[test]
    fn the_plugins_of_the_program_give_way_to_the_users() {
        let (user, program) = (Folder::new("dono"), Folder::new("programa"));
        user.write("plugins/Torre/plugin.xml", &about("Torre", ""));
        program.write("plugins/Torre/plugin.xml", &about("Torre", ""));
        program.write("plugins/Rei/plugin.xml", &about("Rei", ""));
        let found = plugins(&user.0, &program.0);
        let names: Vec<_> = found.iter().map(|it| (it.name.as_str(), it.is_of(&user.0))).collect();
        assert_eq!(names, [("Rei", false), ("Torre", true)]);
    }

    #[test]
    fn a_plugin_is_added_from_its_zip_and_removed() {
        use std::io::Write;
        let user = Folder::new("zip");
        let pack = |name: &str, files: &[(&str, &str)]| {
            let path = user.0.join(name);
            let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
            for (path, data) in files {
                zip.start_file(*path, zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(data.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
            path
        };
        let good = about("Torre", "");
        let files = [("Torre/plugin.xml", good.as_str()), ("Torre/plugin.py", "")];
        let source = pack("Torre_v1.2.zip", &files);
        let plugin = install(&user.0, &source).unwrap();
        assert_eq!((plugin.name.as_str(), plugin.script().is_file()), ("Torre", true));
        assert_eq!(install(&user.0, &source), Err(Unfit::Taken));
        plugin.remove().unwrap();
        assert!(plugins(&user.0, Path::new("nada")).is_empty());

        let out = pack("Bispo.zip", &[("Bispo/plugin.xml", &good), ("../fora.py", "")]);
        assert_eq!(install(&user.0, &out), Err(Unfit::NotPlugin));
        let other = pack("Cavalo.zip", &[("Torre/plugin.xml", &good)]);
        assert_eq!(install(&user.0, &other), Err(Unfit::NotPlugin));
        let wrong = pack("Dama.zip", &[("Dama/plugin.xml", "<plugin/>")]);
        assert_eq!(install(&user.0, &wrong), Err(Unfit::Unsupported));
        user.write("Rei.zip", "nada");
        assert_eq!(install(&user.0, &user.0.join("Rei.zip")), Err(Unfit::Unreadable));
        assert_eq!(fs::read_dir(user.0.join("plugins")).unwrap().count(), 0);
    }

    #[test]
    fn a_plugin_is_told_of_the_book_and_of_the_program() {
        let mut book = new();
        let about = About {
            program: "C:/Sigil".into(),
            user: "C:/user".into(),
            language: "pt_BR".into(),
            dictionary: "pt_BR".into(),
            colours: ["#1", "#2", "#3", "#4", "#5"].map(String::from),
            parameter: "um\ndois".into(),
            selected: vec!["O/a b.xhtml".into()],
            ..About::default()
        };
        let said = book.plugin_settings(&about);
        let lines: Vec<&str> = said.split('\n').collect();
        let more = usize::from(!cfg!(any(windows, target_os = "macos")));
        assert_eq!(lines.len(), 16 - 1 + more);
        assert_eq!((lines[0], lines[1]), (book.opf().unwrap(), "C:/Sigil"));
        assert_eq!(lines[3 + more..5 + more], ["pt_BR", "pt_BR"]);
        assert_eq!(lines[8 + more], "#1,#2,#3,#4,#5");
        assert_eq!(lines[12 + more..], ["um dois", "", "O/a b.xhtml"]);
        let folder = Folder::new("livro");
        book.lay_out(&folder.0).unwrap();
        for path in book.paths() {
            assert_eq!(fs::read(place(&folder.0, path)).unwrap(), *book.bytes(path).unwrap());
        }
        book.files.insert("../fora".into(), File { data: Vec::new().into(), edited: None });
        assert!(book.lay_out(&folder.0).unwrap_err().contains("../fora"));
    }

    #[test]
    fn the_answer_comes_after_what_the_plugin_wrote() {
        let output = "olá <?xml nada\n<?xml version=\"1.0\"?>\n<wrapper type=\"validation\">\n\
            <result>success</result>\n<changes>\n\
            <added href=\"O/a%20b.png\" id=\"x\" media-type=\"image/png\" />\n\
            <validationresult type=\"error\" bookpath=\"a.xhtml\" linenumber=\"3\" \
            charoffset=\"-1\" message=\"<p> & \"x\" />\" />\n\
            <validationresult type=\"info\" bookpath=\"\" linenumber=\"0\" charoffset=\"5\" \
            message=\"fim\" />\n</changes>\n<msg>\nR&amp;D\n</msg>\n</wrapper>\n";
        let reply = Reply::read(output).unwrap();
        assert!(reply.is_success && reply.message == "R&D");
        assert_eq!(reply.added[0].path, "O/a b.png");
        let Finding { severity, line, offset, message, .. } = &reply.findings[0];
        assert_eq!((*severity, *line, *offset), (Severity::Error, Some(3), None));
        assert_eq!(message, "<p> & \"x\" />");
        assert_eq!((reply.findings[1].line, reply.findings[1].offset), (None, Some(5)));
        assert!(Reply::read("Traceback").is_err());
        assert!(Reply::read("<?xml version=\"1.0\"?><wrapper>").is_err());
        let failed = "<?xml version='1.0'?><wrapper><result>failed</result><changes/></wrapper>";
        assert!(!Reply::read(failed).unwrap().is_success);
    }

    fn changed(path: &str, media_type: &str) -> Changed {
        Changed { path: path.into(), media_type: media_type.into() }
    }

    const PAGE: &str = "application/xhtml+xml";
    const FULL: &str = "<html><head><title>t</title></head><body><p>novo</p></body></html>";

    fn book() -> Book {
        const OPF: &str = r#"<package version="3.0"><metadata/><manifest>
            <item id="n" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
            <item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>
            <item id="b" href="b.xhtml" media-type="application/xhtml+xml"/>
            <item id="f" href="f.ttf" media-type="font/ttf"/></manifest>
            <spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#;
        let files = [
            ("livro.opf", OPF),
            ("nav.xhtml", "<html/>"),
            ("a.xhtml", "<p>a</p>"),
            ("b.xhtml", "<p>b</p>"),
            ("f.ttf", "fonte"),
            ("solto.txt", "x"),
        ];
        Book::new(files.map(|(path, data)| (path.into(), data.into())).into())
    }

    #[test]
    fn the_book_becomes_what_the_plugin_says() {
        let mut book = book();
        book.hidden.insert("f.ttf".into(), Hiding::Idpf);
        let folder = Folder::new("muda");
        let opf = book.text("livro.opf").unwrap();
        let opf = opf
            .replace(
                "<metadata/>",
                "<metadata><dc:identifier xmlns:dc='d'>x</dc:identifier></metadata>",
            )
            .replace("<item id=\"b\" href=\"b.xhtml\"", "<item id=\"c\" href=\"T/c.xhtml\"")
            .replace("idref=\"b\"", "idref=\"c\"")
            .replace("version=\"3.0\"", "version=\"3.0\" unique-identifier=\"i\"")
            .replace("<dc:identifier ", "<dc:identifier id='i' ");
        folder.write("livro.opf", &opf);
        folder.write("T/c.xhtml", FULL);
        folder.write("T/g.otf", "outra");
        folder.write("a.xhtml", FULL);
        folder.write("META-INF/nota.xml", "<x/>");
        let reply = Reply {
            is_success: true,
            added: vec![
                changed("T/c.xhtml", PAGE),
                changed("T/g.otf", "font/otf"),
                changed("META-INF/nota.xml", "application/xml"),
            ],
            modified: vec![changed("a.xhtml", PAGE), changed("livro.opf", OPF)],
            deleted: vec![
                changed("b.xhtml", PAGE),
                changed("solto.txt", ""),
                changed("nav.xhtml", PAGE),
            ],
            ..Reply::default()
        };
        assert!(book.broken_by(&reply, &folder.0).is_empty());
        book.take_reply(&reply, &folder.0).unwrap();
        let expected = [
            "META-INF/nota.xml",
            "T/c.xhtml",
            "T/g.otf",
            "a.xhtml",
            "f.ttf",
            "livro.opf",
            "nav.xhtml",
        ];
        assert_eq!(book.paths().collect::<Vec<_>>(), expected);
        assert_eq!(book.package().spine, ["a.xhtml", "T/c.xhtml"]);
        assert_eq!(book.text("a.xhtml").unwrap(), FULL);
        // Which the plugin did not list, and is hidden as the other.
        assert_eq!(book.package().item("T/g.otf").unwrap().media_type, "font/otf");
        assert_eq!(book.hiding("T/g.otf"), Some(Hiding::Idpf));
        assert!(book.package().item("META-INF/nota.xml").is_none());
    }

    #[test]
    fn nothing_is_done_by_halves() {
        let mut book = book();
        let folder = Folder::new("nada");
        folder.write("a.xhtml", "<p>");
        let before: Vec<String> = book.paths().map(str::to_string).collect();
        let modified = vec![changed("a.xhtml", PAGE)];
        let reply = |added: Vec<Changed>, deleted: Vec<Changed>| Reply {
            modified: modified.clone(),
            added,
            deleted,
            ..Reply::default()
        };
        assert_eq!(book.broken_by(&reply(vec![], vec![]), &folder.0), ["a.xhtml"]);
        for (reply, expected) in [
            (reply(vec![changed("../x.png", "image/png")], vec![]), "../x.png"),
            (reply(vec![changed("nada.png", "image/png")], vec![]), "nada.png"),
        ] {
            let Err(Refusal::Outside(why)) = book.take_reply(&reply, &folder.0) else { panic!() };
            assert!(why.starts_with(expected), "{why}");
        }
        folder.write("B.xhtml", "<p/>");
        let taken = reply(vec![changed("B.xhtml", PAGE)], vec![]);
        assert_eq!(book.take_reply(&taken, &folder.0), Err(Refusal::Taken("B.xhtml".into())));
        assert_eq!(book.paths().map(str::to_string).collect::<Vec<_>>(), before);
        assert!(!book.is_modified() && book.text("a.xhtml").unwrap() == "<p>a</p>");
        // Without a new package document, the old one no longer has what went.
        let gone = Reply { deleted: vec![changed("b.xhtml", PAGE)], ..Reply::default() };
        book.take_reply(&gone, &folder.0).unwrap();
        assert_eq!(book.package().spine, ["a.xhtml"]);
        let mut old = old();
        let ncx = old.ncx().unwrap();
        let gone = Reply { deleted: vec![changed(&ncx, NCX)], ..Reply::default() };
        old.take_reply(&gone, &folder.0).unwrap();
        assert!(old.contains(&ncx));
    }
}
