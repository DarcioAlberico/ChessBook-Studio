//! The plugins of Sigil, which its own launcher runs: which ones there are,
//! what they are told, and what becomes of the book after.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::time::SystemTime;

use eframe::egui::{
    Button, Color32, ColorImage, Context, Image, TextStyle, TextureHandle, TextureOptions, Ui,
    WidgetInfo, vec2,
};
use serde::{Deserialize, Serialize};
use studio_book::plugin::{About, Plugin, ROLES, Reply, Role, plugins};
use studio_book::{Blank, Book, Kind, Layout};

use crate::chess::{Job, texture};
use crate::dialogs::{Opened, Plugins as Manager, Runner};
use crate::lang::Words;
use crate::python::{self, Missing, Python, Scratch, run};
use crate::{Command, Entry, MANAGERS, Question, Studio, ini, plain, show_entries};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// By its place in the list.
    Run(usize),
    /// By the place of its button.
    Quick(usize),
    Manage,
}

/// How many can be launched with one click.
pub const QUICK: usize = 10;

pub const PLUGINS_WITH_KEYS: [Entry; QUICK] = [
    plain("Run Plugin 1", Command::Plugins(Act::Quick(0))),
    plain("Run Plugin 2", Command::Plugins(Act::Quick(1))),
    plain("Run Plugin 3", Command::Plugins(Act::Quick(2))),
    plain("Run Plugin 4", Command::Plugins(Act::Quick(3))),
    plain("Run Plugin 5", Command::Plugins(Act::Quick(4))),
    plain("Run Plugin 6", Command::Plugins(Act::Quick(5))),
    plain("Run Plugin 7", Command::Plugins(Act::Quick(6))),
    plain("Run Plugin 8", Command::Plugins(Act::Quick(7))),
    plain("Run Plugin 9", Command::Plugins(Act::Quick(8))),
    plain("Run Plugin 10", Command::Plugins(Act::Quick(9))),
];

/// What the user chose, which is stored.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The folder of Sigil, and a Python that is not its own. Empty until the
    /// user chooses them.
    pub sigil: String,
    pub python: String,
    /// The names of the ones with a button. Until the user says which, they are
    /// the ones of Sigil.
    pub quick: Option<Vec<String>>,
}

/// How a plugin ended, for who waits for it.
pub struct Ended {
    pub is_success: bool,
    /// How much it found wrong in the book.
    pub findings: usize,
}

pub struct Plugins {
    pub settings: Settings,
    pub user: PathBuf,
    /// Where the program is, which some plugins may have come with.
    program: PathBuf,
    found: Vec<Plugin>,
    /// When the folder last changed, as of the last look.
    seen: Option<Option<SystemTime>>,
    /// The ones that Sigil has a button for.
    of_sigil: Vec<String>,
    icons: HashMap<String, Option<TextureHandle>>,
    pub ended: Option<Ended>,
}

/// One of the lists of names in the settings of Sigil.
pub fn list_of_sigil(user: &Path, key: &str) -> Vec<String> {
    let text = std::fs::read(user.join("sigil_v6.ini")).unwrap_or_default();
    ini::list(&String::from_utf8_lossy(&text), key)
}

impl Plugins {
    pub fn new(user: &Path) -> Plugins {
        Plugins {
            settings: Settings::default(),
            user: user.to_path_buf(),
            program: python::own_folder().unwrap_or_default(),
            found: Vec::new(),
            seen: None,
            of_sigil: list_of_sigil(user, "plugin_user_map"),
            icons: HashMap::new(),
            ended: None,
        }
    }

    /// The ones there are now.
    pub fn found(&mut self) -> &[Plugin] {
        let folder = self.user.join("plugins");
        let changed = std::fs::metadata(folder).and_then(|folder| folder.modified()).ok();
        if self.seen != Some(changed) {
            self.seen = Some(changed);
            self.found = plugins(&self.user, &self.program);
            self.icons.clear();
        }
        &self.found
    }

    pub fn place(&mut self, name: &str) -> Option<usize> {
        self.found().iter().position(|plugin| plugin.name == name)
    }

    /// Has the list be read again.
    pub fn renew(&mut self) {
        self.seen = None;
    }

    pub fn quick(&self) -> Vec<String> {
        let mut names = self.settings.quick.clone().unwrap_or_else(|| self.of_sigil.clone());
        names.resize(QUICK, String::new());
        names
    }

    pub fn python(&self) -> Result<Python, Missing> {
        Python::find(&self.settings.sigil, &self.settings.python)
    }

    fn icon(&mut self, ctx: &Context, plugin: &Plugin) -> Option<&TextureHandle> {
        let user = &self.user;
        let read = || {
            let path = plugin.icon(user)?;
            if path.extension().is_some_and(|it| it == "svg") {
                let svg = std::fs::read_to_string(path).ok()?;
                return texture(ctx, &plugin.name, &svg, 32);
            }
            let picture = image::load_from_memory(&std::fs::read(path).ok()?).ok()?;
            let pixels = picture.thumbnail(32, 32).to_rgba8();
            let size = [pixels.width() as usize, pixels.height() as usize];
            let pixels = ColorImage::from_rgba_unmultiplied(size, &pixels);
            Some(ctx.load_texture(&plugin.name, pixels, TextureOptions::LINEAR))
        };
        self.icons.entry(plugin.name.clone()).or_insert_with(read).as_ref()
    }
}

/// What a running plugin tells the window.
pub enum Told {
    Said(String),
    Ended(Ending),
}

pub enum Ending {
    /// The answer, and the folder with the files it is about.
    Answer(Reply, Files),
    Crashed(ExitStatus, String),
    /// There was no answer to be had of it.
    Lost(String),
}

/// The files a plugin wrote, until nobody needs them.
pub struct Files {
    pub folder: PathBuf,
    _scratch: Scratch,
}

/// Runs a plugin on a copy of the book on disk.
pub fn start(
    ctx: &Context,
    python: Python,
    plugin: &Plugin,
    book: Book,
    about: About,
) -> Job<Told> {
    let (role, script) = (plugin.role.code(), plugin.script());
    Job::start(ctx, move |teller| {
        let act = || -> Result<Option<Ending>, String> {
            let explain = |error: std::io::Error| error.to_string();
            let scratch = Scratch::new().map_err(explain)?;
            let root = scratch.folder("book").map_err(explain)?;
            let folder = scratch.folder("out").map_err(explain)?;
            book.lay_out(&root)?;
            let settings = book.plugin_settings(&about);
            std::fs::write(folder.join("sigil.cfg"), settings).map_err(explain)?;
            // The answer comes after all else, and is not for the user.
            let mut said = Said::default();
            let hear = |part: &[u8]| {
                let new = said.hear(part);
                if !new.is_empty() {
                    teller.tell(Told::Said(new));
                }
            };
            let command = python.launch(&root, &folder, role, &script);
            let done = run(command, Vec::new(), || teller.is_stopped(), hear)
                .map_err(|error| format!("{}: {error}", python.program().display()))?;
            let Some(output) = done else { return Ok(None) };
            if is_crash(output.status) {
                return Ok(Some(Ending::Crashed(output.status, output.complained)));
            }
            let text = String::from_utf8_lossy(&output.said);
            let files = Files { folder, _scratch: scratch };
            match Reply::read(&text) {
                Ok(reply) => Ok(Some(Ending::Answer(reply, files))),
                Err(reason) => Err(format!("{text}\n{}\n{reason}", output.complained)),
            }
        };
        match act() {
            Ok(Some(ending)) => teller.tell(Told::Ended(ending)),
            Ok(None) => {}
            Err(reason) => teller.tell(Told::Ended(Ending::Lost(reason.trim().to_string()))),
        }
    })
}

/// What was heard of a plugin that is still to be made text of, up to where the
/// answer begins.
#[derive(Default)]
struct Said {
    left: Vec<u8>,
    is_answer: bool,
}

impl Said {
    fn hear(&mut self, part: &[u8]) -> String {
        const ANSWER: &str = "<?xml ";
        if self.is_answer {
            return String::new();
        }
        self.left.extend_from_slice(part);
        let sound = match std::str::from_utf8(&self.left) {
            Err(error) if error.error_len().is_none() => error.valid_up_to(),
            _ => self.left.len(),
        };
        let mut text = String::from_utf8_lossy(&self.left[..sound]).into_owned();
        if let Some(at) = text.find(ANSWER) {
            self.is_answer = true;
            text.truncate(at);
            return text;
        }
        // It may be cut in the middle of where it begins.
        let cut = (1..ANSWER.len()).rev().find(|length| text.ends_with(&ANSWER[..*length]));
        let rest = cut.unwrap_or(0) + self.left.len() - sound;
        text.truncate(text.len() - cut.unwrap_or(0));
        self.left.drain(..self.left.len() - rest);
        text
    }
}

/// Whether a program did not get to say how it ended.
fn is_crash(status: ExitStatus) -> bool {
    status.code().is_none_or(|code| code as u32 >= 0xC000_0000)
}

/// What became of a program that crashed, for people to read.
pub fn crash(words: &Words, status: ExitStatus, complained: &str) -> String {
    let mut text = words.get("Launcher process crashed").to_string();
    if let Some(code) = status.code() {
        let meaning = match code as u32 {
            0xC000_0005 => "access violation (memory corruption, often a Qt/DLL mismatch)",
            0xC000_0409 => "fail-fast abort (e.g. a Qt widget created before QApplication)",
            0xC000_013A => "terminated by Ctrl+C or the console closing",
            0xC000_0135 | 0xC000_0139 => "a DLL or entry point could not be found",
            0xE043_4352 => "unhandled .NET exception",
            _ => "",
        };
        let said = words.with("Exit code: %1 (0x%2)", &code.to_string());
        text += &format!("\n{}", said.replace("%2", &format!("{:08X}", code as u32)));
        if !meaning.is_empty() {
            text += &format!(" — {}", words.get(meaning));
        }
    } else {
        text += &format!("\n{status}");
    }
    format!("{text}\n{complained}").trim_end().to_string()
}

fn hex(colour: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", colour.r(), colour.g(), colour.b())
}

impl Studio {
    pub(crate) fn do_plugins(&mut self, ctx: &Context, act: Act) {
        match act {
            Act::Run(place) => {
                let Some(plugin) = self.plugins.found().get(place).cloned() else { return };
                if let Err(reason) = self.run_plugin(ctx, &plugin, None) {
                    self.question = Some(Question::Notice(reason));
                }
            }
            Act::Quick(number) => {
                let name = self.plugins.quick().swap_remove(number);
                let place = self.plugins.place(&name);
                let place = place.filter(|place| self.can_run(&self.plugins.found[*place]));
                if let Some(place) = place {
                    self.do_plugins(ctx, Act::Run(place));
                }
            }
            Act::Manage => {
                self.dialog = Some(Opened::new(Manager::new(&mut self.plugins)));
            }
        }
    }

    /// Shows the dialog that runs a plugin. With `parameter` it is a step of an
    /// automation, and the dialog comes and goes by itself.
    pub(crate) fn run_plugin(
        &mut self,
        ctx: &Context,
        plugin: &Plugin,
        parameter: Option<&str>,
    ) -> Result<(), String> {
        self.settle(ctx);
        let python = self.plugins.python();
        let python = python.map_err(|(said, what)| self.words.with(said, &what))?;
        // It may be another since the list was read.
        let plugin = Plugin::read(&plugin.folder).unwrap_or_else(|| plugin.clone());
        let book = match self.book() {
            Some(book) => book.clone(),
            None if plugin.role == Role::Input => self.blank(true, None),
            None => return Ok(()),
        };
        let about = self.about(ctx, &python, parameter);
        self.plugins.ended = None;
        let runner = Runner::new(python, plugin, book, about);
        self.dialog = Some(Opened::new(runner));
        Ok(())
    }

    /// Runs the plugin with this name, and says something once it is done.
    pub(crate) fn run_named(&mut self, ctx: &Context, name: &str) {
        let place = self.plugins.place(name);
        let done = match place.map(|place| self.plugins.found()[place].clone()) {
            Some(plugin) => self.run_plugin(ctx, &plugin, None),
            None => Err(self.words.with("The %1 plugin is not installed.", name)),
        };
        if let Err(reason) = done {
            self.question = Some(Question::Notice(reason));
        }
    }

    /// A new book, laid out like this or else as the user has every one.
    pub(crate) fn blank(&self, is_epub3: bool, layout: Option<&Layout>) -> Book {
        let design = self.design();
        let chapter = self.blank_text(Kind::Chapter, is_epub3);
        let nav_style = self.template("sgc-nav.css");
        Book::create(&Blank {
            is_epub3,
            language: &self.preferences.language_of_books(),
            title: self.words.get("[Title here]"),
            contents: self.words.written("Table of Contents"),
            landmarks: self.words.get("Landmarks"),
            start: self.words.written("Start"),
            layout: layout.or(design.as_ref()),
            chapter: chapter.as_deref(),
            nav_style: nav_style.as_deref(),
        })
    }

    fn about(&self, ctx: &Context, python: &Python, parameter: Option<&str>) -> About {
        let language = self.preferences.locale().replace('-', "_");
        let style = ctx.global_style();
        let visuals = &style.visuals;
        let font = TextStyle::Body.resolve(&style);
        let spoken = self.book().map(crate::spelling::language).filter(|it| !it.is_empty());
        About {
            program: python.libraries(),
            user: self.plugins.user.clone(),
            dictionaries: ["hunspell_dictionaries", "user_dictionaries"]
                .map(|name| self.plugins.user.join(name))
                .into_iter()
                .chain([python.sigil().join("hunspell_dictionaries")])
                .filter(|folder| folder.is_dir())
                .collect(),
            dictionary: spoken.map_or(language.clone(), |spoken| spoken.replace('-', "_")),
            language,
            file: self.open.as_ref().and_then(|open| open.path.clone()),
            is_dark: visuals.dark_mode,
            colours: [
                visuals.panel_fill,
                visuals.extreme_bg_color,
                visuals.text_color(),
                visuals.selection.bg_fill,
                visuals.selection.stroke.color,
            ]
            .map(hex),
            font: format!("Segoe UI,{:.0},-1,5,50,0,0,0,0,0", font.size * 0.75),
            is_automated: parameter.is_some(),
            parameter: parameter.unwrap_or_default().to_string(),
            selected: self.open.as_ref().map(|open| open.selection()).unwrap_or_default(),
        }
    }

    /// Whether a plugin can run now.
    fn can_run(&self, plugin: &Plugin) -> bool {
        self.open.is_some() || plugin.role == Role::Input
    }

    pub(crate) fn plugins_menu(&mut self, ui: &mut Ui) -> Option<Command> {
        let mut chosen = None;
        let found = self.plugins.found().to_vec();
        for role in ROLES {
            let own = found.iter().enumerate().filter(|(_, plugin)| plugin.role == role);
            let own: Vec<(usize, &Plugin)> = own.collect();
            if own.is_empty() {
                continue;
            }
            ui.menu_button(self.words.get(role.name()), |ui| {
                for (place, plugin) in own {
                    let button = Button::new(&plugin.name);
                    let button = ui.add_enabled(self.can_run(plugin), button);
                    if button.on_hover_text(&plugin.description).clicked() {
                        chosen = Some(Command::Plugins(Act::Run(place)));
                        ui.close();
                    }
                }
            });
        }
        ui.separator();
        show_entries(ui, &self.words, &self.keys, &MANAGERS[..1], |_| true).or(chosen)
    }

    /// The buttons of the ones that are launched with one click.
    pub(crate) fn plugin_buttons(&mut self, ui: &mut Ui) -> Option<Command> {
        let names = self.plugins.quick();
        let mut chosen = None;
        for (number, name) in names.iter().enumerate() {
            let Some(place) = self.plugins.place(name) else { continue };
            let plugin = self.plugins.found()[place].clone();
            let is_enabled = self.can_run(&plugin);
            let size = vec2(18.0, 18.0);
            let button = match self.plugins.icon(ui.ctx(), &plugin) {
                Some(icon) => {
                    let image = Image::new(icon).fit_to_exact_size(size).alt_text(name);
                    ui.add_enabled(is_enabled, Button::image(image).frame(false))
                }
                None => ui.add_enabled(is_enabled, Button::new(format!("P{}", number + 1)).small()),
            };
            button
                .widget_info(|| WidgetInfo::labeled(eframe::egui::Role::Button, is_enabled, name));
            if button.on_hover_text(name).clicked() {
                chosen = Some(Command::Plugins(Act::Run(place)));
            }
        }
        chosen
    }

    /// Has the open book be what a plugin made of it, or made in its place.
    pub(crate) fn take_reply(
        &mut self,
        ctx: &Context,
        role: Role,
        reply: &Reply,
        files: &Files,
    ) -> Result<(), String> {
        if role == Role::Input {
            let Some(made) = reply.made(&files.folder) else { return Ok(()) };
            let mut book = Book::open(&made).map_err(|error| match error {
                studio_book::OpenError::Unreadable(reason) => {
                    self.words.with("Cannot open EPUB: %1", &reason)
                }
                studio_book::OpenError::Protected => self.words.with("Cannot open EPUB: %1", "DRM"),
            })?;
            // It is nowhere on disk but in a folder that goes away.
            book.touch();
            let first = book.package().spine.first().cloned();
            self.put(book, None);
            if let (Some(open), Some(first)) = (&mut self.open, first) {
                open.show_file(ctx, &first);
            }
            self.warn_of_broken();
            return Ok(());
        }
        if reply.added.is_empty() && reply.modified.is_empty() && reply.deleted.is_empty() {
            return Ok(());
        }
        self.alter(ctx, &BTreeMap::new(), |book| book.take_reply(reply, &files.folder))
    }

    /// Has the plugins run in the Sigil of this folder, with this Python if it
    /// is not to be its own.
    pub fn set_sigil(&mut self, sigil: &str, python: &str) {
        (self.plugins.settings.sigil, self.plugins.settings.python) = (sigil.into(), python.into());
    }

    /// Has the plugins that came with the program be in this folder.
    pub fn set_program_folder(&mut self, folder: &Path) {
        self.plugins.program = folder.to_path_buf();
        self.plugins.renew();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_is_not_said_to_the_user() {
        let mut said = Said::default();
        let parts: [&[u8]; 6] =
            [b"lendo \xc3", b"\xa9 <", b"b> <?x", b"m <?xm", b"l version='1.0'?>", b"<a/>"];
        let heard: Vec<String> = parts.iter().map(|part| said.hear(part)).collect();
        assert_eq!(heard, ["lendo ", "é ", "<b> ", "<?xm ", "", ""]);
    }

    #[cfg(windows)]
    #[test]
    fn a_crash_says_what_it_was() {
        use std::os::windows::process::ExitStatusExt;
        let status = ExitStatus::from_raw(0xC000_0409);
        assert!(is_crash(status) && !is_crash(ExitStatus::from_raw(1)));
        let said = crash(&Words::default(), status, "ai\n");
        assert_eq!(
            said,
            "Launcher process crashed\nExit code: -1073740791 (0xC0000409) — fail-fast abort \
             (e.g. a Qt widget created before QApplication)\nai"
        );
    }

    #[test]
    fn the_buttons_are_the_ones_of_sigil_until_the_user_says_which() {
        let mut plugins = Plugins::new(Path::new("nada"));
        assert_eq!(plugins.quick(), vec![String::new(); QUICK]);
        plugins.of_sigil = vec![String::new(), "PDFExport".into()];
        assert_eq!((plugins.quick().len(), plugins.quick()[1].as_str()), (QUICK, "PDFExport"));
        plugins.settings.quick = Some(vec!["Outro".into()]);
        assert_eq!(plugins.quick()[..2], ["Outro", ""]);
    }
}
