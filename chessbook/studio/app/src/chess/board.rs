//! The chess board: pieces to play with, to arrange or only to look at.

use eframe::egui::{
    Align2, Color32, EventFilter, FontId, Id, Key, LayerId, Modal, Modifiers, Order, Pos2, Rect,
    Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use sigil_chess::board::{
    Board, Color, Move, Piece, PieceType, Square, file_char, file_of, rank_of, square, square_name,
};
use sigil_chess::core::fen::validate_fen;

use super::drawing::Pieces;
use crate::lang::Words;

/// What can be done with the pieces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// They move by the rules.
    Play,
    /// They go wherever they are put.
    Setup,
    View,
}

/// Room for the letters and numbers, at the left and below.
const MARGIN: f32 = 16.0;

const PIECES: [(char, &str); 12] = [
    ('K', "White king"),
    ('Q', "White queen"),
    ('R', "White rook"),
    ('B', "White bishop"),
    ('N', "White knight"),
    ('P', "White pawn"),
    ('k', "Black king"),
    ('q', "Black queen"),
    ('r', "Black rook"),
    ('b', "Black bishop"),
    ('n', "Black knight"),
    ('p', "Black pawn"),
];

const PROMOTIONS: [(PieceType, &str); 4] = [
    (PieceType::Queen, "Queen"),
    (PieceType::Rook, "Rook"),
    (PieceType::Bishop, "Bishop"),
    (PieceType::Knight, "Knight"),
];

/// The colours of the squares and what is marked on them.
struct Colours {
    light: Color32,
    dark: Color32,
}

impl Colours {
    const HELD: Color32 = Color32::from_rgba_unmultiplied_const(0xba, 0xca, 0x2b, 0x99);
    const REACH: Color32 = Color32::from_rgba_unmultiplied_const(0x20, 0x90, 0x20, 0x90);
    const CHECK: Color32 = Color32::from_rgba_unmultiplied_const(0xd0, 0x30, 0x30, 0x99);
    const DOUBT: Color32 = Color32::from_rgba_unmultiplied_const(0xf0, 0xa8, 0x28, 0xb0);

    fn of(ui: &Ui) -> Colours {
        let colour = |[red, green, blue]: [u8; 3]| Color32::from_rgb(red, green, blue);
        if ui.visuals().dark_mode {
            Colours { light: colour([0x8d, 0x8a, 0x84]), dark: colour([0x55, 0x53, 0x4e]) }
        } else {
            Colours { light: colour([0xf0, 0xd9, 0xb5]), dark: colour([0xb5, 0x88, 0x63]) }
        }
    }
}

pub struct BoardView {
    board: Board,
    pub mode: Mode,
    pub is_flipped: bool,
    /// The square a piece was picked up from.
    held: Option<Square>,
    /// Where the keyboard is.
    cursor: Square,
    /// The move of a pawn that has yet to become another piece.
    promoting: Option<(Square, Square)>,
    /// The squares whose piece may be another.
    pub doubtful: Vec<Square>,
}

/// Where the squares are on the screen.
#[derive(Clone, Copy)]
struct Layout {
    corner: Pos2,
    side: f32,
    is_flipped: bool,
}

impl Layout {
    fn rect(self, at: Square) -> Rect {
        let (file, rank) = (f32::from(file_of(at)), f32::from(rank_of(at)));
        let (column, row) = if self.is_flipped { (7.0 - file, rank) } else { (file, 7.0 - rank) };
        Rect::from_min_size(self.corner + vec2(column, row) * self.side, Vec2::splat(self.side))
    }

    fn at(self, place: Pos2) -> Option<Square> {
        (0..64).find(|&at| self.rect(at).contains(place))
    }
}

impl BoardView {
    pub fn new(mode: Mode) -> BoardView {
        BoardView {
            board: Board::starting(),
            mode,
            is_flipped: false,
            held: None,
            cursor: square(4, 0),
            promoting: None,
            doubtful: Vec::new(),
        }
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn fen(&self) -> String {
        self.board.fen()
    }

    /// Shows a position as someone wrote it. One that cannot be read leaves the
    /// present one where it is.
    pub fn load(&mut self, text: &str) -> bool {
        let text = text.trim();
        // One that is being put together need not be legal.
        let board = Board::from_fen(text).ok().or_else(|| validate_fen(text, None).board());
        let board = board.filter(|_| !text.is_empty());
        if let Some(board) = board {
            self.put(board);
        }
        board.is_some()
    }

    pub fn put(&mut self, board: Board) {
        if board != self.board {
            self.board = board;
            (self.held, self.promoting) = (None, None);
        }
    }

    pub fn set_turn(&mut self, color: Color) {
        if self.board.turn != color {
            self.board.turn = color;
            self.board.ep_square = None;
        }
    }

    /// Shows the board in a square of `side` points. Says whether what is on it
    /// was changed.
    pub fn show(&mut self, ui: &mut Ui, words: &Words, side: f32) -> bool {
        let cell = ((side - MARGIN) / 8.0).max(8.0);
        let is_view = self.mode == Mode::View;
        let sense = if is_view { Sense::hover() } else { Sense::click() };
        let (area, whole) = ui.allocate_exact_size(Vec2::splat(cell * 8.0 + MARGIN), sense);
        whole.widget_info(|| WidgetInfo::labeled(Role::Group, true, words.get("Chess board")));
        let corner = area.min + vec2(MARGIN, 0.0);
        let layout = Layout { corner, side: cell, is_flipped: self.is_flipped };
        let mut is_changed = !is_view && self.keyboard(ui, &whole);
        self.paint(ui, layout, whole.has_focus());

        let pieces = Pieces::of(ui.ctx(), cell);
        let picture = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let pointer = ui.input(|input| input.pointer.latest_pos());
        for at in 0..64 {
            let rect = layout.rect(at);
            let piece = self.board.piece_at(at);
            // Not to be reached one by one with the Tab key: the arrows go
            // through them.
            let sense = if is_view { Sense::hover() } else { Sense::CLICK | Sense::DRAG };
            let response = ui.interact(rect, whole.id.with(at), sense);
            response.widget_info(|| {
                WidgetInfo::labeled(Role::Button, !is_view, describe(words, at, piece))
            });
            if response.clicked() {
                whole.request_focus();
                is_changed |= self.press(at);
            }
            if response.drag_started() && self.can_lift(at) {
                self.held = Some(at);
            }
            let is_carried = self.held == Some(at);
            if response.drag_stopped() && is_carried {
                match pointer.and_then(|pointer| layout.at(pointer)) {
                    Some(to) => is_changed |= self.drop_on(to),
                    None => {
                        self.held = None;
                        if self.mode == Mode::Setup {
                            is_changed |= self.board.remove_piece(at).is_some();
                        }
                    }
                }
            }
            if self.mode == Mode::Setup {
                response.context_menu(|ui| is_changed |= self.menu(ui, words, at));
            }
            if let Some(texture) = piece.and_then(|piece| pieces.texture(piece.symbol())) {
                match pointer.filter(|_| response.dragged() && is_carried) {
                    Some(pointer) => {
                        let layer = LayerId::new(Order::Tooltip, Id::unique("carried piece"));
                        let rect = Rect::from_center_size(pointer, rect.size());
                        let painter = ui.ctx().layer_painter(layer);
                        painter.image(texture.id(), rect, picture, Color32::WHITE);
                    }
                    None => {
                        ui.painter().image(texture.id(), rect, picture, Color32::WHITE);
                    }
                }
            }
        }
        is_changed | self.choose_promotion(ui, words)
    }

    fn paint(&self, ui: &Ui, layout: Layout, has_focus: bool) {
        let colours = Colours::of(ui);
        let painter = ui.painter();
        let reach = self.reach();
        let check = self.board.is_check().then(|| self.board.king(self.board.turn)).flatten();
        for at in 0..64 {
            let rect = layout.rect(at);
            let is_light = (file_of(at) + rank_of(at)) % 2 == 1;
            painter.rect_filled(rect, 0.0, if is_light { colours.light } else { colours.dark });
            let marks = [
                (self.held == Some(at), Colours::HELD),
                (check == Some(at), Colours::CHECK),
                (self.doubtful.contains(&at), Colours::DOUBT),
            ];
            for (_, mark) in marks.into_iter().filter(|(is_marked, _)| *is_marked) {
                painter.rect_filled(rect, 0.0, mark);
            }
            if reach.contains(&at) {
                if self.board.piece_at(at).is_some() {
                    let ring = Stroke::new(layout.side * 0.08, Colours::REACH);
                    painter.circle_stroke(rect.center(), layout.side * 0.44, ring);
                } else {
                    painter.circle_filled(rect.center(), layout.side * 0.16, Colours::REACH);
                }
            }
        }
        if has_focus {
            let stroke = Stroke::new(3.0, ui.visuals().selection.stroke.color);
            painter.rect_stroke(layout.rect(self.cursor), 0.0, stroke, StrokeKind::Inside);
        }
        let (font, colour) = (FontId::proportional(11.0), ui.visuals().text_color());
        for index in 0..8 {
            let place = layout.corner + vec2(-MARGIN / 2.0, (index as f32 + 0.5) * layout.side);
            let rank = if layout.is_flipped { index + 1 } else { 8 - index };
            painter.text(place, Align2::CENTER_CENTER, rank, font.clone(), colour);
            let below = vec2((index as f32 + 0.5) * layout.side, 8.0 * layout.side + MARGIN / 2.0);
            let file = file_char(if layout.is_flipped { 7 - index } else { index });
            painter.text(layout.corner + below, Align2::CENTER_CENTER, file, font.clone(), colour);
        }
    }

    /// Where the piece picked up can go.
    fn reach(&self) -> Vec<Square> {
        let Some(from) = self.held.filter(|_| self.mode == Mode::Play) else { return Vec::new() };
        let moves = self.board.legal_moves().into_iter();
        moves.filter(|it| it.from == from).map(|it| it.to).collect()
    }

    fn can_lift(&self, at: Square) -> bool {
        self.board.piece_at(at).is_some_and(|piece| match self.mode {
            Mode::Play => piece.color == self.board.turn,
            Mode::Setup => true,
            Mode::View => false,
        })
    }

    /// Picks up the piece of a square, or puts there the one picked up before.
    fn press(&mut self, at: Square) -> bool {
        self.cursor = at;
        match self.held {
            Some(from) if from == at => self.held = None,
            // Another of one's own is picked up in its place.
            Some(_) if self.mode == Mode::Setup || !self.can_lift(at) => return self.drop_on(at),
            _ => self.held = Some(at).filter(|&at| self.can_lift(at)),
        }
        false
    }

    fn drop_on(&mut self, to: Square) -> bool {
        let Some(from) = self.held.take().filter(|&from| from != to) else { return false };
        self.cursor = to;
        if self.mode == Mode::Setup {
            let Some(piece) = self.board.piece_at(from) else { return false };
            self.board.remove_piece(from);
            self.board.set_piece(to, piece);
            return true;
        }
        let moves = self.board.legal_moves();
        let mut moves = moves.into_iter().filter(|it| it.from == from && it.to == to);
        match moves.next() {
            Some(it) if it.promotion.is_some() => {
                self.promoting = Some((from, to));
                false
            }
            Some(it) => self.board.push(it).is_ok(),
            None => false,
        }
    }

    fn keyboard(&mut self, ui: &Ui, whole: &Response) -> bool {
        if !whole.has_focus() {
            return false;
        }
        let arrows =
            EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(whole.id, arrows));
        let is_pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let way = if self.is_flipped { -1 } else { 1 };
        for (key, file, rank) in [
            (Key::ArrowLeft, -way, 0),
            (Key::ArrowRight, way, 0),
            (Key::ArrowUp, 0, way),
            (Key::ArrowDown, 0, -way),
        ] {
            if is_pressed(key) {
                let step = |present: u8, by: i8| present.saturating_add_signed(by).min(7);
                self.cursor =
                    square(step(file_of(self.cursor), file), step(rank_of(self.cursor), rank));
            }
        }
        if is_pressed(Key::Home) {
            self.cursor = square(0, 0);
        }
        if is_pressed(Key::End) {
            self.cursor = square(7, 7);
        }
        if self.held.is_some() && is_pressed(Key::Escape) {
            self.held = None;
        }
        if self.mode == Mode::Setup && (is_pressed(Key::Delete) || is_pressed(Key::Backspace)) {
            return self.board.remove_piece(self.cursor).is_some();
        }
        (is_pressed(Key::Space) || is_pressed(Key::Enter)) && self.press(self.cursor)
    }

    /// What can be put on a square.
    fn menu(&mut self, ui: &mut Ui, words: &Words, at: Square) -> bool {
        let mut chosen = None;
        for (symbol, name) in PIECES {
            if ui.button(words.get(name)).clicked() {
                chosen = Some(Piece::from_symbol(symbol));
            }
        }
        ui.separator();
        if ui.button(words.get("Empty")).clicked() {
            chosen = Some(None);
        }
        let Some(piece) = chosen else { return false };
        ui.close();
        self.board.remove_piece(at);
        if let Some(piece) = piece {
            self.board.set_piece(at, piece);
        }
        true
    }

    fn choose_promotion(&mut self, ui: &Ui, words: &Words) -> bool {
        let Some((from, to)) = self.promoting else { return false };
        let mut chosen = None;
        let modal = Modal::new(Id::unique("promotion")).show(ui.ctx(), |ui| {
            ui.label(words.get("Promote to"));
            ui.horizontal(|ui| {
                for (kind, name) in PROMOTIONS {
                    if ui.button(words.get(name)).clicked() {
                        chosen = Some(kind);
                    }
                }
            });
        });
        if chosen.is_some() || modal.should_close() {
            self.promoting = None;
        }
        chosen.is_some_and(|kind| {
            self.board.push(Move { promotion: Some(kind), ..Move::new(from, to) }).is_ok()
        })
    }
}

/// A square as a screen reader says it.
fn describe(words: &Words, at: Square, piece: Option<Piece>) -> String {
    let symbol = piece.map(Piece::symbol);
    let name = PIECES.iter().find(|(piece, _)| Some(*piece) == symbol);
    let name = name.map_or("empty", |(_, name)| name);
    format!("{}, {}", square_name(at), words.get(name))
}

#[cfg(test)]
mod tests {
    use sigil_chess::board::parse_square;

    use super::*;

    fn at(name: &str) -> Square {
        parse_square(name).unwrap()
    }

    fn go(view: &mut BoardView, from: &str, to: &str) -> bool {
        view.press(at(from));
        view.press(at(to))
    }

    #[test]
    fn pieces_move_by_the_rules_when_playing() {
        let mut view = BoardView::new(Mode::Play);
        assert!(!go(&mut view, "e2", "e5"));
        assert!(!go(&mut view, "e7", "e5"), "it is White's turn");
        assert!(go(&mut view, "e2", "e4"));
        assert_eq!(view.fen(), "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1");
        view.press(at("g8"));
        view.press(at("b8"));
        let mut reach = view.reach();
        reach.sort();
        assert_eq!(reach, [at("a6"), at("c6")], "the other knight was picked up instead");
    }

    #[test]
    fn a_pawn_waits_for_the_piece_it_becomes() {
        let mut view = BoardView::new(Mode::Play);
        assert!(view.load("8/P6k/8/8/8/8/8/K7 w - - 0 1"));
        assert!(!go(&mut view, "a7", "a8"));
        assert_eq!(view.promoting, Some((at("a7"), at("a8"))));
    }

    #[test]
    fn pieces_go_anywhere_when_arranging() {
        let mut view = BoardView::new(Mode::Setup);
        assert!(go(&mut view, "e1", "e5"));
        // Without its king at home White cannot castle.
        assert_eq!(view.fen(), "rnbqkbnr/pppppppp/8/4K3/8/8/PPPPPPPP/RNBQ1BNR w kq - 0 1");
    }

    #[test]
    fn what_is_no_position_leaves_the_board_as_it_is() {
        let mut view = BoardView::new(Mode::Setup);
        let present = view.fen();
        for text in ["", "e4 e5", "9/8/8/8/8/8/8/8 w - - 0 1"] {
            assert!(!view.load(text), "{text}");
        }
        assert_eq!(view.fen(), present);
        assert!(view.load(" 8/8/8/8/8/8/8/8 w - - 0 1 "));
    }

    #[test]
    fn a_square_is_found_where_it_is_drawn() {
        for is_flipped in [false, true] {
            let layout = Layout { corner: pos2(10.0, 20.0), side: 30.0, is_flipped };
            assert!((0..64).all(|at| layout.at(layout.rect(at).center()) == Some(at)));
            assert_eq!(layout.at(pos2(0.0, 0.0)), None);
        }
        let layout = Layout { corner: pos2(0.0, 0.0), side: 10.0, is_flipped: true };
        assert_eq!(layout.at(pos2(1.0, 1.0)), Some(at("h1")));
    }
}
