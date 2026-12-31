//! The Python that runs the plugins, which is the one of Sigil: where it is, and
//! how a program is run in it.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// What runs a plugin, in the folder of Sigil.
const LAUNCHER: &str = "plugin_launchers/python/launcher.py";
/// The Python code of Sigil, and in ours the chess too.
const LIBRARY: &str = "python3lib";

/// The Qt of Sigil, for the plugins that would know.
const QT: &str = "6.8.2";

/// How often a program that says nothing is looked at.
const LOOK: Duration = Duration::from_millis(100);

/// The Python that comes with this program, where it is not the one of Sigil.
const OWN: &str = "python/bin/python3";

/// What of the environment is of another Python.
const FOREIGN: [&str; 22] = [
    "PYTHONHOME",
    "PYTHONPATH",
    "PYTHONOPTIMIZE",
    "PYTHONDEBUG",
    "PYTHONSTARTUP",
    "PYTHONINSPECT",
    "PYTHONUNBUFFERED",
    "PYTHONVERBOSE",
    "PYTHONCASEOK",
    "PYTHONDONTWRITEBYTECODE",
    "PYTHONHASHSEED",
    "PYTHONNOUSERSITE",
    "PYTHONUSERBASE",
    "PYTHONWARNINGS",
    "PYTHONFAULTHANDLER",
    "PYTHONTRACEMALLOC",
    "PYTHONASYNCIODEBUG",
    "PYTHONMALLOC",
    "PYTHONMALLOCSTATS",
    "PYTHONLEGACYWINDOWSFSENCODING",
    "PYTHONLEGACYWINDOWSIOENCODING",
    "QT_QPA_PLATFORMTHEME",
];

/// Why there is no Python to run anything in. In English, with what it is about.
pub type Missing = (&'static str, String);

#[derive(Clone, Debug, PartialEq)]
pub struct Python {
    /// The folder of Sigil that has the launcher.
    sigil: PathBuf,
    program: PathBuf,
    /// Whether it came with Sigil.
    is_bundled: bool,
}

fn is_sigil(folder: &Path) -> bool {
    folder.join(LAUNCHER).is_file()
}

/// The folder of this program, which has what is needed of Sigil when it was
/// installed. On a Mac that is not where the program itself is.
pub fn own_folder() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let folder = program.parent()?;
    let is_packed = cfg!(target_os = "macos") && folder.ends_with("Contents/MacOS");
    if is_packed { folder.parent() } else { Some(folder) }.map(Path::to_path_buf)
}

/// Where Sigil may be, the likeliest first.
fn places() -> Vec<PathBuf> {
    let mut places = Vec::new();
    if let Some(own) = own_folder() {
        places.push(own.clone());
        // The package this project makes, for a program run from the source.
        let made = if cfg!(windows) {
            "dist/ChessBook Studio"
        } else if cfg!(target_os = "macos") {
            "dist/ChessBook Studio.app/Contents"
        } else {
            "dist/chessbook-studio"
        };
        places.extend(own.ancestors().map(|folder| folder.join(made)));
    }
    let variable = |name: &str| std::env::var_os(name).map(PathBuf::from);
    if cfg!(windows) {
        let local = variable("LOCALAPPDATA").map(|folder| folder.join("Programs"));
        let all = [local, variable("ProgramFiles")];
        places.extend(all.into_iter().flatten().map(|folder| folder.join("Sigil")));
    } else if cfg!(target_os = "macos") {
        places.push("/Applications/Sigil.app/Contents".into());
    } else {
        places.extend(["/usr/local/share/sigil", "/usr/share/sigil"].map(PathBuf::from));
    }
    places
}

impl Python {
    /// The one that the user chose, or that is found. Either may be empty.
    pub fn find(sigil: &str, program: &str) -> Result<Python, Missing> {
        let sigil = if sigil.trim().is_empty() {
            let found: Vec<PathBuf> = places().into_iter().filter(|it| is_sigil(it)).collect();
            // The chess plugins only work with a Sigil that has our core.
            let has_chess = |it: &&PathBuf| it.join(LIBRARY).join("sigil_chess").is_dir();
            let best = found.iter().find(has_chess).or(found.first()).cloned();
            best.ok_or((
                "Sigil was not found. Choose its folder in Manage Plugins.",
                String::new(),
            ))?
        } else {
            let folder = PathBuf::from(sigil.trim());
            if !is_sigil(&folder) {
                return Err((
                    "The folder %1 is not of Sigil: it has no plugin launcher.",
                    sigil.into(),
                ));
            }
            folder
        };
        if !program.trim().is_empty() {
            let program = PathBuf::from(program.trim());
            if !program.is_file() {
                return Err(("The Python %1 does not exist.", program.display().to_string()));
            }
            return Ok(Python { sigil, program, is_bundled: false });
        }
        let own = [OWN, "python3.exe", "Frameworks/Python.framework/Versions/Current/bin/python3"];
        let own = own.iter().map(|name| sigil.join(name)).find(|path| path.is_file());
        Ok(match own {
            Some(program) => Python { sigil, program, is_bundled: true },
            None => {
                let program = if cfg!(windows) { "python" } else { "python3" };
                Python { sigil, program: program.into(), is_bundled: false }
            }
        })
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    pub fn sigil(&self) -> &Path {
        &self.sigil
    }

    /// Where the libraries in C of Sigil are.
    pub fn libraries(&self) -> PathBuf {
        let beside = if cfg!(target_os = "macos") {
            Some(self.sigil.join("MacOS"))
        } else {
            // "/usr/share/sigil" has them in "/usr/lib/sigil".
            let prefix = self.sigil.parent().and_then(Path::parent);
            prefix.map(|prefix| prefix.join("lib/sigil"))
        };
        let has_none = !["sigilgumbo.dll", "libsigilgumbo.so"]
            .iter()
            .any(|name| self.sigil.join(name).is_file());
        beside.filter(|it| has_none && it.is_dir()).unwrap_or_else(|| self.sigil.clone())
    }

    /// Python with nothing to run yet.
    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        let is_own = self.is_bundled && self.program.ends_with(OWN);
        // The one of Sigil knows its place, and takes nothing from outside. None
        // is to write in a folder that is not of its own.
        let is_shut = self.is_bundled && !is_own && !cfg!(windows);
        command.arg(if is_shut { "-EBu" } else { "-Bu" });
        let libraries = self.libraries();
        let before = |first: PathBuf, name: &str| -> OsString {
            let others = std::env::var_os(name).unwrap_or_default();
            let others = std::env::split_paths(&others).filter(|path| !path.as_os_str().is_empty());
            let all: Vec<PathBuf> = std::iter::once(first).chain(others).collect();
            std::env::join_paths(all).unwrap_or_default()
        };
        if is_own || self.is_bundled && cfg!(windows) {
            for name in FOREIGN {
                command.env_remove(name);
            }
            // What the user has for another Python is not for this one.
            command.env("PYTHONNOUSERSITE", "1").env("PYTHONPATH", self.sigil.join(LIBRARY));
        }
        if self.is_bundled && cfg!(windows) {
            // Its own Qt, if it has one: that of Sigil may be another.
            let qt = self.sigil.join("Lib/site-packages/PySide6/plugins");
            let qt = if qt.join("platforms").is_dir() { qt } else { self.sigil.clone() };
            command
                .env("PYTHONHOME", &self.sigil)
                .env("QT_QPA_PLATFORM_PLUGIN_PATH", qt.join("platforms"))
                .env("QT_PLUGIN_PATH", qt)
                .env("QT_QPA_PLATFORM", "windows")
                .env("PATH", before(self.sigil.clone(), "PATH"));
        } else if !is_own {
            command.env("PYTHONPATH", before(self.sigil.join(LIBRARY), "PYTHONPATH"));
            if cfg!(target_os = "linux") {
                command.env("LD_LIBRARY_PATH", before(libraries, "LD_LIBRARY_PATH"));
            }
        }
        command.env("PYTHONIOENCODING", "UTF-8").env("SIGIL_QT_RUNTIME_VERSION", QT);
        if let Some(folder) = self.program.parent().filter(|it| it.is_absolute()) {
            command.current_dir(folder);
        }
        command
    }

    /// What runs a plugin on a book laid out in a folder.
    pub fn launch(&self, book: &Path, out: &Path, role: &str, script: &Path) -> Command {
        let mut command = self.command();
        let launcher = self.sigil.join(LAUNCHER);
        command.arg(native(&launcher)).arg(native(book)).arg(native(out));
        command.arg(role).arg(native(script));
        command
    }

    /// What runs a few lines of ours.
    pub fn say(&self, code: &str) -> Command {
        let mut command = self.command();
        command.arg("-c").arg(code);
        command
    }
}

/// With the separators of the system, which some plugins count on.
fn native(path: &Path) -> PathBuf {
    path.components().collect()
}

/// What a program left when it ended.
pub struct Output {
    pub status: ExitStatus,
    pub said: Vec<u8>,
    pub complained: String,
}

/// Runs a program to its end, or until `is_stopped`, which gives nothing. What
/// it says is told as it comes.
pub fn run(
    mut command: Command,
    input: Vec<u8>,
    is_stopped: impl Fn() -> bool,
    mut hear: impl FnMut(&[u8]),
) -> std::io::Result<Option<Output>> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        // It may be long, and the program may be busy talking.
        thread::spawn(move || stdin.write_all(&input));
    }
    let (report, heard) = channel();
    let complained = Arc::new(Mutex::new(Vec::new()));
    if let Some(stdout) = child.stdout.take() {
        thread::spawn(move || pass_on(stdout, |part| report.send(part.to_vec()).is_ok()));
    }
    if let Some(stderr) = child.stderr.take() {
        let complained = complained.clone();
        thread::spawn(move || {
            pass_on(stderr, |part| {
                complained.lock().is_ok_and(|mut all| {
                    all.extend_from_slice(part);
                    true
                })
            });
        });
    }
    let mut said = Vec::new();
    let mut status = None;
    loop {
        if is_stopped() {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        match heard.recv_timeout(LOOK) {
            Ok(part) => {
                hear(&part);
                said.extend_from_slice(&part);
            }
            Err(RecvTimeoutError::Disconnected) if status.is_some() => break,
            Err(RecvTimeoutError::Disconnected) => status = Some(child.wait()?),
            // Something it started may still hold the pipe when it is gone.
            Err(RecvTimeoutError::Timeout) if status.is_some() => break,
            Err(RecvTimeoutError::Timeout) => status = child.try_wait()?,
        }
    }
    let Some(status) = status else { return Ok(None) };
    let complained = complained.lock().map(|all| String::from_utf8_lossy(&all).into_owned());
    Ok(Some(Output { status, said, complained: complained.unwrap_or_default() }))
}

fn pass_on(mut from: impl Read, mut to: impl FnMut(&[u8]) -> bool) {
    let mut part = [0; 1 << 13];
    while let Ok(length @ 1..) = from.read(&mut part) {
        if !to(&part[..length]) {
            return;
        }
    }
}

/// A folder that goes away with this.
pub struct Scratch(PathBuf);

/// How many of them there are.
static SCRATCHES: AtomicUsize = AtomicUsize::new(0);

/// Lets the programs that were told to stop do so, and their folders go away,
/// before this one ends.
pub fn finish() {
    const PATIENCE: Duration = Duration::from_secs(3);
    let start = Instant::now();
    while SCRATCHES.load(Ordering::Relaxed) > 0 && start.elapsed() < PATIENCE {
        thread::sleep(Duration::from_millis(10));
    }
}

impl Scratch {
    pub fn new() -> std::io::Result<Scratch> {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let number = MADE.fetch_add(1, Ordering::Relaxed);
        let name = format!("chessbook-studio-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path)?;
        SCRATCHES.fetch_add(1, Ordering::Relaxed);
        Ok(Scratch(path))
    }

    /// A folder inside it.
    pub fn folder(&self, name: &str) -> std::io::Result<PathBuf> {
        let path = self.0.join(name);
        std::fs::create_dir_all(&path)?;
        Ok(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
        SCRATCHES.fetch_sub(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The Python of this machine with the code of Sigil in this repository, if
    /// there is a Python.
    pub fn python() -> Option<Python> {
        let sigil = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Resource_Files");
        let python = Python::find(&sigil.to_string_lossy(), "").unwrap();
        let output = run(python.say("print(1)"), Vec::new(), || false, |_| ());
        let works = matches!(&output, Ok(Some(output)) if output.said.starts_with(b"1"));
        if !works {
            eprintln!("there is no Python here: the test does nothing");
        }
        works.then_some(python)
    }

    #[test]
    fn a_folder_without_the_launcher_is_not_of_sigil() {
        let folder = env!("CARGO_MANIFEST_DIR");
        assert_eq!(Python::find(folder, "").unwrap_err().1, folder);
    }

    #[test]
    fn the_python_beside_the_program_is_its_own() {
        let scratch = Scratch::new().unwrap();
        let folder = scratch.folder("programa").unwrap();
        for name in [LAUNCHER, OWN, "libsigilgumbo.so"] {
            let path = folder.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let python = Python::find(&folder.to_string_lossy(), "").unwrap();
        assert_eq!((python.program(), python.libraries()), (&*folder.join(OWN), folder.clone()));
        let command = python.say("");
        assert_eq!(command.get_args().next().unwrap(), "-Bu");
        let given = |name: &str| command.get_envs().find(|(own, _)| *own == name).unwrap().1;
        assert_eq!(given("PYTHONPATH").unwrap(), folder.join(LIBRARY).as_os_str());
        assert_eq!((given("PYTHONSTARTUP"), given("PYTHONNOUSERSITE")), (None, Some("1".as_ref())));
    }

    #[test]
    fn a_program_is_heard_as_it_goes_and_stopped_when_told() {
        let Some(python) = python() else { return };
        let code = "import sys\nprint(sys.stdin.read())\nsys.stderr.write('ai')\nsys.exit(3)";
        let mut parts = Vec::new();
        let hear = |part: &[u8]| parts.extend_from_slice(part);
        let done = run(python.say(code), "é".into(), || false, hear).unwrap().unwrap();
        assert_eq!((done.status.code(), done.complained.as_str()), (Some(3), "ai"));
        assert_eq!(String::from_utf8_lossy(&done.said).trim(), "é");
        assert_eq!(parts, done.said);

        let heard = std::cell::Cell::new(false);
        let code = "import time\nprint('oi')\ntime.sleep(60)";
        let done = run(python.say(code), Vec::new(), || heard.get(), |_| heard.set(true));
        assert!(done.unwrap().is_none());
    }

    #[test]
    fn a_scratch_folder_goes_away() {
        let scratch = Scratch::new().unwrap();
        let inside = scratch.folder("a/b").unwrap();
        std::fs::write(inside.join("c"), "").unwrap();
        drop(scratch);
        assert!(!inside.exists());
    }
}
