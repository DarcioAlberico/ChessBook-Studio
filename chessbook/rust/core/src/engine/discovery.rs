//! Finding a UCI engine on this machine.
//!
//! None is bundled: a multi-platform set of binaries weighs more than the rest
//! of the program, and most people who want engine analysis have one. It is
//! looked for where the user said, on `PATH`, where installers put it, and in
//! `~/.chessbook/engines`, where a user can drop one they downloaded.
//!
//! A candidate counts only once it answered a UCI handshake, so the list never
//! contains a file that merely has the right name. That costs a tenth of a
//! second each, so the answers are kept: the interface asks "is there an
//! engine" every time the chess menu opens.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, SystemTime};
use std::{env, fs};

use super::session::{Patience, describe};
use super::uci::Engine;
use crate::json::{Value, json};

/// Names worth trying. Stockfish first because the documentation says to
/// install it; the rest so that somebody who runs another is not told they
/// have none.
const ENGINE_NAMES: [&str; 7] =
    ["stockfish", "lc0", "komodo", "berserk", "ethereal", "rubichess", "arasan"];

/// Where a candidate was found.
pub const CONFIGURED: &str = "configured";
pub const ON_PATH: &str = "path";
pub const INSTALLED: &str = "installed";
pub const USER: &str = "user";

/// One engine binary, and what it said about itself.
#[derive(Clone, Debug, Default)]
pub struct Candidate {
    pub path: String,
    /// Arguments it needs to be an engine at all. Without them it would be
    /// reported as broken.
    pub args: Vec<String>,
    pub name: String,
    pub author: String,
    pub ok: bool,
    pub error: String,
    /// The options it declared, so the interface offers Threads and Hash only
    /// to engines that have them.
    pub options: Vec<String>,
}

impl Candidate {
    fn refused(path: &str, args: &[String], error: &str) -> Candidate {
        let (path, args, error) = (path.into(), args.into(), error.into());
        Candidate { path, args, error, ..Candidate::default() }
    }

    fn display_name(&self) -> String {
        if self.name.is_empty() {
            let stem = Path::new(&self.path).file_stem().unwrap_or_default();
            return stem.to_string_lossy().into();
        }
        self.name.clone()
    }

    pub fn to_value(&self, source: &str) -> Value {
        json!({
            "path": self.path,
            "args": self.args,
            "source": source,
            "name": self.name,
            "display_name": self.display_name(),
            "author": self.author,
            "ok": self.ok,
            "error": self.error,
            "options": self.options,
        })
    }
}

/// How long a candidate gets to answer. An engine takes milliseconds; what does
/// not answer in this time is a file that happens to be named like one.
pub const HANDSHAKE: Duration = Duration::from_secs(5);

/// Path, size, time and arguments: replacing the binary asks it again, and the
/// same binary with other arguments is another candidate.
type Signature = (PathBuf, u64, Option<SystemTime>, Vec<String>);

static PROBED: LazyLock<Mutex<HashMap<Signature, Candidate>>> = LazyLock::new(Mutex::default);

fn probed() -> MutexGuard<'static, HashMap<Signature, Candidate>> {
    PROBED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Forgets every answer, for "rescan".
pub fn clear_cache() {
    probed().clear();
}

pub fn cache_size() -> usize {
    probed().len()
}

/// Runs a handshake against `path` and reports what answered.
///
/// A binary that is missing, is not an engine or hangs comes back with `ok`
/// false and a one-line reason, which the engine chooser shows beside a path
/// typed by hand.
pub fn probe(path: &str, args: &[String], patience: Patience) -> Candidate {
    let Ok(file) = fs::metadata(path) else {
        return Candidate::refused(path, args, "not found");
    };
    let absolute = absolute(Path::new(path));
    let signature = (absolute.clone(), file.len(), file.modified().ok(), args.to_vec());
    if let Some(known) = probed().get(&signature) {
        return known.clone();
    }

    let path = absolute.to_string_lossy();
    let reply = patience.reply.min(patience.handshake);
    let candidate = match Engine::start(&path, args, patience.handshake, reply, mpsc::channel()) {
        Err(error) => Candidate::refused(&path, args, &describe(&error)),
        Ok(engine) => {
            let said = |key: &str| {
                engine.identity.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
            };
            let candidate = Candidate {
                path: path.into(),
                args: args.to_vec(),
                name: said("name"),
                author: said("author"),
                ok: true,
                error: String::new(),
                options: engine.option_names(),
            };
            engine.shut_down();
            candidate
        }
    };
    probed().insert(signature, candidate.clone());
    candidate
}

/// Every usable engine on this machine with where it was found, best guess
/// first.
///
/// `configured` is reported even when it does not work: an engine the user
/// pointed at and that fails is a message they need to see. With `probe_all`
/// false only that one is asked and the rest are reported unverified.
pub fn find_engines(
    configured: &str,
    configured_args: &[String],
    probe_all: bool,
    patience: Patience,
) -> Vec<(&'static str, Candidate)> {
    let mut places = Vec::new();
    if !configured.is_empty() {
        places.push((PathBuf::from(configured), CONFIGURED));
    }
    places.extend(discovered());

    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for (path, source) in places {
        let path = absolute(&path).to_string_lossy().into_owned();
        if !seen.insert(if cfg!(windows) { path.to_lowercase() } else { path.clone() }) {
            continue;
        }
        let args = if source == CONFIGURED { configured_args } else { &[] };
        let candidate = if probe_all || source == CONFIGURED {
            probe(&path, args, patience)
        } else {
            Candidate::refused(&path, args, "not probed")
        };
        found.push((source, candidate));
    }
    // Working engines first, then the configured one even if broken.
    found.sort_by_key(|(source, candidate)| (!candidate.ok, *source != CONFIGURED));
    found
}

/// Every file that looks like an engine, `PATH` first.
fn discovered() -> Vec<(PathBuf, &'static str)> {
    let mut found: Vec<_> =
        ENGINE_NAMES.iter().filter_map(|name| on_path(name)).map(|path| (path, ON_PATH)).collect();
    let mut look_in = |folder: &Path, source| {
        found.extend(engines_in(folder).into_iter().map(|path| (path, source)));
    };
    for folder in install_locations() {
        look_in(&folder, INSTALLED);
    }
    look_in(&user_engine_dir(), USER);
    found
}

/// Where a user may drop an engine they downloaded.
pub fn user_engine_dir() -> PathBuf {
    let home = env::home_dir().unwrap_or_default();
    home.components().collect::<PathBuf>().join(".chessbook").join("engines")
}

/// The folders installers use on this platform.
fn install_locations() -> Vec<PathBuf> {
    if cfg!(windows) {
        // Scoop and Chocolatey put shims on PATH, so they are covered already.
        let folders = ["Stockfish", "stockfish", "Programs\\stockfish"];
        return ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
            .into_iter()
            .filter_map(|variable| env::var_os(variable).filter(|root| !root.is_empty()))
            .flat_map(|root| folders.map(|folder| Path::new(&root).join(folder)))
            .collect();
    }
    let folders: &[&str] = if cfg!(target_os = "macos") {
        &["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"]
    } else {
        &["/usr/games", "/usr/local/bin", "/usr/bin", "/snap/bin"]
    };
    folders.iter().map(PathBuf::from).collect()
}

/// Files in `folder` named like an engine we know, in name order.
fn engines_in(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| has_engine_name(path) && path.is_file())
        .collect();
    files.sort_by_cached_key(|path| {
        let name = path.to_string_lossy().into_owned();
        if cfg!(windows) { name.to_lowercase() } else { name }
    });
    files
}

/// `stockfish-17-x86-64-avx2` is what a downloaded build is called, so a name
/// may go on after a dash or an underscore.
fn has_engine_name(path: &Path) -> bool {
    let lower = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().to_lowercase();
    let stem = lower(path.file_stem());
    let is_known = ENGINE_NAMES.iter().any(|name| {
        stem.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with(['-', '_']))
    });
    is_known && (!cfg!(windows) || matches!(lower(path.extension()).as_str(), "exe" | "com"))
}

/// The program a shell would run for `name`, as `shutil.which` finds it.
fn on_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH").filter(|path| !path.is_empty())?;
    let path = path.to_string_lossy();
    if !cfg!(windows) {
        return path
            .split(':')
            .map(|folder| Path::new(folder).join(name))
            .find(|file| can_run(file));
    }
    let extensions = env::var("PATHEXT")
        .ok()
        .filter(|list| !list.is_empty())
        .unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD;.VBS;.JS;.WS;.MSC".into());
    let files: Vec<String> = extensions
        .split(';')
        .filter(|extension| !extension.is_empty())
        .map(|extension| format!("{name}{}", extension.trim_end_matches('.')))
        .collect();
    // Windows looks in the current folder first, unless told not to.
    let here = env::var_os("NoDefaultCurrentDirectoryInExePath").is_none().then_some(".");
    here.into_iter()
        .chain(path.split(';'))
        .flat_map(|folder| files.iter().map(move |file| Path::new(folder).join(file)))
        .find(|file| can_run(file))
}

fn can_run(file: &Path) -> bool {
    let Ok(data) = fs::metadata(file) else { return false };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if data.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    !data.is_dir()
}

/// `os.path.abspath`: absolute, with `.` and `..` worked out by name alone.
fn absolute(path: &Path) -> PathBuf {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                result.pop();
            }
            Component::CurDir => {}
            part => result.push(part),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloaded_builds_are_known_by_the_start_of_their_name() {
        let suffix = if cfg!(windows) { ".exe" } else { "" };
        for (name, known) in [
            ("stockfish", true),
            ("Stockfish-17-x86-64-avx2", true),
            ("lc0_cuda", true),
            ("stockfisher", false),
            ("notstockfish", false),
        ] {
            assert_eq!(has_engine_name(Path::new(&format!("{name}{suffix}"))), known, "{name}");
        }
        assert_eq!(has_engine_name(Path::new("stockfish-17.txt")), !cfg!(windows));
    }

    #[test]
    fn a_missing_file_is_not_found() {
        let candidate = probe("no such engine", &[], Patience::from_value(&Value::Null));
        assert_eq!((candidate.ok, candidate.error.as_str()), (false, "not found"));
    }

    #[test]
    fn the_file_name_is_shown_when_the_engine_gave_none() {
        let candidate = Candidate::refused("bin/stockfish-17-avx2", &[], "not probed");
        assert_eq!(candidate.to_value(ON_PATH)["display_name"], "stockfish-17-avx2");
    }
}
