//! The chess pane: a board that follows the cursor, the moves of the game and
//! what the engine says.

use eframe::egui::{Button, Context, RichText, ScrollArea, Sense, TextEdit, Ui, Widget};
use sigil_chess::board::{Board, Color};
use sigil_chess::core::desk::move_rows;
use sigil_chess::core::edit;
use sigil_chess::core::game::Game;
use sigil_chess::json::Get;
use sigil_chess::layout::locate;

use super::board::{BoardView, Mode};
use super::core::{deep, unit_of, units};
use super::game::{Source, is_pgn, position_at, range_at};
use crate::Studio;
use crate::lang::Words;
use crate::open::Open;

/// A move in the list.
struct Row {
    label: String,
    path: Vec<i64>,
    fen: String,
    depth: i64,
    comment: String,
}

fn rows(game: &Game) -> Vec<Row> {
    let rows = deep(|| move_rows(game)).unwrap_or_default();
    let row = |row: &sigil_chess::json::Value| Row {
        label: row.text("label"),
        path: row.integers("path"),
        fen: row.text("fen"),
        depth: row.integer("depth", 0),
        comment: row.text("comment"),
    };
    rows.as_array().into_iter().flatten().map(row).collect()
}

/// Where the cursor was when the board last followed it.
#[derive(Clone, PartialEq)]
struct Place {
    path: String,
    revision: u64,
    head: usize,
}

pub struct Pane {
    pub board: BoardView,
    pub source: Option<Source>,
    rows: Vec<Row>,
    /// The row the board shows.
    row: Option<usize>,
    caption: String,
    /// The position as text, while the user writes it.
    fen: Option<String>,
    seen: Option<Place>,
    /// Which text `source` was read from.
    read: Option<(String, u64)>,
}

impl Default for Pane {
    fn default() -> Pane {
        Pane {
            board: BoardView::new(Mode::Play),
            source: None,
            rows: Vec::new(),
            row: None,
            caption: String::new(),
            fen: None,
            seen: None,
            read: None,
        }
    }
}

/// What can be done to a move of the list.
#[derive(Clone, Copy, PartialEq)]
enum Change {
    Promote,
    Demote,
    DeleteVariation,
    DeleteFrom,
}

const CHANGES: [(Change, &str); 4] = [
    (Change::Promote, "Promote to main line"),
    (Change::Demote, "Demote to variation"),
    (Change::DeleteVariation, "Delete this variation"),
    (Change::DeleteFrom, "Delete from this move on"),
];

impl Pane {
    /// Has the board show the position where the cursor is, if it moved.
    pub fn follow(&mut self, words: &Words, open: &mut Open) {
        let Some(path) = open.active_path().map(str::to_string) else { return };
        let is_pgn = is_pgn(&path);
        let Some(editor) = open.editor() else { return };
        let (revision, head) = (editor.revision(), editor.cursor().head);
        let place = Place { path, revision, head };
        if self.seen.as_ref() == Some(&place) {
            return;
        }
        let text = editor.text();
        if is_pgn {
            let read = Some((place.path.clone(), revision));
            let is_in = |source: &Source| source.range.start < head && head < source.range.end;
            if self.read != read || !self.source.as_ref().is_some_and(is_in) {
                self.source = Source::read(&place.path, text, range_at(text, head));
                self.rows = self.source.as_ref().map(|it| rows(&it.game)).unwrap_or_default();
                self.read = read;
            }
            let range = self.source.as_ref().map(|source| source.range.clone());
            let range = range.unwrap_or_else(|| range_at(text, head));
            let position = position_at(words, text, &range, head);
            if self.board.load(&position.fen) {
                self.row = self.rows.iter().position(|row| row.fen == position.fen);
            }
            self.caption = position.caption;
        } else {
            self.drop_game();
            let units = units(text);
            if let Some(fen) = locate::fen_at(&units, unit_of(text, head)) {
                self.board.load(&fen);
            }
        }
        self.fen = None;
        self.seen = Some(place);
    }

    fn drop_game(&mut self) {
        (self.source, self.read, self.row) = (None, None, None);
        self.rows.clear();
        self.caption.clear();
    }

    /// Forgets the book that was open.
    pub fn leave(&mut self) {
        self.drop_game();
        self.seen = None;
    }

    pub fn show_position(&mut self, fen: &str) {
        self.board.load(fen);
        (self.fen, self.row) = (None, None);
        self.caption.clear();
    }

    /// Takes the game after a change of it that was written in the file.
    pub fn renew(&mut self, open: &mut Open) {
        let Some(source) = &self.source else { return };
        self.rows = rows(&source.game);
        if let Some(editor) = open.editor() {
            let (path, revision) = (source.path.clone(), editor.revision());
            self.read = Some((path.clone(), revision));
            self.seen = Some(Place { path, revision, head: editor.cursor().head });
        }
    }

    fn step(&mut self, to: usize) {
        if let Some(row) = self.rows.get(to) {
            self.board.load(&row.fen);
            (self.row, self.fen) = (Some(to), None);
            self.caption.clear();
        }
    }

    fn go_to_start(&mut self) {
        let start = self.source.as_ref().and_then(|it| it.game.start_fen.clone());
        match start {
            Some(fen) => {
                self.board.load(&fen);
            }
            None => self.board.put(Board::starting()),
        }
        (self.row, self.fen) = (None, None);
        self.caption.clear();
    }
}

impl Studio {
    /// The pane.
    pub(crate) fn chess_pane(&mut self, ui: &mut Ui) {
        ui.strong(self.words.get("Chess"));
        ui.separator();
        if let Some(open) = &mut self.open {
            self.chess.pane.follow(&self.words, open);
        }
        let mut change = None;
        ScrollArea::vertical().id_salt("chess").auto_shrink(false).show(ui, |ui| {
            let words = &self.words;
            let pane = &mut self.chess.pane;
            let height = ui.ctx().content_rect().height() * 0.5;
            let side = ui.available_width().min(height).min(480.0);
            if pane.board.show(ui, words, side) {
                (pane.fen, pane.row) = (None, None);
                pane.caption.clear();
            }
            buttons(ui, words, pane);
            position(ui, words, pane, &mut self.status);
            ui.separator();
            if let Some(board) =
                self.chess.panel.show(ui, words, pane.board.board(), &self.chess.engine)
            {
                pane.board.put(board);
                (pane.fen, pane.row) = (None, None);
                pane.caption.clear();
            }
            if !pane.rows.is_empty() {
                ui.separator();
                change = moves(ui, words, pane);
            }
        });
        if let Some((change, row)) = change {
            self.change_game(ui.ctx(), change, row);
        }
    }

    fn change_game(&mut self, ctx: &Context, change: Change, row: usize) {
        let pane = &mut self.chess.pane;
        let (Some(source), Some(open)) = (&mut pane.source, &mut self.open) else { return };
        if source.hold.is_some() {
            let reason = "Annotations will not be written into the file until that is corrected.";
            self.status = self.words.get(reason).to_string();
            return;
        }
        let path = pane.rows[row].path.clone();
        let game = &mut source.game;
        let done = deep(|| match change {
            Change::Promote => edit::promote_variation(game, &path),
            Change::Demote => edit::demote_to_variation(game, &path),
            Change::DeleteVariation => edit::delete_variation(game, &path),
            Change::DeleteFrom => edit::delete_from(game, &path),
        });
        let done = done.and_then(|done| done.map_err(str::to_string)).and_then(|path| {
            match open.editor() {
                Some(editor) => source.write(editor).map(|()| path),
                None => Ok(path),
            }
        });
        match done {
            Ok(path) => {
                open.settle(ctx.input(|input| input.time));
                pane.renew(open);
                pane.row = pane.rows.iter().position(|row| row.path == path);
                if let Some(row) = pane.row {
                    pane.step(row);
                }
                self.status.clear();
            }
            Err(reason) => self.status = self.words.told(&reason),
        }
    }
}

fn buttons(ui: &mut Ui, words: &Words, pane: &mut Pane) {
    ui.horizontal(|ui| {
        let (count, row) = (pane.rows.len(), pane.row);
        let mut to = None;
        let mut goes_to_start = false;
        let mut step = |ui: &mut Ui, sign: &str, name: &str, place: Option<usize>| {
            let button = Button::new(sign);
            let button = ui.add_enabled(place.is_some(), button).on_hover_text(words.get(name));
            if button.accessible_name(words.get(name)).clicked() {
                to = place;
            }
        };
        let start = Button::new("⏮").ui(ui).on_hover_text(words.get("Go to the start of the game"));
        if start.accessible_name(words.get("Go to the start of the game")).clicked() {
            goes_to_start = true;
        }
        step(ui, "◀", "Previous move", row.and_then(|row| row.checked_sub(1)));
        let next = row.map_or(0, |row| row + 1);
        step(ui, "▶", "Next move", (next < count).then_some(next));
        step(ui, "⏭", "Go to the end of the game", count.checked_sub(1));
        if goes_to_start {
            pane.go_to_start();
        } else if let Some(to) = to {
            pane.step(to);
        }
        let flip = ui.button("⟲").on_hover_text(words.get("Flip the board"));
        if flip.accessible_name(words.get("Flip the board")).clicked() {
            pane.board.is_flipped ^= true;
        }
        let mut is_setup = pane.board.mode == Mode::Setup;
        let hint = words.get("Place pieces by hand instead of playing moves");
        if ui.toggle_value(&mut is_setup, words.get("Set up")).on_hover_text(hint).changed() {
            pane.board.mode = if is_setup { Mode::Setup } else { Mode::Play };
        }
    });
}

/// Whose turn it is, and the position as text.
fn position(ui: &mut Ui, words: &Words, pane: &mut Pane, status: &mut String) {
    ui.horizontal_wrapped(|ui| {
        let turn = pane.board.board().turn;
        let said = if turn.is_white() { "White to move" } else { "Black to move" };
        if pane.board.mode == Mode::Setup {
            for (color, name) in [(Color::White, "White to move"), (Color::Black, "Black to move")]
            {
                if ui.radio(turn == color, words.get(name)).clicked() {
                    pane.board.set_turn(color);
                    pane.fen = None;
                }
            }
        } else {
            ui.label(words.get(said));
        }
        if !pane.caption.is_empty() {
            ui.weak(&pane.caption);
        }
    });
    let mut fen = pane.fen.clone().unwrap_or_else(|| pane.board.fen());
    if fen_field(ui, words, &mut fen, &mut pane.fen) {
        if pane.board.load(&fen) {
            pane.fen = None;
            pane.row = None;
            pane.caption.clear();
            status.clear();
        } else {
            *status = words.get("That position could not be read.").to_string();
        }
    }
    ui.horizontal(|ui| {
        if ui.button(words.get("Copy")).clicked() {
            ui.copy_text(pane.board.fen());
            *status = words.get("Position copied as FEN.").to_string();
        }
    });
}

/// The field of a position. Says whether the user is done with it; `draft`
/// keeps what they are writing.
pub fn fen_field(ui: &mut Ui, words: &Words, fen: &mut String, draft: &mut Option<String>) -> bool {
    let field = TextEdit::singleline(fen).desired_width(f32::INFINITY);
    let field = field.font(eframe::egui::TextStyle::Monospace).ui(ui);
    let field = field.accessible_name(words.get("Position as FEN"));
    let field = field.on_hover_text(words.get("Type or paste a position, then press Enter"));
    if field.changed() {
        *draft = Some(fen.clone());
        // One that was pasted whole needs no key more.
        let pasted = ui.input(|input| {
            input.events.iter().any(|event| matches!(event, eframe::egui::Event::Paste(_)))
        });
        return pasted;
    }
    field.lost_focus()
        && draft.is_some()
        && ui.input(|input| input.key_pressed(eframe::egui::Key::Enter))
}

/// The moves of the game, as text that runs on.
fn moves(ui: &mut Ui, words: &Words, pane: &mut Pane) -> Option<(Change, usize)> {
    let (mut chosen, mut change) = (None, None);
    ui.strong(words.get("Moves"));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let mut depth = 0;
        for (index, row) in pane.rows.iter().enumerate() {
            for _ in depth..row.depth {
                ui.label("(");
            }
            for _ in row.depth..depth {
                ui.label(")");
            }
            depth = row.depth;
            let label = RichText::new(row.label.trim_end_matches('▸').trim_end());
            let label = if row.depth == 0 { label.strong() } else { label };
            let label = if row.depth > 1 { label.italics() } else { label };
            let mut response =
                ui.add(Button::selectable(pane.row == Some(index), label).sense(Sense::click()));
            if !row.comment.is_empty() {
                response = response.on_hover_text(&row.comment);
            }
            if response.clicked() {
                chosen = Some(index);
            }
            response.context_menu(|ui| {
                for (act, name) in CHANGES {
                    let is_possible = match act {
                        Change::Promote | Change::DeleteVariation => row.depth > 0,
                        Change::Demote | Change::DeleteFrom => true,
                    };
                    if ui.add_enabled(is_possible, Button::new(words.get(name))).clicked() {
                        change = Some((act, index));
                        ui.close();
                    }
                }
            });
        }
        for _ in 0..depth {
            ui.label(")");
        }
    });
    if let Some(row) = chosen {
        pane.step(row);
    }
    change
}
