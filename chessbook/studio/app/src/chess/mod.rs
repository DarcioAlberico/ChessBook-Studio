//! Chess in the book: the menu, the pane beside the source, and the dialogs
//! that make, read and check diagrams and games.

mod analysis;
mod board;
mod build;
mod check;
mod core;
mod diagnosis;
mod diagram;
mod drawing;
mod engine;
mod export;
mod fonts;
mod game;
mod import;
mod marks;
mod pane;
mod read;
mod read_all;
mod restore;
mod settings;
mod terms;
mod translate;
mod translator;

use std::path::{Path, PathBuf};

use eframe::egui::{Context, Key, Ui};
use serde::{Deserialize, Serialize};
use sigil_chess::render::svg::RenderOptions;
use studio_book::Kind;

use crate::dialogs::Opened;
use crate::open::Open;
use crate::python::Scratch;
use crate::{Ask, CTRL_SHIFT, Command, Entry, Question, Studio, entry, plain, show_entries};

pub use check::{texts, texts_of_issues};
pub use core::{Job, News, ask};
pub use drawing::picture as texture;
pub use export::write_whole;
pub use game::is_pgn;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    InsertDiagram,
    SelectionToDiagram,
    FillMarks,
    CopyFen,
    Import,
    ExportPgn,
    Rebuild,
    Translate,
    TranslateGames,
    Terms,
    ExportPage,
    ExportFolder,
    ExportPdf,
    ReadDiagram,
    ReadAll,
    AnalysePosition,
    AnalyseGame,
    Fonts,
    Engine,
    Style,
    Validate,
    Flip,
    Diagnose,
}

/// The keys are Sigil's.
const DIAGRAMS: [Entry; 6] = [
    entry("Insert Diagram...", Command::Chess(Act::InsertDiagram), CTRL_SHIFT, Key::D),
    plain("Convert Selection to Diagram", Command::Chess(Act::SelectionToDiagram)),
    plain("Put Diagrams in [[FEN: ...]] Marks", Command::Chess(Act::FillMarks)),
    plain("Copy Position as FEN", Command::Chess(Act::CopyFen)),
    plain("Read Diagram from Image...", Command::Chess(Act::ReadDiagram)),
    plain("Read All Diagrams in Book...", Command::Chess(Act::ReadAll)),
];
const GAMES: [Entry; 7] = [
    plain("Import PGN...", Command::Chess(Act::Import)),
    plain("Export PGN...", Command::Chess(Act::ExportPgn)),
    plain("Book Style...", Command::Chess(Act::Style)),
    plain("Rebuild Book from PGN", Command::Chess(Act::Rebuild)),
    plain("Translate Book...", Command::Chess(Act::Translate)),
    plain("Translate PGN...", Command::Chess(Act::TranslateGames)),
    plain("Glossary and Keys...", Command::Chess(Act::Terms)),
];
const EXPORTS: [Entry; 3] = [
    plain("Single HTML File...", Command::Chess(Act::ExportPage)),
    plain("Folder of HTML...", Command::Chess(Act::ExportFolder)),
    plain("PDF...", Command::Chess(Act::ExportPdf)),
];
const ANALYSIS: [Entry; 5] = [
    plain("Analyse Position", Command::Chess(Act::AnalysePosition)),
    plain("Analyse Game...", Command::Chess(Act::AnalyseGame)),
    plain("Chess Engine...", Command::Chess(Act::Engine)),
    plain("Manage Chess Fonts...", Command::Chess(Act::Fonts)),
    plain("Validate Chess", Command::Chess(Act::Validate)),
];
const BOARD: [Entry; 1] = [plain("Flip Board", Command::Chess(Act::Flip))];
const HELP: [Entry; 1] = [plain("Diagnostics...", Command::Chess(Act::Diagnose))];

pub fn entries() -> impl Iterator<Item = &'static Entry> {
    DIAGRAMS.iter().chain(&GAMES).chain(&EXPORTS).chain(&ANALYSIS).chain(&BOARD).chain(&HELP)
}

/// What the program keeps of chess, whatever the book.
#[derive(Default)]
pub struct Chess {
    pub pane: pane::Pane,
    pub panel: engine::EnginePanel,
    pub engine: engine::Settings,
    /// How the next diagram is drawn.
    pub diagram: RenderOptions,
    pub is_shown: bool,
    /// Where what the translations share is.
    pub home: translator::Home,
    /// What the last translation was asked to be.
    pub wishes: translate::Wishes,
    /// How the last PDF was asked to be.
    pub sheet: export::Sheet,
    /// How the one of a list of the automation ended.
    pub translated: Option<Result<(), String>>,
    /// Where the last sample of a design is, for the browser to read it.
    sample: Option<Scratch>,
    /// The file being edited when the pane was last thought of.
    seen: Option<String>,
}

/// What of it is stored.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    engine: engine::Settings,
    is_shown: bool,
    is_flipped: bool,
    wishes: translate::Wishes,
    sheet: export::Sheet,
}

impl Chess {
    pub fn kept(&self) -> Kept {
        Kept {
            engine: self.engine.clone(),
            is_shown: self.is_shown,
            is_flipped: self.pane.board.is_flipped,
            wishes: self.wishes.clone(),
            sheet: self.sheet.clone(),
        }
    }

    pub fn restore(&mut self, kept: Kept) {
        (self.engine, self.is_shown) = (kept.engine, kept.is_shown);
        (self.wishes, self.sheet) = (kept.wishes, kept.sheet);
        self.pane.board.is_flipped = kept.is_flipped;
    }

    /// Has the translations keep their files somewhere else.
    pub fn set_home(&mut self, folder: &Path) {
        self.home = translator::Home(folder.to_path_buf());
    }

    /// Shows the pane when the user goes to a file of games, which is for it.
    pub fn mind(&mut self, open: &Open) {
        let active = open.active_path();
        if self.seen.as_deref() != active {
            self.is_shown |= active.is_some_and(is_pgn);
            self.seen = active.map(str::to_string);
        }
    }

    /// Ends the engine, once the window closes.
    pub fn end(&mut self) {
        self.panel = engine::EnginePanel::default();
        self.sample = None;
        sigil_chess::engine::session::close_shared();
    }
}

impl Studio {
    /// Has this program be the chess engine, as when it is chosen in the dialog.
    pub fn set_engine(&mut self, path: &str, args: &[&str]) {
        self.chess.engine.path = path.into();
        self.chess.engine.args = args.iter().map(|arg| arg.to_string()).collect();
        self.chess.panel.renew();
    }

    fn can_chess(&mut self, act: Act) -> bool {
        let has_book = self.open.is_some();
        match act {
            Act::InsertDiagram => self.active_chapter().is_some(),
            Act::SelectionToDiagram => {
                self.active_chapter().is_some()
                    && self
                        .open
                        .as_mut()
                        .and_then(Open::editor)
                        .is_some_and(|editor| !editor.cursor().is_empty())
            }
            Act::CopyFen
            | Act::Import
            | Act::TranslateGames
            | Act::Terms
            | Act::Fonts
            | Act::Engine
            | Act::ReadDiagram
            | Act::Diagnose => true,
            _ => has_book,
        }
    }

    /// The entries of the menu.
    pub(crate) fn chess_menu(&mut self, ui: &mut Ui) -> Option<Command> {
        let acts: Vec<Act> = entries()
            .filter_map(|entry| match entry.command {
                Command::Chess(act) => Some(act),
                _ => None,
            })
            .collect();
        let usable: Vec<Act> = acts.into_iter().filter(|act| self.can_chess(*act)).collect();
        let is_usable = |command| matches!(command, Command::Chess(act) if usable.contains(&act));
        let (words, keys) = (&self.words, &self.keys);
        let mut chosen = show_entries(ui, words, keys, &DIAGRAMS, is_usable);
        ui.separator();
        chosen = show_entries(ui, words, keys, &GAMES, is_usable).or(chosen);
        ui.menu_button(words.get("Save Book As"), |ui| {
            chosen = show_entries(ui, words, keys, &EXPORTS, is_usable).or(chosen);
        });
        ui.separator();
        chosen = show_entries(ui, words, keys, &ANALYSIS, is_usable).or(chosen);
        ui.separator();
        chosen = show_entries(ui, words, keys, &BOARD, is_usable).or(chosen);
        ui.checkbox(&mut self.chess.is_shown, words.get("Show Chess Pane"));
        ui.separator();
        show_entries(ui, words, keys, &HELP, is_usable).or(chosen)
    }

    pub(crate) fn do_chess(&mut self, ctx: &Context, act: Act) {
        self.settle(ctx);
        if !self.can_chess(act) {
            return;
        }
        match act {
            Act::InsertDiagram => self.open_diagram(),
            Act::SelectionToDiagram => self.selection_to_diagram(),
            Act::FillMarks => self.marks_to_diagrams(ctx),
            Act::CopyFen => {
                ctx.copy_text(self.chess.pane.board.fen());
                self.say("Position copied as FEN.");
            }
            Act::Import => {
                if let Some(path) = (self.ask)(&self.words, Ask::Pgn).pop() {
                    self.go_on(ctx, crate::Next::Import(path));
                }
            }
            Act::ExportPgn => self.export_pgn(),
            Act::Rebuild => {
                self.rebuild_book(ctx, false);
            }
            Act::Translate => self.translate_book(ctx),
            Act::TranslateGames => self.translate_games(ctx),
            Act::Terms => self.open_terms(),
            Act::Style => {
                self.rebuild_book(ctx, true);
            }
            Act::ExportPage => self.export_page(),
            Act::ExportFolder => self.export_folder(),
            Act::ExportPdf => self.export_pdf(ctx),
            Act::ReadDiagram => self.read_diagram(),
            Act::ReadAll => self.read_all(),
            Act::AnalysePosition => {
                self.chess.is_shown = true;
                self.chess.panel.turn(!self.chess.panel.is_on);
            }
            Act::AnalyseGame => self.analyse_game(),
            Act::Fonts => self.dialog = Some(Opened::new(fonts::Fonts::new())),
            Act::Engine => {
                let settings = self.chess.engine.clone();
                self.dialog = Some(Opened::new(engine::EngineSetup::new(settings)));
            }
            Act::Validate => self.validate_chess(),
            Act::Flip => self.chess.pane.board.is_flipped ^= true,
            Act::Diagnose => self.diagnose(ctx),
        }
    }

    pub(crate) fn import_games(&mut self, path: PathBuf) {
        match std::fs::read(&path) {
            Ok(data) => self.dialog = Some(Opened::new(import::Import::new(path, data))),
            Err(error) => {
                let said = self.words.with("Could not read %1.", &path.display().to_string());
                self.question = Some(Question::Notice(format!("{said}\n{error}")));
            }
        }
    }

    /// The image that is open or selected, if it is one alone.
    fn chosen_image(&self) -> Option<String> {
        let open = self.open.as_ref()?;
        let is_image = |path: &&str| open.book.kind(path) == Kind::Image;
        if let Some(path) = open.active_path().filter(is_image) {
            return Some(path.to_string());
        }
        match open.selection().as_slice() {
            [path] if is_image(&path.as_str()) => Some(path.clone()),
            _ => None,
        }
    }
}
