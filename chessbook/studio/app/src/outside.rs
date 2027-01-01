//! Files of the book out of it: written to disk by themselves, and open in
//! another program, whose changes come back.

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{self, Stdio};
use std::time::{Duration, SystemTime};

use eframe::egui::Context;
use studio_book::{Book, Kind, path, plugin, text};

use crate::browser::list;
use crate::open::Open;
use crate::python::Scratch;
use crate::{Ask, Question, Studio};

/// How long until the files are looked at again.
const PAUSE: Duration = Duration::from_secs(1);

/// How many programs are remembered for each kind of file.
const REMEMBERED: usize = 5;

/// Starts a program with these arguments, without waiting for it.
pub type Launching = dyn Fn(&Path, &[OsString]) -> std::io::Result<()>;

/// Has the system open a folder, or a file in the program that is for it.
pub fn show(path: &Path) -> std::io::Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program).arg(path).spawn().map(drop)
}

pub fn launch(program: &Path, arguments: &[OsString]) -> std::io::Result<()> {
    // On a Mac a program is a folder, which only the system can open.
    let mut command = if cfg!(target_os = "macos") && program.is_dir() {
        let mut command = process::Command::new("open");
        command.arg("-a").arg(program);
        command
    } else {
        process::Command::new(program)
    };
    if let Some(folder) = program.parent().filter(|folder| folder.is_dir()) {
        command.current_dir(folder);
    }
    command.args(arguments).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.spawn().map(drop)
}

/// The files of the open book that other programs have.
#[derive(Default)]
pub struct Outside {
    /// All of the book is in it, for one file to find the others.
    folder: Option<Scratch>,
    lent: Vec<Lent>,
    looked_at: f64,
}

struct Lent {
    /// In the book, and on disk.
    path: String,
    place: PathBuf,
    /// What the file had when it was last looked at, and since when.
    data: Vec<u8>,
    written: Option<SystemTime>,
    /// When it seems to be written now, for it to be read once that is over.
    being_written: Option<SystemTime>,
}

fn written(place: &Path) -> Option<SystemTime> {
    std::fs::metadata(place).and_then(|file| file.modified()).ok()
}

impl Outside {
    /// Writes the book for other programs, and minds these files of it from now
    /// on. Gives the folder.
    fn lend(&mut self, book: &Book, paths: &[String]) -> Result<PathBuf, String> {
        let explain = |error: std::io::Error| error.to_string();
        let folder = match &self.folder {
            Some(folder) => folder,
            None => self.folder.insert(Scratch::new().map_err(explain)?),
        };
        let folder = folder.folder("book").map_err(explain)?;
        book.lay_out(&folder)?;
        for path in paths {
            if !self.lent.iter().any(|lent| lent.path == *path) {
                let place = plugin::place(&folder, path);
                let (path, data) = (path.clone(), Vec::new());
                self.lent.push(Lent { path, place, data, written: None, being_written: None });
            }
        }
        for lent in &mut self.lent {
            lent.place = plugin::place(&folder, &lent.path);
            lent.data = book.bytes(&lent.path).unwrap_or_default().to_vec();
            (lent.written, lent.being_written) = (written(&lent.place), None);
        }
        Ok(folder)
    }

    /// Has the files that go to another path in the book be known there.
    pub fn follow(&mut self, moves: &BTreeMap<String, String>) {
        for lent in &mut self.lent {
            if let Some(new) = moves.get(&lent.path) {
                lent.path.clone_from(new);
            }
        }
    }

    /// What other programs changed since the last time. One that may still be
    /// writing is given another moment, unless there is none left.
    fn changed(&mut self, is_last: bool) -> Vec<(String, Vec<u8>)> {
        let mut changed = Vec::new();
        for lent in &mut self.lent {
            let now = written(&lent.place);
            if now.is_none() || now == lent.written {
                continue;
            }
            if !is_last && now != lent.being_written {
                lent.being_written = now;
                continue;
            }
            let Ok(data) = std::fs::read(&lent.place) else { continue };
            lent.written = now;
            if data != lent.data {
                lent.data.clone_from(&data);
                changed.push((lent.path.clone(), data));
            }
        }
        changed
    }
}

impl Studio {
    /// Takes what other programs did to the files they have.
    pub(crate) fn mind_outside(&mut self, ctx: &Context, is_last: bool) {
        let now = ctx.input(|input| input.time);
        let Some(open) = self.open.as_mut().filter(|open| !open.outside.lent.is_empty()) else {
            return;
        };
        ctx.request_repaint_after(PAUSE);
        if !is_last && now - open.outside.looked_at < PAUSE.as_secs_f64() {
            return;
        }
        open.outside.looked_at = now;
        let mut taken = Vec::new();
        for (path, data) in open.outside.changed(is_last) {
            let text = open.book.text(&path).and_then(|_| text::decode(&data));
            if let Some(text) = text {
                open.rewrite(&path, &text);
            } else if open.book.contains(&path) {
                open.book.replace(&path, data);
            } else {
                continue;
            }
            taken.push(path::name(&path).to_string());
        }
        if !taken.is_empty() {
            open.settle(now);
            open.follow(ctx, &BTreeMap::new());
            open.changed_at = f64::NEG_INFINITY;
            self.status = self.words.with("Changed by another program: %1", &taken.join(", "));
        }
    }

    /// Opens a file with one of these, or with one the user is asked for.
    pub(crate) fn open_with(&mut self, ctx: &Context, file: &str, known: Option<usize>) {
        let Some(kind) = self.book().map(|book| book.kind(file)) else { return };
        let program = match known {
            Some(place) => self.preferences.programs(kind).get(place).cloned(),
            None => (self.ask)(&self.words, Ask::Program).pop(),
        };
        let Some(program) = program else { return };
        let programs = self.preferences.programs.entry(format!("{kind:?}")).or_default();
        programs.retain(|own| *own != program);
        programs.insert(0, program.clone());
        programs.truncate(REMEMBERED);
        let done = self.hand_over(ctx, &program, &[file.to_string()], |folder| {
            vec![plugin::place(folder, file).into()]
        });
        if let Err(reason) = done {
            self.question = Some(Question::Notice(reason));
        }
    }

    pub(crate) fn forget_programs(&mut self, kind: Kind) {
        self.preferences.programs.remove(&format!("{kind:?}"));
    }

    fn hand_over(
        &mut self,
        ctx: &Context,
        program: &Path,
        files: &[String],
        arguments: impl FnOnce(&Path) -> Vec<OsString>,
    ) -> Result<(), String> {
        // What another program did a moment ago is not to be written over.
        self.mind_outside(ctx, true);
        self.settle(ctx);
        let Some(open) = &mut self.open else { return Ok(()) };
        let folder = open.outside.lend(&open.book, files)?;
        (self.launch)(program, &arguments(&folder))
            .map_err(|error| format!("{}: {error}", program.display()))
    }

    /// Opens the chapter with the editor the user chose for them. The one of
    /// Sigil, PageEdit, gets the whole book.
    pub(crate) fn open_chapter_outside(&mut self, ctx: &Context) -> Result<(), String> {
        let program = PathBuf::from(&self.preferences.chapter_editor);
        let Some(open) = &mut self.open else { return Ok(()) };
        if program.as_os_str().is_empty() {
            self.say("No External Xhtml Editor has been specified:  See Preferences");
            return Ok(());
        }
        if !program.exists() {
            self.say("Specified External Xhtml Editor path does not exist");
            return Ok(());
        }
        let name = program.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
        let is_whole = name.starts_with("pageedit");
        let active = open.active_path().unwrap_or_default().to_string();
        let kind = open.book.kind(&active);
        if kind != Kind::Chapter && !(is_whole && kind == Kind::Package) {
            self.say(if is_whole {
                "PageEdit XHtml Editor works only on Html/OPF Resources"
            } else {
                "External XHtml Editor works only on Html Resources"
            });
            return Ok(());
        }
        let done = if is_whole {
            let files = open.book.package().spine.clone();
            let opf = open.book.opf().unwrap_or_default().to_string();
            let chapter = files.iter().position(|path| *path == active);
            let at = open.editor().filter(|_| chapter.is_some()).map(|editor| {
                // As Qt counts letters.
                editor.text()[..editor.cursor().head].encode_utf16().count()
            });
            let told = |place: Option<usize>| place.map_or("-1".into(), |it| it.to_string());
            let places = [told(chapter), told(at)];
            self.hand_over(ctx, &program, &files, |folder| {
                let opf = plugin::place(folder, &opf).into();
                [opf].into_iter().chain(places.map(OsString::from)).collect()
            })
        } else {
            let files = [active];
            self.hand_over(ctx, &program, &files, |folder| {
                vec![plugin::place(folder, &files[0]).into()]
            })
        };
        if done.is_ok() {
            self.say(if is_whole {
                "Executing PageEdit Xhtml Editor"
            } else {
                "Executing External Xhtml Editor"
            });
        }
        done
    }

    /// Writes files of the book where the user says: one under a name, or
    /// several in a folder.
    pub(crate) fn write_files(&mut self, ctx: &Context, files: &[String]) {
        self.settle(ctx);
        let places = if let [file] = files {
            let name = Path::new(path::name(file));
            // The dialog asks by itself whether to write over another.
            let place = (self.ask)(&self.words, Ask::Export(name)).pop();
            return self.write_out(
                &place.map(|place| (file.clone(), place)).into_iter().collect::<Vec<_>>(),
            );
        } else {
            let Some(folder) = (self.ask)(&self.words, Ask::Into).pop() else { return };
            let mut taken = HashSet::new();
            let place =
                |file: &String| (file.clone(), folder.join(free(path::name(file), &mut taken)));
            files.iter().map(place).collect::<Vec<_>>()
        };
        let present: Vec<String> = places
            .iter()
            .filter(|(_, place)| place.exists())
            .map(|(_, place)| place.display().to_string())
            .collect();
        if present.is_empty() {
            return self.write_out(&places);
        }
        let said = "One or more files already exists.  OK to overwrite?";
        let text = format!("{}{}", self.words.get(said), list(&present));
        self.question = Some(Question::Overwrite { places, text });
    }

    pub(crate) fn write_out(&mut self, places: &[(String, PathBuf)]) {
        let Some(book) = self.open.as_ref().map(|open: &Open| &open.book) else { return };
        let write = |(file, place): &(String, PathBuf)| {
            let data = book.bytes(file).unwrap_or_default();
            let failed = std::fs::write(place, &data).err();
            failed.map(|error| format!("{}: {error}", place.display()))
        };
        let failed: Vec<String> = places.iter().filter_map(write).collect();
        if !failed.is_empty() {
            self.question = Some(Question::Notice(failed.join("\n")));
        } else if !places.is_empty() {
            self.status = self.words.with("Files saved: %1", &places.len().to_string());
        }
    }
}

/// `name`, or one like it for the second file with that name.
fn free(name: &str, taken: &mut HashSet<String>) -> String {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let dot = if name.contains('.') { "." } else { "" };
    let others = (2..).map(|number| format!("{stem}-{number}{dot}{extension}"));
    let mut names = std::iter::once(name.to_string()).chain(others);
    names.find(|name| taken.insert(name.to_lowercase())).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_files_with_a_name_do_not_go_to_the_same_place() {
        let mut taken = HashSet::new();
        let names = ["a.png", "A.png", "b", "b"].map(|name| free(name, &mut taken));
        assert_eq!(names, ["a.png", "A-2.png", "b", "b-2"]);
    }

    #[test]
    fn what_another_program_wrote_is_told_once() {
        let files = [("a.xhtml", "um"), ("b.css", "dois")];
        let book = Book::new(files.map(|(path, data)| (path.into(), data.into())).into());
        let mut outside = Outside::default();
        let folder = outside.lend(&book, &["a.xhtml".into()]).unwrap();
        assert_eq!(std::fs::read(folder.join("b.css")).unwrap(), b"dois");
        assert!(outside.changed(true).is_empty());
        let later = SystemTime::now() + Duration::from_secs(5);
        std::fs::write(folder.join("a.xhtml"), "outro").unwrap();
        let file = std::fs::File::options().write(true).open(folder.join("a.xhtml")).unwrap();
        file.set_modified(later).unwrap();
        // It may not be whole yet.
        assert!(outside.changed(false).is_empty());
        outside.follow(&BTreeMap::from([("a.xhtml".into(), "c.xhtml".into())]));
        assert_eq!(outside.changed(false), [("c.xhtml".to_string(), b"outro".to_vec())]);
        assert!(outside.changed(false).is_empty() && outside.changed(true).is_empty());
        drop(outside);
        assert!(!folder.exists());
    }
}
