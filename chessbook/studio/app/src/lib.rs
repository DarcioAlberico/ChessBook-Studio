//! ChessBook Studio, the editor: the window and what its commands do.
//!
//! Copyright (C) 2026 ChessBook Studio contributors.
//! Licensed under the GNU General Public License v3 or later.

mod aria;
mod automate;
mod browser;
mod characters;
mod checkpoints;
mod chess;
mod clipboard;
mod clips;
mod correct;
mod dialogs;
mod editor;
mod file;
mod find;
mod fonts;
mod format;
mod functions;
mod help;
mod here;
mod highlight;
mod ini;
mod keys;
pub mod lang;
#[cfg(target_os = "macos")]
pub mod mac;
mod open;
mod outline;
mod outside;
pub mod pages;
#[cfg(windows)]
mod pdf;
mod picture;
mod plugins;
pub mod prefs;
pub mod preview;
mod print;
mod python;
mod reports;
mod rtl;
mod saved;
mod search;
mod spelling;
mod tab;
mod table;
mod templates;
mod toc;
mod tools;
mod turns;
mod view;
mod viewer;
mod web;

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui::containers::menu::MenuButton;
use eframe::egui::{
    Align, Button, CentralPanel, Context, FullOutput, Id, Key, KeyboardShortcut, Layout, MenuBar,
    Modal, Modifiers, Panel, Popup, ScrollArea, TextEdit, TextStyle, Ui, ViewportCommand,
};
use studio_book::contents::Target;
use studio_book::history::History;
use studio_book::{Book, Kind, Layout as Design, OpenError, Page, SaveError, Word, markup};

use automate::Automation;
use browser::Naming;
use checkpoints::CHECKPOINTS;
use chess::{Chess, is_pgn};
use clipboard::Ring;
use clips::Clips;
use dialogs::{Functions, Keeper, Opened, Replacements};
use editor::{Cursor, Proof};
use file::RECENT;
use find::{Act, Find, Message, Scope, Search, select_all_of};
use format::Manner;
use functions::Found;
use help::{HELP, Help};
use here::Here;
use keys::Keys;
use lang::Words;
use open::{Open, Outcome};
use pages::Link;
use picture::Bench;
use plugins::Plugins;
use prefs::Preferences;
use preview::{Event, Preview};
use print::Printing;
use reports::Which;
use saved::{Shelf, Shelves};
use search::{Change, Finder};
use spelling::{Answer, SPELLING, Speller};
use tab::Tab;
use toc::Toc;
use tools::{INDEXING, OF_EPUB3, REFORMAT, TOOLS, TYPES, Tool};
use view::{Pane, Way, Zooms};
use viewer::Viewer;

pub use outside::Launching;
pub use spelling::folder as user_folder;
pub use web::for_the_page;

pub const NAME: &str = "ChessBook Studio";

/// How long the user stops typing before the page is drawn again.
const PAUSE: Duration = Duration::from_millis(400);

/// What the last searches are stored under.
const FIND: &str = "find";
/// And the words of the index.
const INDEX: &str = "index";
/// And what is set of chess.
const CHESS: &str = "chess";
/// And how the spelling is shown.
const SPELL: &str = "spelling";
/// And how the text is formatted.
const FORMAT: &str = "format";
/// And which report was last seen.
const REPORT: &str = "report";
/// And what the user chose of the plugins and of the automation lists.
const PLUGINS: &str = "plugins";
const LISTS: &str = "lists";
/// And how the user likes the program.
const PREFERRED: &str = "preferences";
/// And how large everything is, the last books, what was copied, and which
/// panels there are.
const ZOOMS: &str = "zooms";
const LAST: &str = "recent";
const COPIED: &str = "copied";
const PANES: &str = "panes";
const CONTENTS: &str = "contents";

pub struct Studio {
    pub words: Words,
    /// Asks for the file to open or to save as, or for the ones to add.
    pub ask: Box<Asking>,
    /// Starts another program.
    pub launch: Box<Launching>,
    open: Option<Open>,
    /// How many books were opened so far.
    shelf: u64,
    hidden_files: bool,
    hidden_page: bool,
    preview: Preview,
    question: Option<Question>,
    find: Find,
    /// The new name of some files, while the user is asked for it.
    naming: Option<Naming>,
    /// The dialog in front, if there is one.
    dialog: Option<Opened>,
    /// Whether the last one was accepted, for who waits for it.
    was_accepted: bool,
    /// The folder of the checkpoints of every book.
    checkpoints: PathBuf,
    /// What the index looks for.
    index: Vec<Word>,
    plugins: Plugins,
    automation: Automation,
    chess: Chess,
    speller: Speller,
    /// The clips and the searches of the user.
    saved: Shelves,
    manner: Manner,
    /// The places to go back to, the last one first to be.
    origins: Vec<(String, Cursor)>,
    /// Whether the window of special characters is open.
    shows_characters: bool,
    /// Whether the list of words has the right ones too.
    shows_every_word: bool,
    /// The report last looked at.
    report: Which,
    /// The line to go to, while the user is asked for it.
    line: Option<String>,
    /// Whether the editor gets the keyboard once no question is in front.
    back_to_text: bool,
    status: String,
    /// What the window is called now.
    title: String,
    leaving: bool,
    preferences: Preferences,
    keys: Keys,
    /// How many times the preferences changed, and as of which one the window is
    /// as they say.
    adoptions: u64,
    dressed: u64,
    /// The language whose letters the system was asked for, if not its own.
    lettered: String,
    zooms: Zooms,
    /// Whether the command being done came from the page.
    is_in_page: bool,
    printing: Option<Printing>,
    clips: Clips,
    toc: Toc,
    /// What the user is choosing for a picture.
    bench: Bench,
    viewer: Viewer,
    /// Which style sheet of the user the page wears, from one, if any.
    page_style: usize,
    copied: Ring,
    /// The last books, the last one first.
    recent: Vec<PathBuf>,
}

/// Shows a file dialog and gives what the user picked, if anything.
pub type Asking = dyn Fn(&Words, Ask) -> Vec<PathBuf>;

pub enum Ask<'a> {
    Open,
    SaveAs(&'a Path),
    /// One or more files to add to the book.
    Add,
    /// An image to add to it.
    Image,
    /// A file of words for the index.
    Words,
    SaveWords,
    /// A file of games to make a book of.
    Pgn,
    /// Where to write something else than a book, whose extension says what.
    Export(&'a Path),
    /// Where to write a book as a folder.
    Folder,
    /// A picture of a diagram.
    Picture,
    /// The program of a chess engine.
    Engine,
    /// The words of a dictionary, or a package with some.
    Dictionary,
    /// Something to put in a chapter, for the book to have too.
    Media,
    /// Clips or searches from elsewhere.
    Entries,
    /// Where to write some, under this name unless the user says another.
    SaveEntries(&'static str),
    /// The zip of a plugin.
    Plugin,
    /// The folder of Sigil, and a Python that is not its own.
    Sigil,
    Python,
    /// Another program, for it to open a file.
    Program,
    /// A folder for some files of the book.
    Into,
    /// The design of a new book, and where to write one.
    Design,
    SaveDesign,
}

enum Question {
    /// Something to read and close.
    Notice(String),
    /// Whether to save before doing something.
    Unsaved(Next),
    Delete {
        files: Vec<String>,
        text: String,
    },
    /// Whether to take selectors out of the style sheets.
    Drop {
        selectors: Vec<(String, usize)>,
        text: String,
    },
    /// Whether files on disk replace the ones of the book.
    Replace {
        sources: Vec<PathBuf>,
        text: String,
    },
    /// Whether to take the last change of the book back, or do it again, though
    /// it loses others.
    Turn {
        is_back: bool,
        text: String,
    },
    /// Whether to have the chapters in this order.
    Sort(Vec<String>),
    /// Whether to put chapters together.
    Merge {
        files: Vec<String>,
        text: String,
    },
    /// Whether to write over a page there is.
    Remake {
        page: Page,
        text: String,
    },
    /// Whether to have the book be as in a checkpoint.
    Restore {
        name: String,
        text: String,
    },
    /// Whether to remove the checkpoints of some books, by their identifiers.
    Forget {
        ids: Vec<String>,
        text: String,
    },
    /// Whether to remove files and folders that are the user's.
    Discard {
        places: Vec<PathBuf>,
        text: String,
    },
    /// Whether to have the files where Sigil would.
    Restructure,
    /// Whether an automation goes on over what was found in the book.
    Flawed(String),
    /// Whether to write in a folder that has files.
    Fill {
        folder: PathBuf,
        text: String,
    },
    /// Whether to write files of the book over others on disk.
    Overwrite {
        places: Vec<(String, PathBuf)>,
        text: String,
    },
}

#[derive(Clone)]
enum Next {
    /// Laid out like this, or else as every one.
    New {
        is_epub3: bool,
        layout: Option<Design>,
    },
    Open(PathBuf),
    Close,
    /// To choose the games of a file for a new book.
    Import(PathBuf),
    Exit,
}

#[derive(Clone, Copy, PartialEq)]
enum Command {
    /// One of the version the user prefers.
    New,
    NewOf {
        is_epub3: bool,
    },
    /// One laid out as the user says.
    NewLaidOut,
    Open,
    /// One of the last books.
    Recent(usize),
    ForgetRecent,
    Save,
    SaveAs,
    SaveCopy,
    Print {
        is_source: bool,
    },
    Close,
    CloseTab,
    CloseOtherTabs,
    /// To the tab after the present one, or before it.
    Tab {
        is_back: bool,
    },
    /// To the next file of the same kind.
    File {
        is_back: bool,
    },
    Exit,
    Undo,
    Redo,
    /// The last change to the files of the book.
    UndoBook,
    RedoBook,
    Cut,
    Copy,
    Paste,
    /// Something that was copied before.
    PasteOld,
    SelectAll,
    DeleteLine,
    Find,
    HideFind,
    Search(Act),
    /// The same in the present file, wherever the panel says.
    SearchHere(Act),
    /// Has the next search begin where the first would.
    RestartSearch,
    Files(browser::Act),
    Tool(Tool),
    Checkpoint(checkpoints::Act),
    Plugins(plugins::Act),
    Automation(automate::Act),
    /// Shows the replacements in Python.
    Functions,
    Chess(chess::Act),
    Spell(spelling::Act),
    Format(format::Act),
    /// Shows what replacing everything would do.
    DryRun,
    ChooseReplacements,
    Shelf(Shelf),
    SaveSearch,
    Mark,
    GoToLine,
    /// Has the lines that are too long go on in the next, or not.
    ToggleWrap,
    /// Keeps the selected text as a clip.
    AddClip,
    /// The one the cursor is in the tag of.
    ViewImage {
        in_tab: bool,
    },
    Picture(picture::Act),
    CyclePageStyle,
    InspectPage,
    Preferences,
    Zoom(Way),
    ZoomPage(Way),
    Focus(Pane),
    Help(Help),
}

/// A command in a menu.
struct Entry {
    label: &'static str,
    command: Command,
    keys: Option<KeyboardShortcut>,
}

const fn entry(label: &'static str, command: Command, modifiers: Modifiers, key: Key) -> Entry {
    Entry { label, command, keys: Some(KeyboardShortcut::new(modifiers, key)) }
}

const fn plain(label: &'static str, command: Command) -> Entry {
    Entry { label, command, keys: None }
}

const CTRL: Modifiers = Modifiers::COMMAND;
const CTRL_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const CTRL_ALT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);

/// The keys are Sigil's.
const FILE: [Entry; 13] = [
    entry("New", Command::New, CTRL, Key::N),
    plain("New EPUB 2", Command::NewOf { is_epub3: false }),
    plain("New EPUB 3", Command::NewOf { is_epub3: true }),
    plain("Create a Custom Empty Epub", Command::NewLaidOut),
    entry("Open...", Command::Open, CTRL, Key::O),
    entry("Save", Command::Save, CTRL, Key::S),
    entry("Save As...", Command::SaveAs, CTRL_SHIFT, Key::S),
    plain("Save A Copy...", Command::SaveCopy),
    entry("Print...", Command::Print { is_source: true }, CTRL, Key::P),
    plain("Print Page...", Command::Print { is_source: false }),
    entry("Close Tab", Command::CloseTab, CTRL, Key::W),
    entry("Close Book", Command::Close, CTRL_SHIFT, Key::W),
    if cfg!(target_os = "macos") {
        entry("Exit", Command::Exit, CTRL, Key::Q)
    } else {
        plain("Exit", Command::Exit)
    },
];
const EDIT: [Entry; 8] = [
    entry("Undo", Command::Undo, CTRL, Key::Z),
    entry("Redo", Command::Redo, CTRL, Key::Y),
    entry("Cut", Command::Cut, CTRL, Key::X),
    entry("Copy", Command::Copy, CTRL, Key::C),
    entry("Paste", Command::Paste, CTRL, Key::V),
    entry("Paste From Clipboard History...", Command::PasteOld, CTRL_ALT, Key::V),
    entry("Select All", Command::SelectAll, CTRL, Key::A),
    entry("Delete Line", Command::DeleteLine, CTRL, Key::D),
];
const EDIT_BOOK: [Entry; 2] = [
    entry("Undo Book Change", Command::UndoBook, CTRL_ALT, Key::Z),
    entry("Redo Book Change", Command::RedoBook, CTRL_ALT, Key::Y),
];
const PREFERENCES: [Entry; 1] =
    [entry("Preferences...", Command::Preferences, Modifiers::NONE, Key::F5)];
const SEARCH: [Entry; 17] = [
    entry("Find and Replace...", Command::Find, CTRL, Key::F),
    entry("Find Next", Command::Search(Act::Next), CTRL, Key::G),
    entry("Find Previous", Command::Search(Act::Previous), CTRL_SHIFT, Key::G),
    entry("Replace", Command::Search(Act::Replace), CTRL, Key::R),
    entry("Replace/Find Next", Command::Search(Act::ReplaceNext), CTRL, Key::CloseBracket),
    entry("Replace/Find Previous", Command::Search(Act::ReplacePrevious), CTRL, Key::OpenBracket),
    entry("Replace All", Command::Search(Act::ReplaceAll), CTRL_ALT, Key::A),
    entry("Count All", Command::Search(Act::Count), CTRL_ALT, Key::N),
    plain("Dry Run Replace All", Command::DryRun),
    plain("Filter Replacements", Command::ChooseReplacements),
    entry("Saved Searches...", Command::Shelf(Shelf::Searches), CTRL_ALT, Key::F),
    plain("Save Search", Command::SaveSearch),
    plain("Python Function Replace...", Command::Functions),
    entry("Mark Selected Text", Command::Mark, CTRL_SHIFT, Key::M),
    entry("Go To Line...", Command::GoToLine, CTRL, Key::Slash),
    plain("Restart Current Search", Command::RestartSearch),
    plain("Hide Find & Replace...", Command::HideFind),
];
const SEARCH_HERE: [Entry; 4] = [
    plain("Find Next In File", Command::SearchHere(Act::Next)),
    plain("Replace Next In File", Command::SearchHere(Act::ReplaceNext)),
    plain("Replace All In File", Command::SearchHere(Act::ReplaceAll)),
    plain("Count All In File", Command::SearchHere(Act::Count)),
];

const MANAGERS: [Entry; 2] = [
    plain("Manage Plugins", Command::Plugins(plugins::Act::Manage)),
    plain("Manage Automation Lists", Command::Automation(automate::Act::Manage)),
];

/// What is in no menu of its own here.
const SHELVES: [Entry; 1] =
    [entry("Clip Editor...", Command::Shelf(Shelf::Clips), CTRL_ALT, Key::C)];

impl Command {
    /// Whether whatever has the keyboard does it by itself.
    fn is_of_the_field(self) -> bool {
        use Command::{Copy, Cut, Paste, Redo, SelectAll, Undo};
        matches!(self, Undo | Redo | Cut | Copy | Paste | SelectAll)
            || self == Command::Files(browser::Act::Delete)
    }
}

impl Default for Studio {
    fn default() -> Studio {
        Studio {
            words: Words::system(),
            ask: Box::new(ask),
            launch: Box::new(outside::launch),
            open: None,
            shelf: 0,
            hidden_files: false,
            hidden_page: false,
            preview: Preview::default(),
            question: None,
            find: Find::default(),
            naming: None,
            dialog: None,
            was_accepted: false,
            checkpoints: checkpoints::folder(&spelling::folder()),
            index: Vec::new(),
            plugins: Plugins::new(&spelling::folder()),
            automation: Automation::new(&spelling::folder()),
            chess: Chess::default(),
            speller: Speller::default(),
            saved: Shelves::default(),
            manner: Manner::default(),
            origins: Vec::new(),
            shows_characters: false,
            shows_every_word: false,
            report: Which::default(),
            line: None,
            back_to_text: false,
            status: String::new(),
            title: String::new(),
            leaving: false,
            preferences: Preferences::default(),
            keys: Keys::new(&keys::Chosen::new()),
            // The usual ones are to be put on too.
            adoptions: 1,
            dressed: 0,
            lettered: String::new(),
            zooms: Zooms::default(),
            is_in_page: false,
            printing: None,
            clips: Clips::default(),
            toc: Toc::default(),
            bench: Bench::default(),
            viewer: Viewer::default(),
            page_style: 1,
            copied: Ring::default(),
            recent: Vec::new(),
        }
    }
}

fn ask(words: &Words, ask: Ask) -> Vec<PathBuf> {
    let dialog = rfd::FileDialog::new();
    let books = || rfd::FileDialog::new().add_filter("EPUB", &["epub"]);
    match ask {
        Ask::Open => books().set_title(words.get("Open File")).pick_file().into_iter().collect(),
        Ask::SaveAs(present) => books()
            .set_title(words.get("Save As"))
            .set_directory(present.parent().unwrap_or(Path::new("")))
            .set_file_name(present.file_name().unwrap_or_default().to_string_lossy())
            .save_file()
            .into_iter()
            .collect(),
        Ask::Add => {
            dialog.set_title(words.get("Add Existing Files...")).pick_files().unwrap_or_default()
        }
        Ask::Image => dialog
            .set_title(words.get("Add Cover"))
            .add_filter(words.get("Images"), &["png", "jpg", "jpeg", "gif", "webp"])
            .pick_file()
            .into_iter()
            .collect(),
        Ask::Words => dialog
            .set_title(words.get("Index Editor"))
            .add_filter("TXT", &["txt"])
            .pick_file()
            .into_iter()
            .collect(),
        Ask::SaveWords => dialog
            .set_title(words.get("Index Editor"))
            .add_filter("TXT", &["txt"])
            .set_file_name("index.txt")
            .save_file()
            .into_iter()
            .collect(),
        Ask::Pgn => dialog
            .set_title(words.get("Import PGN"))
            .add_filter("PGN", &["pgn"])
            .pick_file()
            .into_iter()
            .collect(),
        Ask::Export(present) => {
            let extension = present.extension().unwrap_or_default().to_string_lossy();
            dialog
                .set_title(words.get("Save As"))
                .add_filter(extension.to_uppercase(), &[extension])
                .set_directory(present.parent().unwrap_or(Path::new("")))
                .set_file_name(present.file_name().unwrap_or_default().to_string_lossy())
                .save_file()
                .into_iter()
                .collect()
        }
        Ask::Folder => dialog
            .set_title(words.get("Choose an empty folder for the book"))
            .pick_folder()
            .into_iter()
            .collect(),
        Ask::Picture => dialog
            .set_title(words.get("Read Diagram from Image"))
            .add_filter(words.get("Images"), &["png", "jpg", "jpeg", "gif", "webp"])
            .pick_file()
            .into_iter()
            .collect(),
        Ask::Dictionary => dialog
            .set_title(words.get("Add Dictionary..."))
            .add_filter(words.get("Dictionaries"), &["dic", "oxt"])
            .pick_file()
            .into_iter()
            .collect(),
        Ask::Media => dialog
            .set_title(words.get("Insert File"))
            .add_filter(words.get("Images"), &["png", "jpg", "jpeg", "gif", "webp", "svg"])
            .add_filter("Audio", &["mp3", "m4a", "ogg", "opus", "wav"])
            .add_filter("Video", &["mp4", "m4v", "webm", "ogv"])
            .pick_file()
            .into_iter()
            .collect(),
        Ask::Entries => dialog
            .set_title(words.get("Import Entries"))
            .add_filter("INI, CSV, TXT", &["ini", "csv", "txt"])
            .pick_file()
            .into_iter()
            .collect(),
        Ask::SaveEntries(name) => dialog
            .set_title(words.get("Export..."))
            .add_filter("INI", &["ini"])
            .add_filter("CSV", &["csv"])
            .add_filter("TXT", &["txt"])
            .set_file_name(name)
            .save_file()
            .into_iter()
            .collect(),
        Ask::Plugin => dialog
            .set_title(words.get("Add Plugin"))
            .add_filter("ZIP", &["zip"])
            .pick_file()
            .into_iter()
            .collect(),
        Ask::Sigil => {
            dialog.set_title(words.get("Folder of Sigil")).pick_folder().into_iter().collect()
        }
        Ask::Python => {
            let dialog = dialog.set_title(words.get("Path to Interpreter Executable"));
            let dialog = if cfg!(windows) { dialog.add_filter("EXE", &["exe"]) } else { dialog };
            dialog.pick_file().into_iter().collect()
        }
        Ask::Program => {
            let dialog = dialog.set_title(words.get("Open With"));
            let dialog = if cfg!(windows) { dialog.add_filter("EXE", &["exe"]) } else { dialog };
            dialog.pick_file().into_iter().collect()
        }
        Ask::Into => dialog.set_title(words.get("Save As")).pick_folder().into_iter().collect(),
        Ask::Design => dialog
            .set_title(words.get("Load Design..."))
            .add_filter("INI", &["ini"])
            .pick_file()
            .into_iter()
            .collect(),
        Ask::SaveDesign => dialog
            .set_title(words.get("Save Design..."))
            .add_filter("INI", &["ini"])
            .set_file_name(templates::DESIGN)
            .save_file()
            .into_iter()
            .collect(),
        Ask::Engine => {
            let dialog = dialog.set_title(words.get("Choose a UCI engine"));
            let dialog = if cfg!(windows) { dialog.add_filter("EXE", &["exe"]) } else { dialog };
            dialog.pick_file().into_iter().collect()
        }
    }
}

impl eframe::App for Studio {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.mind_closing(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.show(ui);
        self.refresh_page(ui.ctx(), frame.embedded_views());
        self.follow_cursor();
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, FIND, &self.find);
        let words = self.index.iter().map(|word| (&word.pattern, &word.entry));
        eframe::set_value(storage, INDEX, &words.collect::<Vec<_>>());
        eframe::set_value(storage, CHESS, &self.chess.kept());
        let Manner { keeps_attributes, hides_buttons } = self.manner;
        eframe::set_value(storage, FORMAT, &(keeps_attributes, hides_buttons));
        eframe::set_value(storage, REPORT, &self.report);
        eframe::set_value(storage, PLUGINS, &self.plugins.settings);
        eframe::set_value(storage, LISTS, &self.automation.quick);
        eframe::set_value(storage, PREFERRED, &self.preferences);
        eframe::set_value(storage, SPELL, &(self.speller.is_shown, self.shows_every_word));
        eframe::set_value(storage, ZOOMS, &self.zooms);
        eframe::set_value(storage, LAST, &self.recent);
        let kept = self.preferences.kept_copies.min(self.copied.0.len());
        eframe::set_value(storage, COPIED, &self.copied.0[..kept].to_vec());
        let panes = (self.hidden_files, self.hidden_page, self.clips.is_shown);
        eframe::set_value(storage, PANES, &panes);
        eframe::set_value(storage, CONTENTS, &self.toc.is_shown);
    }

    fn on_exit(&mut self) {
        self.chess.end();
        // A plugin may be running in it.
        self.dialog = None;
        python::finish();
    }

    fn output_hook(&mut self, ctx: &Context, output: &mut FullOutput) {
        self.preview.arrange(ctx, output);
    }
}

impl Studio {
    /// Takes back what was stored when the program last closed. `sigil` is where
    /// the settings of Sigil are, for who opens the program for the first time.
    pub fn restore(&mut self, storage: &dyn eframe::Storage, sigil: &Path) {
        self.find = eframe::get_value(storage, FIND).unwrap_or_default();
        let words: Vec<(String, String)> = eframe::get_value(storage, INDEX).unwrap_or_default();
        self.index = words.into_iter().map(|(pattern, entry)| Word { pattern, entry }).collect();
        self.chess.restore(eframe::get_value(storage, CHESS).unwrap_or_default());
        (self.speller.is_shown, self.shows_every_word) =
            eframe::get_value(storage, SPELL).unwrap_or_default();
        self.report = eframe::get_value(storage, REPORT).unwrap_or_default();
        self.plugins.settings = eframe::get_value(storage, PLUGINS).unwrap_or_default();
        self.automation.quick = eframe::get_value(storage, LISTS).unwrap_or_default();
        if let Some((keeps_attributes, hides_buttons)) = eframe::get_value(storage, FORMAT) {
            self.manner = Manner { keeps_attributes, hides_buttons };
        }
        self.zooms = eframe::get_value(storage, ZOOMS).unwrap_or_default();
        self.recent = eframe::get_value(storage, LAST).unwrap_or_default();
        self.copied = Ring(eframe::get_value(storage, COPIED).unwrap_or_default());
        (self.hidden_files, self.hidden_page, self.clips.is_shown) =
            eframe::get_value(storage, PANES).unwrap_or_default();
        self.toc.is_shown = eframe::get_value(storage, CONTENTS).unwrap_or_default();
        match eframe::get_value(storage, PREFERRED) {
            Some(preferences) => self.adopt(preferences),
            None => self.take_from_sigil(sigil),
        }
    }

    pub fn book(&self) -> Option<&Book> {
        self.open.as_ref().map(|open| &open.book)
    }

    /// Begins with what the program was asked to open: a book, or games to make
    /// one of.
    pub fn start(&mut self, path: &Path) {
        if is_pgn(&path.to_string_lossy()) {
            self.import_games(path.to_path_buf());
        } else {
            self.open(path);
        }
    }

    /// Opens a book in place of the present one, whose changes are lost.
    pub fn open(&mut self, path: &Path) {
        let notice = match Book::open(path) {
            Ok(book) => {
                let notice = book.problem().map(|problem| match problem.split_once(": ") {
                    Some((opf, reason)) => format!("{opf}: {}", self.words.told(reason)),
                    None => self.words.get(problem).to_string(),
                });
                self.put(book, Some(path.to_path_buf()));
                self.note_recent(path);
                self.mend_if(self.preferences.mends_on_open);
                self.warn_of_broken();
                notice
            }
            Err(OpenError::Protected) => Some(
                self.words
                    .get(
                        "The creator of this file has encrypted it with DRM. \
                         Sigil cannot open such files.",
                    )
                    .replace("Sigil", NAME),
            ),
            Err(OpenError::Unreadable(reason)) => {
                let reason = format!("{}\n{reason}", path.display());
                Some(self.words.with("Cannot open EPUB: %1", &reason))
            }
        };
        self.question = notice.map(Question::Notice);
    }

    /// Has `book` be the open one.
    fn put(&mut self, book: Book, path: Option<PathBuf>) {
        self.close_book();
        self.shelf += 1;
        self.open = Some(Open::new(book, path, self.shelf));
    }

    /// Begins a book in place of the present one, whose changes are lost.
    fn begin(&mut self, ctx: &Context, is_epub3: bool, layout: Option<&Design>) {
        let book = self.blank(is_epub3, layout);
        let first = book.package().spine.first().cloned();
        self.put(book, None);
        if let (Some(open), Some(first)) = (&mut self.open, first) {
            open.show_file(ctx, &first);
        }
    }

    /// The path the book is saved under, or would be if it had one.
    fn present_path(&self) -> PathBuf {
        let path = self.open.as_ref().and_then(|open| open.path.clone());
        path.unwrap_or_else(|| self.words.get("untitled.epub").into())
    }

    fn save_as(&mut self, ctx: &Context) -> bool {
        let path = (self.ask)(&self.words, Ask::SaveAs(&self.present_path())).pop();
        path.is_some_and(|path| self.save_book(ctx, Some(path)))
    }

    /// Whether the book is now on disk as it is here. One that has no path yet
    /// is asked for it.
    fn save_book(&mut self, ctx: &Context, path: Option<PathBuf>) -> bool {
        let Some(open) = &mut self.open else { return true };
        let Some(path) = path.or_else(|| open.path.clone()) else {
            return self.save_as(ctx);
        };
        self.mind_outside(ctx, true);
        self.settle(ctx);
        let mended = if self.preferences.mends_on_save { self.mend_broken() } else { 0 };
        let Some(open) = &mut self.open else { return true };
        match open.book.save(&path) {
            Ok(()) => {
                self.status = self.words.with("Saved: %1", &path.display().to_string());
                if mended > 0 {
                    let mended = self.words.with("Chapters mended: %1", &mended.to_string());
                    self.status = format!("{} {mended}", self.status);
                }
                open.path = Some(path.clone());
                // It has the date of now.
                open.follow(ctx, &BTreeMap::new());
                self.note_recent(&path);
                self.warn_of_broken();
                true
            }
            Err(error) => {
                self.question = Some(self.unsaved(&error));
                false
            }
        }
    }

    /// Says why the book was not written.
    fn unsaved(&self, error: &SaveError) -> Question {
        let reason = match error {
            SaveError::Refused(refusal) => self.refused(refusal),
            SaveError::Unwritten(reason) => reason.clone(),
        };
        Question::Notice(self.words.with("Cannot save EPUB: %1", &reason))
    }

    fn run(&mut self, ctx: &Context, command: Command) {
        match command {
            Command::New => {
                let is_epub3 = self.preferences.is_epub3;
                self.go_on(ctx, Next::New { is_epub3, layout: None });
            }
            Command::NewOf { is_epub3 } => self.go_on(ctx, Next::New { is_epub3, layout: None }),
            Command::NewLaidOut => {
                let dialog = dialogs::EmptyBook::new(self.design(), self.preferences.is_epub3);
                self.dialog = Some(Opened::new(dialog));
            }
            Command::Preferences => {
                let dialog = dialogs::Preferences::new(&self.preferences, &self.speller);
                self.dialog = Some(Opened::new(dialog));
            }
            Command::Open => {
                if let Some(path) = (self.ask)(&self.words, Ask::Open).pop() {
                    self.go_on(ctx, Next::Open(path));
                }
            }
            Command::Recent(place) => {
                if let Some(path) = self.recent_book(place) {
                    self.go_on(ctx, Next::Open(path));
                }
            }
            Command::ForgetRecent => self.recent.clear(),
            Command::Save => {
                self.save_book(ctx, None);
            }
            Command::SaveCopy => self.save_copy(ctx),
            Command::Print { is_source } => self.print(ctx, is_source),
            Command::Close => {
                if self.open.is_some() {
                    self.go_on(ctx, Next::Close);
                }
            }
            Command::SaveAs => {
                if self.open.is_some() {
                    self.save_as(ctx);
                }
            }
            Command::CloseTab => {
                if let Some(open) = &mut self.open {
                    open.close(open.active);
                }
            }
            Command::CloseOtherTabs | Command::Tab { .. } | Command::File { .. } => {
                if let Some(open) = &mut self.open {
                    open.turn(ctx, command);
                    self.back_to_text = true;
                }
            }
            Command::Exit => self.go_on(ctx, Next::Exit),
            Command::Find => self.open_find(),
            Command::HideFind => self.hide_find(ctx),
            Command::Search(act) => self.search(ctx, act, self.find.search()),
            Command::SearchHere(act) => {
                let search = Search { scope: Scope::File, ..self.find.search() };
                self.search(ctx, act, search);
            }
            Command::RestartSearch => {
                if let Some(open) = &mut self.open {
                    open.restarts = true;
                    self.tell(Message::Note(self.words.get("Search will restart").into()));
                }
            }
            Command::Zoom(way) => self.zoom(way),
            Command::ZoomPage(way) => self.zoom_page(way),
            Command::Focus(pane) => self.focus(ctx, pane),
            Command::Help(help) => self.help(ctx, help),
            Command::Files(act) => self.manage(ctx, act),
            Command::Tool(tool) => self.use_tool(ctx, tool),
            Command::Checkpoint(act) => self.do_checkpoint(ctx, act),
            Command::Plugins(act) => self.do_plugins(ctx, act),
            Command::Automation(act) => self.do_automation(act),
            Command::Functions => self.show_functions(),
            Command::Chess(act) => self.do_chess(ctx, act),
            Command::Spell(act) => self.spell(ctx, act),
            Command::Format(act) => self.format(ctx, act),
            Command::UndoBook => self.turn_book(ctx, true),
            Command::RedoBook => self.turn_book(ctx, false),
            Command::DryRun => self.show_replacements(false),
            Command::ChooseReplacements => self.show_replacements(true),
            Command::Shelf(shelf) => self.show_shelf(shelf, |keeper| keeper),
            Command::SaveSearch => {
                let name = self.words.get("Unnamed Search").to_string();
                self.show_shelf(Shelf::Searches, |keeper| keeper.with_present(&name));
            }
            Command::AddClip => {
                let editor = self.open.as_mut().and_then(Open::editor);
                let text = editor.map_or("", |editor| editor.selected()).to_string();
                if !text.is_empty() {
                    self.show_shelf(Shelf::Clips, |keeper| keeper.with_clip(&text));
                }
            }
            Command::ToggleWrap => {
                self.preferences.wraps = !self.preferences.wraps;
                self.back_to_text = true;
            }
            Command::ViewImage { in_tab } => self.view_image_here(ctx, in_tab),
            Command::Picture(act) => self.change_picture(ctx, act),
            Command::Undo if self.picture_history().is_some() => {
                self.change_picture(ctx, picture::Act::Undo);
            }
            Command::Redo if self.picture_history().is_some() => {
                self.change_picture(ctx, picture::Act::Redo);
            }
            Command::CyclePageStyle => self.cycle_page_style(),
            Command::InspectPage => self.preview.inspect(),
            _ => self.edit(ctx, command),
        }
        self.settle(ctx);
    }

    /// Does a command of the file being edited, if there is one.
    fn edit(&mut self, ctx: &Context, command: Command) {
        let Some(editor) = self.open.as_mut().and_then(Open::editor) else { return };
        match command {
            Command::Undo => editor.undo(),
            Command::Redo => editor.redo(),
            Command::Cut => editor.cut(ctx),
            Command::Copy => editor.copy(ctx),
            // It comes back as an event, to who has the keyboard.
            Command::Paste => ctx.send_viewport_cmd(ViewportCommand::RequestPaste),
            Command::SelectAll => editor.select_all(),
            Command::DeleteLine => editor.delete_line(),
            Command::Mark => editor.mark_selection(),
            Command::GoToLine => {
                self.line = Some(String::new());
                return;
            }
            Command::PasteOld => {
                let dialog = dialogs::Clipboard::new(&self.copied);
                self.dialog = Some(Opened::new(dialog));
                return;
            }
            _ => return,
        }
        ctx.memory_mut(|memory| memory.request_focus(editor.id()));
    }

    fn settle(&mut self, ctx: &Context) {
        if let Some(open) = &mut self.open {
            open.settle(ctx.input(|input| input.time));
        }
    }

    fn open_find(&mut self) {
        let editor = self.open.as_mut().and_then(Open::editor);
        self.find.open(editor.map_or("", |editor| editor.selected()));
    }

    fn hide_find(&mut self, ctx: &Context) {
        self.find.shown = false;
        if let Some(editor) = self.open.as_mut().and_then(Open::editor) {
            ctx.memory_mut(|memory| memory.request_focus(editor.id()));
        }
    }

    /// Shows the clips or the searches, with what `add` puts among them.
    fn show_shelf(&mut self, shelf: Shelf, add: impl FnOnce(Keeper) -> Keeper) {
        match self.saved.of(shelf).rows() {
            Ok(rows) => {
                let keeper = Keeper::new(shelf, rows.clone(), self.find.search());
                self.dialog = Some(Opened::new(add(keeper)));
            }
            Err(problem) => self.question = Some(Question::Notice(problem)),
        }
    }

    /// Shows each place that replacing everything would change, to see them or
    /// to choose which are to be.
    fn show_replacements(&mut self, is_choice: bool) {
        if self.find.query.text.is_empty() {
            return self.open_find();
        }
        let Some(open) = &self.open else { return };
        let search = self.find.search();
        let changes = self.changes(&search);
        let said = match changes {
            Ok(changes) if changes.is_empty() => {
                Message::Note(self.words.get("No matches found").into())
            }
            Ok(changes) => {
                let file = |(path, own): (String, _)| {
                    let text = open.text(&path).into_owned();
                    (path, text, own)
                };
                let files = changes.into_iter().map(file).collect();
                self.dialog = Some(Opened::new(Replacements::new(files, is_choice)));
                return;
            }
            Err(problem) => Message::Problem(problem),
        };
        self.tell(said);
    }

    /// Says how a search went, in its panel or in the status line.
    pub(crate) fn tell(&mut self, message: Message) {
        if !self.find.shown {
            let (Message::Note(text) | Message::Problem(text)) = &message;
            self.status.clone_from(text);
        }
        self.find.message = Some(message);
    }

    pub(crate) fn count_every(&self, search: &Search) -> Result<usize, String> {
        let Some(open) = &self.open else { return Ok(0) };
        open.count(&search.query.compile()?, search.scope, search.wrap)
    }

    /// Everything that a search would change.
    fn changes(&self, search: &Search) -> Result<Vec<(String, Vec<Change>)>, String> {
        let Some(open) = &self.open else { return Ok(Vec::new()) };
        let Search { query, replacement, scope, wrap } = search;
        let finder = query.compile()?;
        let Some(name) = functions::named(replacement) else {
            return open.changes(&finder, replacement, *scope, *wrap);
        };
        let found = open.found(&finder, *scope, *wrap)?;
        let new = self.ask_function(name, &finder, &found)?;
        let change = |(found, new): (Found, Vec<String>)| {
            let ranges = found.all.iter().filter_map(|groups| groups.first()?.clone());
            (found.path, ranges.zip(new).collect())
        };
        Ok(found.into_iter().zip(new).map(change).collect())
    }

    /// What the function with this name has go in the place of what was found.
    fn ask_function(
        &self,
        name: &str,
        finder: &Finder,
        found: &[Found],
    ) -> Result<Vec<Vec<String>>, String> {
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let all = functions::read(&self.plugins.user)?;
        let missing = || self.words.with("There is no function called %1.", name);
        let code = all.get(name).ok_or_else(missing)?;
        let python = self.plugins.python();
        let python = python.map_err(|(said, what)| self.words.with(said, &what))?;
        let metadata = self.book().map(Book::metadata_source).unwrap_or_default();
        functions::replacements(&python, (name, code), &metadata, &finder.names(), found)
    }

    fn show_functions(&mut self) {
        match functions::read(&self.plugins.user) {
            Ok(all) => {
                let present = functions::named(&self.find.replacement);
                self.dialog = Some(Opened::new(Functions::new(all, present)));
            }
            Err(reason) => self.question = Some(Question::Notice(reason)),
        }
    }

    /// Replaces what is selected, if it is what `finder` finds.
    fn replace_here(
        &mut self,
        finder: &Finder,
        replacement: &str,
    ) -> Result<Option<Range<usize>>, String> {
        let Some(open) = &mut self.open else { return Ok(None) };
        let Some(name) = functions::named(replacement) else {
            return open.replace(finder, replacement);
        };
        let Some(found) = open.found_here(finder)? else { return Ok(None) };
        let new = self.ask_function(name, finder, &[found])?;
        let new = new.first().and_then(|new| new.first());
        Ok(self.open.as_mut().zip(new).and_then(|(open, new)| open.replace_selected(new)))
    }

    pub(crate) fn replace_every(
        &mut self,
        ctx: &Context,
        search: &Search,
    ) -> Result<usize, String> {
        // Nothing is replaced anywhere unless everything can be.
        let changes = self.changes(search)?;
        let Some(open) = &mut self.open else { return Ok(0) };
        let count = open.apply(&changes);
        self.settle(ctx);
        Ok(count)
    }

    fn search(&mut self, ctx: &Context, act: Act, search: Search) {
        if self.find.query.text.is_empty() {
            return self.open_find();
        }
        if self.open.is_none() {
            return;
        }
        self.find.remember(act);
        if matches!(act, Act::Count | Act::ReplaceAll) {
            let (done, said) = if act == Act::Count {
                (self.count_every(&search), "Matches found: %1")
            } else {
                (self.replace_every(ctx, &search), "Replacements made: %1")
            };
            let message = match done {
                Ok(0) => Message::Note(self.words.get("No matches found").into()),
                Ok(count) => Message::Note(self.words.with(said, &count.to_string())),
                Err(problem) => Message::Problem(problem),
            };
            return self.tell(message);
        }
        let Search { query, replacement, scope, wrap } = search;
        let done = query.compile().and_then(|finder| {
            let back = matches!(act, Act::Previous | Act::ReplacePrevious);
            match act {
                Act::Replace | Act::ReplaceNext | Act::ReplacePrevious => {
                    let new = self.replace_here(&finder, &replacement)?;
                    let editor = self.open.as_mut().and_then(Open::editor);
                    if let (Some(new), Some(editor)) = (new, editor) {
                        if act == Act::Replace {
                            return Ok(String::new());
                        }
                        editor.go(Cursor::at(if back { new.start } else { new.end }));
                    }
                }
                _ => {}
            }
            let Some(open) = &mut self.open else { return Ok(String::new()) };
            let said = match open.find(ctx, &finder, scope, back, wrap)? {
                Outcome::Found { again: false } => "",
                Outcome::Found { again: true } => "The search began again.",
                Outcome::Nothing if wrap => "No matches found",
                Outcome::Nothing => "End of search",
            };
            Ok(self.words.get(said).to_string())
        });
        self.tell(match done {
            Ok(note) => Message::Note(note),
            Err(problem) => Message::Problem(problem),
        });
    }

    /// Does what would lose the changes of the present book, asking first if
    /// there are any.
    fn go_on(&mut self, ctx: &Context, next: Next) {
        self.mind_outside(ctx, true);
        if self.book().is_some_and(Book::is_modified) {
            self.question = Some(Question::Unsaved(next));
        } else {
            self.go(ctx, next);
        }
    }

    fn go(&mut self, ctx: &Context, next: Next) {
        match next {
            Next::New { is_epub3, layout } => self.begin(ctx, is_epub3, layout.as_ref()),
            Next::Close => self.close_book(),
            Next::Open(path) => self.open(&path),
            Next::Import(path) => self.import_games(path),
            Next::Exit => {
                self.leaving = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    /// Asks about unsaved changes when the window is told to close. A minimized
    /// window is told so too, and nothing is drawn in one: this is not to wait
    /// for [`Studio::show`].
    pub fn mind_closing(&mut self, ctx: &Context) {
        let closing = ctx.input(|input| input.viewport().close_requested()) && !self.leaving;
        if closing {
            self.mind_outside(ctx, true);
        }
        if closing && self.book().is_some_and(Book::is_modified) {
            self.question = Some(Question::Unsaved(Next::Exit));
            for command in [
                ViewportCommand::CancelClose,
                ViewportCommand::Minimized(false),
                ViewportCommand::Focus,
            ] {
                ctx.send_viewport_cmd(command);
            }
        }
    }

    /// Does what the system asked for.
    #[cfg(target_os = "macos")]
    fn mind_system(&mut self, ctx: &Context) {
        let (files, quits) = mac::take(ctx);
        // Only one book is open at a time.
        if quits {
            self.go_on(ctx, Next::Exit);
        } else if let Some(path) = files.into_iter().next() {
            let is_games = is_pgn(&path.to_string_lossy());
            self.go_on(ctx, if is_games { Next::Import(path) } else { Next::Open(path) });
        }
    }

    /// The whole window but the page, which needs the real one.
    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.dress(&ctx);
        self.copied.mind_pasted(&ctx);
        let (mut command, mut is_in_page) = (None, false);
        let is_asking = self.question.is_some()
            || self.line.is_some()
            || self.naming.is_some()
            || self.dialog.is_some()
            || self.automation.is_running();
        if !is_asking {
            command = self.keys.pressed(&ctx);
            if self.find.shown
                && !Popup::is_any_open(&ctx)
                && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
            {
                self.hide_find(&ctx);
            }
            self.mind_outside(&ctx, false);
            #[cfg(target_os = "macos")]
            self.mind_system(&ctx);
            let dropped: Vec<PathBuf> = ctx.input(|input| {
                input.raw.dropped_files.iter().map(|file| file.path().to_path_buf()).collect()
            });
            let is_book = |path: &&PathBuf| {
                path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("epub"))
            };
            let games = dropped.iter().find(|path| is_pgn(&path.to_string_lossy()));
            if let Some(games) = games.filter(|_| self.open.is_none()) {
                self.go_on(&ctx, Next::Import(games.clone()));
            } else if let Some(book) = dropped.iter().find(is_book).or(dropped.first())
                && (self.open.is_none() || is_book(&book))
            {
                self.go_on(&ctx, Next::Open(book.clone()));
            } else if !dropped.is_empty() && self.preferences.takes_drops {
                self.add_existing(&ctx, dropped);
            }
        }
        for event in self.preview.events() {
            match event {
                Event::Keys(keys) if !is_asking => {
                    command = self.keys.by_page(&keys).or(command);
                    is_in_page = true;
                }
                Event::Zoom(way) => self.zoom_page(way),
                // A PDF is printed too, and is not there yet.
                Event::Printed if self.is_writing_pdf() => {}
                Event::Printed => self.end_printing(),
                Event::Pdf(written) => self.take_pdf(written),
                // The source is there in the place of the page.
                Event::Mark(_) | Event::Spot { .. } if self.printing.is_some() => {}
                Event::Keys(_) => {}
                Event::Follow(link) => self.follow(&ctx, link),
                Event::Mark(mark) => self.go_in_page(&ctx, |text| markup::mark(text, &mark)),
                Event::Spot { path, node } => {
                    self.go_in_page(&ctx, |text| markup::locate(text, &path, node));
                }
            }
        }

        Panel::top("menu").show(ui, |ui| command = self.menu(ui).or(command));
        let has_text = self.open.as_mut().and_then(Open::editor).is_some();
        // Without a text too, or all the rest would move when one opens.
        if self.open.is_some() && !self.manner.hides_buttons {
            Panel::top("format").show(ui, |ui| {
                ui.add_enabled_ui(has_text, |ui| {
                    command = self.format_buttons(ui).or(command);
                });
            });
        }
        Panel::bottom("status").show(ui, |ui| self.status_line(ui));
        if let Some(open) = &mut self.open {
            open.select_active();
        }
        let mut target = None;
        if self.open.is_some() && (!self.hidden_files || self.toc.is_shown) {
            Panel::left("files").default_size(260.0).show(ui, |ui| {
                if self.hidden_files {
                    target = self.contents_pane(ui);
                    return;
                }
                if self.toc.is_shown {
                    let half = ui.available_height() / 2.0;
                    let pane = Panel::bottom("contents").resizable(true).default_size(half);
                    pane.show(ui, |ui| target = self.contents_pane(ui));
                }
                command = self.files(ui).or(command);
            });
        }
        if let Some(Target { path, id }) = target {
            self.follow(&ctx, Link::File(path, id));
            self.back_to_text = true;
        }
        if let Some(open) = &self.open {
            self.chess.mind(open);
        }
        if self.clips.is_shown {
            Panel::right("clips")
                .default_size(220.0)
                .show(ui, |ui| command = self.clips_pane(ui).or(command));
        }
        if self.chess.is_shown {
            Panel::right("chess").default_size(330.0).show(ui, |ui| self.chess_pane(ui));
        }
        if !self.hidden_page && self.open.is_some() {
            let half = ui.available_width() / 2.0;
            // Beside the chess it has a width of its own, or it would leave no
            // room for the source.
            let name = if self.chess.is_shown { "page beside chess" } else { "page" };
            Panel::right(name)
                .default_size(half)
                .show(ui, |ui| command = self.page(ui).or(command));
        }
        if self.find.shown && self.open.is_some() {
            Panel::bottom("find").show(ui, |ui| {
                command = self.find.show(ui, &self.words).or(command);
            });
        }
        // egui refuses it while the last frame had a modal.
        if self.back_to_text && ctx.memory(|memory| memory.top_modal_layer().is_none()) {
            self.back_to_text = false;
            if let Some(editor) = self.open.as_mut().and_then(Open::editor) {
                ctx.memory_mut(|memory| memory.request_focus(editor.id()));
            }
        }
        CentralPanel::default().show(ui, |ui| command = self.source(ui).or(command));
        self.show_characters(&ctx);
        self.show_viewer(&ctx);
        self.settle(&ctx);
        self.automate(&ctx);
        self.show_dialog(&ctx);
        self.ask_question(&ctx);
        self.ask_line(&ctx);
        self.ask_name(&ctx);

        // Nor is anything else done while a list is.
        if let Some(command) = command.filter(|_| !self.automation.is_running()) {
            self.is_in_page = is_in_page;
            self.run(&ctx, command);
            // What was drawn is from before it.
            ctx.request_repaint();
        }
        // The tools of a list are taken back at once.
        if let Some(open) = self.open.as_mut().filter(|_| !self.automation.is_running()) {
            open.finish_turn(ctx.input(|input| input.time));
        }
        self.copied.mind_copied(&ctx);
        let title = self.present_title();
        if self.title != title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn present_title(&self) -> String {
        let Some(open) = &self.open else { return NAME.into() };
        let path = self.present_path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let mark = if open.book.is_modified() { "*" } else { "" };
        format!("{name}{mark} - {NAME}")
    }

    fn menu(&mut self, ui: &mut Ui) -> Option<Command> {
        let mut chosen = None;
        let has_book = self.open.is_some();
        let has_tab = self.open.as_ref().is_some_and(|open| open.active_path().is_some());
        let is_epub3 = self.book().is_some_and(|book| book.package().is_epub3());
        let editor = self.open.as_mut().and_then(Open::editor);
        let (has_text, undo, redo) =
            editor.map_or((false, false, false), |it| (true, it.can_undo(), it.can_redo()));
        let (undo, redo) = self.picture_history().unwrap_or((undo, redo));
        let can_go_back = !self.origins.is_empty();
        let can_turn = |is_back| self.open.as_ref().is_some_and(|open| open.turns.can(is_back));
        let (undo_book, redo_book) = (can_turn(true), can_turn(false));
        MenuBar::new().ui(ui, |ui| {
            for (title, entries) in [("File", &FILE[..]), ("Edit", &EDIT), ("Search", &SEARCH)] {
                if title == "Search" {
                    DropDown::new(self.words.get("Insert")).ui(ui, |ui| {
                        chosen = self.insert_menu(ui, has_text, is_epub3).or(chosen);
                    });
                    DropDown::new(self.words.get("Format")).ui(ui, |ui| {
                        chosen = self.format_menu(ui, has_text).or(chosen);
                    });
                }
                let words = &self.words;
                DropDown::new(words.get(title)).ui(ui, |ui| {
                    let enabled = |command| match command {
                        Command::New
                        | Command::NewOf { .. }
                        | Command::NewLaidOut
                        | Command::Open
                        | Command::Exit => true,
                        Command::Save
                        | Command::SaveAs
                        | Command::SaveCopy
                        | Command::Print { is_source: false }
                        | Command::Close
                        | Command::RestartSearch => has_book,
                        Command::HideFind => self.find.shown,
                        Command::CloseTab => has_tab,
                        Command::Find
                        | Command::Search(_)
                        | Command::DryRun
                        | Command::ChooseReplacements => has_book,
                        Command::Shelf(_) | Command::SaveSearch | Command::Functions => true,
                        Command::Format(format::Act::Back) => can_go_back,
                        Command::Undo => undo,
                        Command::Redo => redo,
                        Command::UndoBook => undo_book,
                        Command::RedoBook => redo_book,
                        _ => has_text,
                    };
                    let keys = &self.keys;
                    if title == "File" {
                        chosen = self.file_menu(ui, enabled).or(chosen);
                        return;
                    }
                    chosen = show_entries(ui, words, keys, entries, enabled).or(chosen);
                    if title == "Edit" {
                        ui.separator();
                        chosen = show_entries(ui, words, keys, &EDIT_BOOK, enabled).or(chosen);
                    }
                    if title == "Search" {
                        ui.menu_button(words.get("Current File"), |ui| {
                            let show = show_entries(ui, words, keys, &SEARCH_HERE, |_| has_text);
                            chosen = show.or(chosen);
                        });
                    }
                    let more = match title {
                        "Edit" => &PREFERENCES[..],
                        "Search" => &format::PLACES,
                        _ => return,
                    };
                    ui.separator();
                    let enabled = |command| command == Command::Preferences || enabled(command);
                    chosen = show_entries(ui, words, keys, more, enabled).or(chosen);
                });
            }
            let words = &self.words;
            if let Some(open) = &self.open {
                DropDown::new(words.get("Book")).ui(ui, |ui| {
                    chosen =
                        browser::menu(ui, words, &self.keys, &self.preferences, open).or(chosen);
                });
            }
            if let Some(open) = &mut self.open {
                DropDown::new(words.get("Tools")).ui(ui, |ui| {
                    let all = || TOOLS.iter().chain(&INDEXING);
                    let usable: Vec<bool> = all()
                        .map(|entry| match entry.command {
                            Command::Tool(tool) => tools::can(open, tool),
                            _ => true,
                        })
                        .collect();
                    let is_usable = |command| {
                        let place = all().position(|entry| entry.command == command);
                        place.is_some_and(|place| usable[place])
                    };
                    let keys = &self.keys;
                    chosen = show_entries(ui, words, keys, &TOOLS, is_usable).or(chosen);
                    ui.menu_button(words.get("Index"), |ui| {
                        chosen = show_entries(ui, words, keys, &INDEXING, is_usable).or(chosen);
                    });
                    ui.menu_button(words.get("Names, IDs and Types"), |ui| {
                        chosen = show_entries(ui, words, keys, &TYPES, |_| true).or(chosen);
                    });
                    ui.menu_button(words.get("Reformat CSS"), |ui| {
                        chosen = show_entries(ui, words, keys, &REFORMAT, |_| true).or(chosen);
                    });
                    let is_epub3 = open.book.package().is_epub3();
                    ui.menu_button(words.get("Epub3 Tools"), |ui| {
                        chosen = show_entries(ui, words, keys, &OF_EPUB3, |_| is_epub3).or(chosen);
                    });
                    ui.separator();
                    let is_usable = |command| match command {
                        Command::Spell(act) => spelling::can(open, act),
                        _ => true,
                    };
                    chosen = show_entries(ui, words, keys, &SPELLING, is_usable).or(chosen);
                    let label = words.get("Highlight Misspelled Words");
                    ui.checkbox(&mut self.speller.is_shown, label);
                });
            }
            DropDown::new(self.words.get("Checkpoints")).ui(ui, |ui| {
                let is_usable = |command| {
                    has_book || command == Command::Checkpoint(checkpoints::Act::Repositories)
                };
                chosen =
                    show_entries(ui, &self.words, &self.keys, &CHECKPOINTS, is_usable).or(chosen);
            });
            DropDown::new(self.words.get("Plugins")).ui(ui, |ui| {
                chosen = self.plugins_menu(ui).or(chosen);
            });
            if !self.preferences.hides_automation {
                DropDown::new(self.words.get("Automation")).ui(ui, |ui| {
                    chosen = self.automation_menu(ui).or(chosen);
                });
            }
            DropDown::new(self.words.get("Chess")).ui(ui, |ui| {
                chosen = self.chess_menu(ui).or(chosen);
            });
            DropDown::new(self.words.get("View")).ui(ui, |ui| {
                chosen = self.view_menu(ui).or(chosen);
            });
            DropDown::new(self.words.get("Help")).ui(ui, |ui| {
                chosen = show_entries(ui, &self.words, &self.keys, &HELP, |_| true).or(chosen);
            });
            ui.separator();
            chosen = self.plugin_buttons(ui).or(chosen);
            if !self.preferences.hides_automation {
                chosen = self.automation_buttons(ui).or(chosen);
            }
        });
        chosen
    }

    fn status_line(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let problem = self.book().and_then(Book::problem);
            match problem {
                Some(problem) => ui.colored_label(ui.visuals().error_fg_color, problem),
                None => ui.label(&self.status),
            };
            let place = self.open.as_ref().and_then(Open::place);
            if let Some(place) = place {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let line = self.words.with("Line %1, column %2", &place.line.to_string());
                    ui.label(line.replace("%2", &place.column.to_string()));
                });
            }
        });
    }

    fn source(&mut self, ui: &mut Ui) -> Option<Command> {
        let Some(open) = &mut self.open else {
            ui.centered_and_justified(|ui| {
                ui.weak(self.words.get("Open a book to begin, or drop one here."))
            });
            return None;
        };
        let (mut chosen, mut closed) = (None, None);
        let seen = Id::unique("tab in sight");
        let active = open.active_path().map(str::to_string);
        let is_new = ui.data(|data| data.get_temp::<Option<String>>(seen)) != Some(active.clone());
        ui.data_mut(|data| data.insert_temp(seen, active));
        ScrollArea::horizontal().id_salt("tabs").show(ui, |ui| {
            ui.horizontal(|ui| {
                for (index, tab) in open.tabs.iter().enumerate() {
                    let name = studio_book::path::name(&tab.path);
                    let label =
                        ui.selectable_label(index == open.active, name).on_hover_text(&tab.path);
                    if is_new && index == open.active {
                        label.scroll_to_me(None);
                    }
                    if label.clicked() {
                        chosen = Some(index);
                    }
                    let close = ui.small_button("×").on_hover_text(self.words.get("Close Tab"));
                    if close.clicked() || label.middle_clicked() {
                        closed = Some(index);
                    }
                }
            });
        });
        ui.separator();
        if let Some(path) = chosen.map(|index: usize| open.tabs[index].path.clone()) {
            open.show_file(ui.ctx(), &path);
        }
        if let Some(index) = closed {
            open.close(index);
        }
        let path = open.active_path().map(str::to_string)?;
        let language = spelling::language(&open.book);
        let is_proved = self.speller.is_shown && open.book.kind(&path) == Kind::Chapter;
        let taste = self.taste(ui.theme());
        let Some(open) = &mut self.open else { return None };
        // Only a menu asks for it, and it takes a look at the whole text.
        let has_image = Popup::is_any_open(ui.ctx()) && viewer::image_here(open).is_some();
        let kind = open.book.kind(&path);
        let Some(editor) = open.editor() else {
            let Some(shown) = open.tabs[open.active].picture() else {
                Tab::show_nothing(ui, &self.words);
                return None;
            };
            self.zooms.picture = view::turned(ui, self.zooms.picture);
            let of = (&open.book, &open.pictures, path.as_str());
            let act = self.bench.show(ui, &self.words, shown, self.zooms.picture, of);
            return act.map(Command::Picture);
        };
        let mut chosen = None;
        let mut answer = None;
        let speller = &self.speller;
        let find = |text: &str| speller.wrong(text, &language);
        let key = format!("{} {language}", speller.revision());
        let proof = is_proved.then_some(Proof { key, find: &find });
        self.zooms.source = view::turned(ui, self.zooms.source);
        let zoom = self.zooms.source;
        let shown = ui.scope(|ui| {
            if let Some(font) = ui.style_mut().text_styles.get_mut(&TextStyle::Monospace) {
                font.size *= zoom;
            }
            editor.show(ui, &path, &taste, proof)
        });
        let response = shown.inner;
        response.context_menu(|ui| {
            if is_proved {
                let (text, at) = (editor.text(), editor.cursor().head);
                answer = self.speller.menu(ui, &self.words, text, &language, at);
            }
            let selected = !editor.cursor().is_empty();
            let enabled = |command| match command {
                Command::Undo => editor.can_undo(),
                Command::Redo => editor.can_redo(),
                Command::Cut | Command::Copy => selected,
                _ => true,
            };
            chosen = show_entries(ui, &self.words, &self.keys, &EDIT, enabled);
            let here = Here { kind, has_image, is_selected: selected };
            chosen = here::menu(ui, &self.words, &self.keys, &mut self.saved, &here).or(chosen);
        });
        if let Some((range, answer)) = answer {
            let word = editor.text()[range.clone()].to_string();
            match answer {
                Answer::Respell(new) => {
                    let end = range.start + new.len();
                    editor.replace_found(range, &new, Cursor::at(end));
                }
                Answer::Learn => self.settle_word(&word, true),
                Answer::Ignore => self.settle_word(&word, false),
            }
        }
        chosen
    }

    fn page(&self, ui: &mut Ui) -> Option<Command> {
        let chosen = self.page_heading(ui);
        ui.separator();
        let has_page = self.open.as_ref().is_some_and(|open| open.page.is_some());
        if has_page || self.is_printing_sheet() {
            self.preview.place(ui);
        } else {
            ui.centered_and_justified(|ui| {
                ui.weak(self.words.get("Open a chapter to see its page."))
            });
        }
        chosen
    }

    /// Has the page show the present chapter as it is, once the user pauses.
    fn refresh_page(&mut self, ctx: &Context, window: &eframe::EmbeddedViews) {
        self.dress_page(ctx.theme());
        let is_taken = self.go_on_printing(ctx, window);
        self.preview.zoom(if is_taken { 1.0 } else { self.zooms.page });
        if is_taken {
            return;
        }
        let Some(open) = &mut self.open else { return };
        let Some(path) = &open.page else { return };
        let revision = open.book.revision();
        if self.hidden_page || !self.preview.is_behind(path, revision) {
            return;
        }
        let since = ctx.input(|input| input.time) - open.changed_at;
        let left = PAUSE.as_secs_f64() - since;
        if left > 0.0 && self.preview.shows(path) {
            ctx.request_repaint_after_secs(left as f32);
            return;
        }
        self.preview.pages.update(&open.book);
        let mark = std::mem::take(&mut open.mark);
        if let Err(reason) = self.preview.load(ctx, window, path, &mark, revision) {
            self.status = self.words.with("The preview is not available: %1", &reason);
        }
    }

    /// Has the page show the element the cursor is in.
    fn follow_cursor(&mut self) {
        if let Some(place) = self.open.as_mut().and_then(Open::spot) {
            self.preview.show_place(place);
        }
    }

    /// Takes the cursor to where the user pointed in the page.
    fn go_in_page(&mut self, ctx: &Context, find: impl FnOnce(&str) -> Option<usize>) {
        let Some(open) = &mut self.open else { return };
        let Some(id) = open.go_in_page(ctx, find).map(|editor| editor.id()) else { return };
        self.preview.leave();
        ctx.memory_mut(|memory| memory.request_focus(id));
        // The page is where the user is looking already.
        if let Some(place) = open.spot() {
            self.preview.has_shown(place);
        }
    }

    fn follow(&mut self, ctx: &Context, link: Link) {
        let Some(open) = &mut self.open else { return };
        match link {
            Link::File(path, mark) if open.book.contains(&path) => {
                open.show_file(ctx, &path);
                if !mark.is_empty()
                    && let Some(editor) = open.editor()
                    && let Some(at) = markup::mark(editor.text(), &mark)
                {
                    editor.go(Cursor::at(at));
                }
                open.mark = mark;
                self.status.clear();
            }
            Link::File(path, _) => self.status = self.words.with("The book has no file %1", &path),
            Link::Outside(address) => {
                self.status = self.words.with("Link outside the book: %1", &address);
            }
        }
    }

    fn ask_line(&mut self, ctx: &Context) {
        let Some(line) = &mut self.line else { return };
        let mut done = false;
        let modal = Modal::new(Id::unique("line")).show(ctx, |ui| {
            ui.set_max_width(240.0);
            let label = ui.label(self.words.get("Go To Line"));
            let field = TextEdit::singleline(line).desired_width(f32::INFINITY);
            let field = ui.add(field).labelled_by(label.id);
            done = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            if !done {
                field.request_focus();
            }
            ui.add_space(8.0);
            done |= ui.button(self.words.get("Go")).clicked();
        });
        if done
            && let Ok(line) = line.trim().parse()
            && let Some(editor) = self.open.as_mut().and_then(Open::editor)
        {
            editor.go_to_line(line);
        }
        if done || modal.should_close() {
            (self.line, self.back_to_text) = (None, true);
            ctx.request_repaint();
        }
    }

    fn ask_question(&mut self, ctx: &Context) {
        let Some(question) = &self.question else { return };
        let text = match question {
            Question::Notice(text)
            | Question::Delete { text, .. }
            | Question::Drop { text, .. }
            | Question::Replace { text, .. }
            | Question::Merge { text, .. }
            | Question::Remake { text, .. }
            | Question::Restore { text, .. }
            | Question::Turn { text, .. }
            | Question::Forget { text, .. }
            | Question::Discard { text, .. }
            | Question::Flawed(text)
            | Question::Fill { text, .. }
            | Question::Overwrite { text, .. } => text.as_str(),
            Question::Sort(_) => {
                self.words.get("Are you sure you want to sort the selected files alphanumerically?")
            }
            Question::Restructure => &self.words.undoable(
                "Are you sure you want to restructure this epub?\nThis action cannot be reversed.",
            ),
            Question::Unsaved(_) => {
                self.words.get("The document has been modified.\nDo you want to save your changes?")
            }
        };
        let buttons: &[&str] = match question {
            Question::Notice(_) => &["Close"],
            Question::Unsaved(_) => &["Save", "Don't Save", "Cancel"],
            Question::Delete { .. } | Question::Drop { .. } => &["Delete", "Cancel"],
            Question::Replace { .. } => &["Replace", "Don't Replace", "Cancel"],
            Question::Sort(_) => &["Sort", "Cancel"],
            Question::Merge { .. } => &["Merge", "Cancel"],
            Question::Remake { .. } | Question::Overwrite { .. } => &["Replace", "Cancel"],
            Question::Fill { .. } | Question::Turn { .. } => &["Continue", "Cancel"],
            Question::Restore { .. } => &["Restore", "Cancel"],
            Question::Forget { .. } | Question::Discard { .. } => &["Remove", "Cancel"],
            Question::Restructure => &["Continue", "Cancel"],
            Question::Flawed(_) => &["Abort", "Ignore"],
        };
        let mut pressed = None;
        let modal = Modal::new(Id::unique("question")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            ui.label(text);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                for &label in buttons {
                    if ui.button(self.words.get(label)).clicked() {
                        pressed = Some(label);
                    }
                }
            });
        });
        if pressed.is_none() && !modal.should_close() {
            return;
        }
        let Some(question) = self.question.take() else { return };
        match (question, pressed) {
            (Question::Unsaved(next), Some("Don't Save")) => self.go(ctx, next),
            (Question::Unsaved(next), Some("Save")) => {
                if self.save_book(ctx, None) {
                    self.go(ctx, next);
                }
            }
            (Question::Delete { files, .. }, Some("Delete")) => self.delete(ctx, &files),
            (Question::Drop { selectors, .. }, Some("Delete")) => {
                self.drop_selectors(ctx, &selectors);
            }
            (Question::Replace { sources, .. }, Some(answer @ ("Replace" | "Don't Replace"))) => {
                self.import(ctx, &sources, answer == "Replace");
            }
            (Question::Sort(order), Some("Sort")) => self.reorder(ctx, &order),
            (Question::Merge { files, .. }, Some("Merge")) => {
                let done = self.merge(ctx, &files);
                self.question = done.err().map(Question::Notice);
            }
            (Question::Remake { page, .. }, Some("Replace")) => {
                let done = self.make_page(ctx, page);
                self.question = done.err().map(Question::Notice);
            }
            (Question::Fill { folder, .. }, Some("Continue")) => self.write_folder(&folder),
            (Question::Overwrite { places, .. }, Some("Replace")) => self.write_out(&places),
            (Question::Restore { name, .. }, Some("Restore")) => {
                let done = self.restore_checkpoint(ctx, &name);
                self.question = done.err().map(Question::Notice);
            }
            (Question::Turn { is_back, .. }, Some("Continue")) => self.take_turn(ctx, is_back),
            (Question::Forget { ids, .. }, Some("Remove")) => {
                let ones = ids.iter().map(|id| History::new(&self.checkpoints, id).remove());
                let failed: Vec<String> = ones.filter_map(Result::err).collect();
                self.question = (!failed.is_empty()).then(|| Question::Notice(failed.join("\n")));
            }
            (Question::Discard { places, .. }, Some("Remove")) => {
                let remove = |place: &PathBuf| {
                    let done = if place.is_dir() {
                        std::fs::remove_dir_all(place)
                    } else {
                        std::fs::remove_file(place)
                    };
                    done.err().map(|error| format!("{}: {error}", place.display()))
                };
                let failed: Vec<String> = places.iter().filter_map(remove).collect();
                self.question = (!failed.is_empty()).then(|| Question::Notice(failed.join("\n")));
                self.plugins.renew();
            }
            (Question::Restructure, Some("Continue")) => {
                let done = self.restructure(ctx);
                self.question = done.err().map(Question::Notice);
            }
            (Question::Flawed(_), pressed) => self.automation.answer(pressed == Some("Ignore")),
            _ => {}
        }
        ctx.request_repaint();
    }
}

/// A menu of the bar, which scrolls in a window too low for it.
struct DropDown(MenuButton<'static>);

impl DropDown {
    fn new(title: &str) -> DropDown {
        DropDown(MenuButton::new(title.to_string()))
    }

    fn ui(self, ui: &mut Ui, show: impl FnOnce(&mut Ui)) {
        self.0.ui(ui, |ui| {
            let height = ui.ctx().content_rect().height() - 48.0;
            let menu = ScrollArea::vertical().max_height(height).min_scrolled_height(height);
            menu.show(ui, show);
        });
    }
}

fn show_entries(
    ui: &mut Ui,
    words: &Words,
    keys: &Keys,
    entries: &[Entry],
    enabled: impl Fn(Command) -> bool,
) -> Option<Command> {
    let mut chosen = None;
    for Entry { label, command, .. } in entries {
        let keys = keys.of(*command).map(|keys| keys::told(ui.ctx(), keys));
        let mut button = Button::new(words.get(label));
        // An empty one would leave a space at the end of the name of the button.
        if let Some(keys) = keys {
            button = button.shortcut_text(keys);
        }
        if ui.add_enabled(enabled(*command), button).clicked() {
            chosen = Some(*command);
            // egui does it only for the mouse.
            ui.close();
        }
    }
    chosen
}
