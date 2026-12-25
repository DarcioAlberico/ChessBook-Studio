//! Chess rules.
//!
//! A port of the parts of `python-chess` 1.11 (Niklas Fiekas, GPL-3.0-or-later)
//! that the book tools rely on. It is ported rather than replaced by a stricter
//! library because a book editor holds positions no game could reach -- a board
//! with one king while the user is placing the second -- and every one of those
//! still has to be printed, queried and reported on.
//!
//! Move order, FEN output and error wording follow the original, so stored
//! books and messages do not change.

use std::sync::LazyLock;

use crate::error::{Error, Result};
use crate::pystr;

pub type Bitboard = u64;
pub type Square = u8;

pub const STARTING_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Color {
    Black = 0,
    White = 1,
}

impl Color {
    pub const BOTH: [Color; 2] = [Color::White, Color::Black];

    pub fn is_white(self) -> bool {
        self == Color::White
    }

    pub fn from_white(white: bool) -> Color {
        if white { Color::White } else { Color::Black }
    }

    pub fn name(self) -> &'static str {
        if self.is_white() { "White" } else { "Black" }
    }

    fn backrank(self) -> Bitboard {
        if self.is_white() { BB_RANK_1 } else { BB_RANK_8 }
    }
}

impl std::ops::Not for Color {
    type Output = Color;
    fn not(self) -> Color {
        Color::from_white(!self.is_white())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum PieceType {
    Pawn = 1,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

use PieceType::*;

impl PieceType {
    pub const ALL: [PieceType; 6] = [Pawn, Knight, Bishop, Rook, Queen, King];

    /// Lower-case letter: `p`, `n`, `b`, `r`, `q`, `k`.
    pub fn letter(self) -> char {
        [' ', 'p', 'n', 'b', 'r', 'q', 'k'][self as usize]
    }

    pub fn upper(self) -> char {
        self.letter().to_ascii_uppercase()
    }

    /// Reads a letter of either case.
    pub fn from_letter(letter: char) -> Option<PieceType> {
        Self::ALL.into_iter().find(|p| p.letter() == letter.to_ascii_lowercase())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Piece {
    pub kind: PieceType,
    pub color: Color,
}

impl Piece {
    pub fn symbol(self) -> char {
        if self.color.is_white() { self.kind.upper() } else { self.kind.letter() }
    }

    pub fn from_symbol(symbol: char) -> Option<Piece> {
        Some(Piece {
            kind: PieceType::from_letter(symbol)?,
            color: Color::from_white(symbol.is_ascii_uppercase()),
        })
    }
}

// -- Squares and bitboards --------------------------------------------------

pub const BB_ALL: Bitboard = !0;
pub const BB_RANK_1: Bitboard = 0xff;
pub const BB_RANK_8: Bitboard = 0xff << 56;
pub const BB_FILE_A: Bitboard = 0x0101_0101_0101_0101;
pub const BB_FILE_H: Bitboard = BB_FILE_A << 7;
pub const BB_LIGHT_SQUARES: Bitboard = 0x55aa_55aa_55aa_55aa;
pub const BB_DARK_SQUARES: Bitboard = 0xaa55_aa55_aa55_aa55;

const A1: Square = 0;
const C1: Square = 2;
const D1: Square = 3;
const E1: Square = 4;
const F1: Square = 5;
const G1: Square = 6;
const H1: Square = 7;
const A8: Square = 56;
const C8: Square = 58;
const D8: Square = 59;
const E8: Square = 60;
const F8: Square = 61;
const G8: Square = 62;
const H8: Square = 63;

pub const fn bb(square: Square) -> Bitboard {
    1 << square
}

pub const fn rank_bb(rank: u8) -> Bitboard {
    BB_RANK_1 << (8 * rank)
}

pub const fn file_bb(file: u8) -> Bitboard {
    BB_FILE_A << file
}

pub const fn square(file: u8, rank: u8) -> Square {
    rank * 8 + file
}

pub const fn file_of(square: Square) -> u8 {
    square & 7
}

pub const fn rank_of(square: Square) -> u8 {
    square >> 3
}

pub fn file_char(square: Square) -> char {
    (b'a' + file_of(square)) as char
}

pub fn square_name(square: Square) -> String {
    format!("{}{}", file_char(square), rank_of(square) + 1)
}

pub fn parse_square(name: &str) -> Option<Square> {
    match name.as_bytes() {
        [f @ b'a'..=b'h', r @ b'1'..=b'8'] => Some(square(f - b'a', r - b'1')),
        _ => None,
    }
}

pub fn square_distance(a: Square, b: Square) -> u8 {
    file_of(a).abs_diff(file_of(b)).max(rank_of(a).abs_diff(rank_of(b)))
}

/// Index of the lowest set bit, or -1 when there is none.
fn lsb(mask: Bitboard) -> i32 {
    if mask == 0 { -1 } else { mask.trailing_zeros() as i32 }
}

/// Index of the highest set bit, or -1 when there is none.
fn msb(mask: Bitboard) -> i32 {
    63 - mask.leading_zeros() as i32
}

/// Squares from a1 upwards.
pub fn scan_forward(mut mask: Bitboard) -> impl Iterator<Item = Square> {
    std::iter::from_fn(move || {
        if mask == 0 {
            return None;
        }
        let sq = mask.trailing_zeros() as Square;
        mask &= mask - 1;
        Some(sq)
    })
}

/// Squares from h8 downwards -- the order moves are generated in.
pub fn scan_reversed(mut mask: Bitboard) -> impl Iterator<Item = Square> {
    std::iter::from_fn(move || {
        if mask == 0 {
            return None;
        }
        let sq = 63 - mask.leading_zeros() as Square;
        mask ^= bb(sq);
        Some(sq)
    })
}

const DIAGONALS: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
const FILES: [(i8, i8); 2] = [(0, 1), (0, -1)];
const RANKS: [(i8, i8); 2] = [(1, 0), (-1, 0)];

fn step(from: Square, df: i8, dr: i8) -> Option<Square> {
    let file = file_of(from) as i8 + df;
    let rank = rank_of(from) as i8 + dr;
    ((0..8).contains(&file) && (0..8).contains(&rank)).then(|| square(file as u8, rank as u8))
}

fn steps(from: Square, deltas: &[(i8, i8)]) -> Bitboard {
    deltas.iter().filter_map(|&(f, r)| step(from, f, r)).fold(0, |acc, sq| acc | bb(sq))
}

fn slide(from: Square, occupied: Bitboard, deltas: &[(i8, i8)]) -> Bitboard {
    let mut attacks = 0;
    for &(df, dr) in deltas {
        let mut at = from;
        while let Some(next) = step(at, df, dr) {
            attacks |= bb(next);
            if occupied & bb(next) != 0 {
                break;
            }
            at = next;
        }
    }
    attacks
}

struct Tables {
    knight: [Bitboard; 64],
    king: [Bitboard; 64],
    /// Indexed by colour, then square.
    pawn: [[Bitboard; 64]; 2],
    rays: Vec<[Bitboard; 64]>,
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let all = |deltas: &[(i8, i8)]| std::array::from_fn(|sq| steps(sq as Square, deltas));
    let rays = (0..64)
        .map(|a: Square| {
            std::array::from_fn(|b| {
                let b = b as Square;
                for deltas in [&DIAGONALS[..], &RANKS[..], &FILES[..]] {
                    if slide(a, 0, deltas) & bb(b) != 0 {
                        return (slide(a, 0, deltas) & slide(b, 0, deltas)) | bb(a) | bb(b);
                    }
                }
                0
            })
        })
        .collect();
    Tables {
        knight: all(&[(1, 2), (-1, 2), (2, 1), (-2, 1), (-1, -2), (1, -2), (-2, -1), (2, -1)]),
        king: all(&[(1, 1), (0, 1), (-1, 1), (1, 0), (-1, -1), (0, -1), (1, -1), (-1, 0)]),
        pawn: [all(&[(1, -1), (-1, -1)]), all(&[(-1, 1), (1, 1)])],
        rays,
    }
});

pub fn king_attacks(square: Square) -> Bitboard {
    TABLES.king[square as usize]
}

/// The whole line through both squares, or nothing when they share none.
fn ray(a: Square, b: Square) -> Bitboard {
    TABLES.rays[a as usize][b as usize]
}

fn between(a: Square, b: Square) -> Bitboard {
    let line = ray(a, b) & ((BB_ALL << a) ^ (BB_ALL << b));
    line & line.wrapping_sub(1)
}

// -- Moves ------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Move {
    pub from: Square,
    pub to: Square,
    pub promotion: Option<PieceType>,
}

impl Move {
    pub const NULL: Move = Move { from: 0, to: 0, promotion: None };

    pub fn new(from: Square, to: Square) -> Move {
        Move { from, to, promotion: None }
    }

    pub fn is_null(self) -> bool {
        self == Move::NULL
    }

    pub fn uci(self) -> String {
        if self.is_null() {
            return "0000".into();
        }
        let mut text = square_name(self.from) + &square_name(self.to);
        if let Some(piece) = self.promotion {
            text.push(piece.letter());
        }
        text
    }

    pub fn from_uci(uci: &str) -> Result<Move> {
        let invalid =
            || Error::new("InvalidMoveError", format!("invalid uci: {}", pystr::repr(uci)));
        if uci == "0000" {
            return Ok(Move::NULL);
        }
        let count = uci.chars().count();
        if !(4..=5).contains(&count) {
            return Err(Error::new(
                "InvalidMoveError",
                format!("expected uci string to be of length 4 or 5: {}", pystr::repr(uci)),
            ));
        }
        if !uci.is_ascii() {
            return Err(invalid());
        }
        let from = parse_square(&uci[..2]).ok_or_else(invalid)?;
        let to = parse_square(&uci[2..4]).ok_or_else(invalid)?;
        let promotion = match uci[4..].chars().next() {
            Some(c) if c.is_ascii_lowercase() => {
                Some(PieceType::from_letter(c).ok_or_else(invalid)?)
            }
            Some(_) => return Err(invalid()),
            None => None,
        };
        if from == to {
            return Err(Error::new(
                "InvalidMoveError",
                format!("invalid uci (use 0000 for null moves): {}", pystr::repr(uci)),
            ));
        }
        Ok(Move { from, to, promotion })
    }
}

// -- Position flags the validator reads -------------------------------------

pub const STATUS_OPPOSITE_CHECK: u32 = 1 << 0;
pub const STATUS_TOO_MANY_CHECKERS: u32 = 1 << 1;
pub const STATUS_IMPOSSIBLE_CHECK: u32 = 1 << 2;

/// A position. Copying one is how a caller keeps the position before a move.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Board {
    pieces: [Bitboard; 7],
    occupied_co: [Bitboard; 2],
    promoted: Bitboard,
    castling_rights: Bitboard,
    pub turn: Color,
    pub ep_square: Option<Square>,
    pub halfmove_clock: i64,
    pub fullmove_number: i64,
    pub chess960: bool,
    /// Set once a move was played: rights were filtered then and stay so.
    played: bool,
}

impl Default for Board {
    fn default() -> Self {
        Board::starting()
    }
}

impl Board {
    pub fn starting() -> Board {
        Board::from_fen(STARTING_FEN).expect("the starting position is a valid FEN")
    }

    pub fn empty() -> Board {
        Board {
            pieces: [0; 7],
            occupied_co: [0; 2],
            promoted: 0,
            castling_rights: 0,
            turn: Color::White,
            ep_square: None,
            halfmove_clock: 0,
            fullmove_number: 1,
            chess960: false,
            played: false,
        }
    }

    // -- Pieces --------------------------------------------------------------

    pub fn occupied(&self) -> Bitboard {
        self.occupied_co[0] | self.occupied_co[1]
    }

    pub fn occupied_by(&self, color: Color) -> Bitboard {
        self.occupied_co[color as usize]
    }

    /// Every piece of one kind, both colours.
    pub fn of_kind(&self, kind: PieceType) -> Bitboard {
        self.pieces[kind as usize]
    }

    pub fn pieces(&self, kind: PieceType, color: Color) -> Bitboard {
        self.of_kind(kind) & self.occupied_by(color)
    }

    pub fn count(&self, kind: PieceType, color: Color) -> u32 {
        self.pieces(kind, color).count_ones()
    }

    pub fn piece_type_at(&self, square: Square) -> Option<PieceType> {
        PieceType::ALL.into_iter().find(|&kind| self.of_kind(kind) & bb(square) != 0)
    }

    pub fn piece_at(&self, square: Square) -> Option<Piece> {
        self.piece_type_at(square).map(|kind| Piece {
            kind,
            color: Color::from_white(self.occupied_by(Color::White) & bb(square) != 0),
        })
    }

    /// Pieces from h8 down to a1.
    pub fn piece_map(&self) -> Vec<(Square, Piece)> {
        scan_reversed(self.occupied()).filter_map(|sq| Some((sq, self.piece_at(sq)?))).collect()
    }

    fn kings(&self, color: Color) -> Bitboard {
        self.pieces(King, color) & !self.promoted
    }

    pub fn king(&self, color: Color) -> Option<Square> {
        let kings = self.kings(color);
        (kings != 0).then(|| msb(kings) as Square)
    }

    pub fn remove_piece(&mut self, square: Square) -> Option<PieceType> {
        let kind = self.piece_type_at(square)?;
        let keep = !bb(square);
        self.pieces[kind as usize] &= keep;
        self.occupied_co[0] &= keep;
        self.occupied_co[1] &= keep;
        self.promoted &= keep;
        Some(kind)
    }

    pub fn set_piece(&mut self, square: Square, piece: Piece) {
        self.remove_piece(square);
        self.pieces[piece.kind as usize] |= bb(square);
        self.occupied_co[piece.color as usize] |= bb(square);
    }

    fn put(&mut self, square: Square, kind: PieceType, color: Color, promoted: bool) {
        self.set_piece(square, Piece { kind, color });
        if promoted {
            self.promoted |= bb(square);
        }
    }

    // -- Attacks -------------------------------------------------------------

    pub fn attacks(&self, square: Square) -> Bitboard {
        let Some(piece) = self.piece_at(square) else { return 0 };
        let tables = &*TABLES;
        let at = square as usize;
        let straight =
            || slide(square, self.occupied(), &RANKS) | slide(square, self.occupied(), &FILES);
        let diagonal = || slide(square, self.occupied(), &DIAGONALS);
        match piece.kind {
            Pawn => tables.pawn[piece.color as usize][at],
            Knight => tables.knight[at],
            King => tables.king[at],
            Bishop => diagonal(),
            Rook => straight(),
            Queen => straight() | diagonal(),
        }
    }

    fn attackers_with(&self, color: Color, square: Square, occupied: Bitboard) -> Bitboard {
        let tables = &*TABLES;
        let at = square as usize;
        let queens = self.of_kind(Queen);
        let mut found = (tables.king[at] & self.of_kind(King))
            | (tables.knight[at] & self.of_kind(Knight))
            | (tables.pawn[!color as usize][at] & self.of_kind(Pawn));
        let straight = (queens | self.of_kind(Rook)) & self.occupied_by(color);
        if straight != 0 {
            found |= (slide(square, occupied, &RANKS) | slide(square, occupied, &FILES)) & straight;
        }
        let diagonal = (queens | self.of_kind(Bishop)) & self.occupied_by(color);
        if diagonal != 0 {
            found |= slide(square, occupied, &DIAGONALS) & diagonal;
        }
        found & self.occupied_by(color)
    }

    pub fn attackers(&self, color: Color, square: Square) -> Bitboard {
        self.attackers_with(color, square, self.occupied())
    }

    pub fn checkers(&self) -> Bitboard {
        self.king(self.turn).map_or(0, |king| self.attackers(!self.turn, king))
    }

    pub fn is_check(&self) -> bool {
        self.checkers() != 0
    }

    fn pin_mask(&self, color: Color, square: Square) -> Bitboard {
        let Some(king) = self.king(color) else { return BB_ALL };
        let straight = self.of_kind(Rook) | self.of_kind(Queen);
        let diagonal = self.of_kind(Bishop) | self.of_kind(Queen);
        for (deltas, sliders) in
            [(&FILES[..], straight), (&RANKS[..], straight), (&DIAGONALS[..], diagonal)]
        {
            let rays = slide(king, 0, deltas);
            if rays & bb(square) == 0 {
                continue;
            }
            for sniper in scan_reversed(rays & sliders & self.occupied_by(!color)) {
                if between(sniper, king) & (self.occupied() | bb(square)) == bb(square) {
                    return ray(king, sniper);
                }
            }
            break;
        }
        BB_ALL
    }

    // -- FEN -----------------------------------------------------------------

    /// Reads one to six fields; missing ones take their usual defaults.
    pub fn from_fen(fen: &str) -> Result<Board> {
        let quoted = || pystr::repr(fen);
        let mut parts = pystr::split(fen).into_iter();
        let placement = parts.next().ok_or_else(|| Error::value("empty fen"))?;
        let turn = match parts.next() {
            None | Some("w") => Color::White,
            Some("b") => Color::Black,
            Some(_) => {
                return Err(Error::value(format!(
                    "expected 'w' or 'b' for turn part of fen: {}",
                    quoted()
                )));
            }
        };
        let castling = parts.next().unwrap_or("-");
        if !valid_castling_field(castling) {
            return Err(Error::value(format!("invalid castling part in fen: {}", quoted())));
        }
        let ep_square = match parts.next() {
            None | Some("-") => None,
            Some(name) => Some(parse_square(name).ok_or_else(|| {
                Error::value(format!("invalid en passant part in fen: {}", quoted()))
            })?),
        };
        let halfmove_clock = match parts.next() {
            None => 0,
            Some(text) => pystr::int(text).ok_or_else(|| {
                Error::value(format!("invalid half-move clock in fen: {}", quoted()))
            })?,
        };
        if halfmove_clock < 0 {
            return Err(Error::value(format!("half-move clock cannot be negative: {}", quoted())));
        }
        let fullmove_number = match parts.next() {
            None => 1,
            Some(text) => pystr::int(text).ok_or_else(|| {
                Error::value(format!("invalid fullmove number in fen: {}", quoted()))
            })?,
        };
        if fullmove_number < 0 {
            return Err(Error::value(format!("fullmove number cannot be negative: {}", quoted())));
        }
        if parts.next().is_some() {
            return Err(Error::value(format!(
                "fen string has more parts than expected: {}",
                quoted()
            )));
        }

        let mut board = Board::empty();
        board.set_placement(placement)?;
        board.turn = turn;
        board.set_castling(castling);
        board.ep_square = ep_square;
        board.halfmove_clock = halfmove_clock;
        board.fullmove_number = fullmove_number.max(1);
        Ok(board)
    }

    pub fn from_fen_960(fen: &str, chess960: bool) -> Result<Board> {
        let mut board = Board::from_fen(fen)?;
        board.chess960 = chess960;
        Ok(board)
    }

    fn set_placement(&mut self, fen: &str) -> Result<()> {
        let fail = |what: &str| Err(Error::value(format!("{what}: {}", pystr::repr(fen))));
        let rows: Vec<&str> = fen.split('/').collect();
        if rows.len() != 8 {
            return fail("expected 8 rows in position part of fen");
        }
        for row in &rows {
            let mut width = 0;
            let mut after_digit = false;
            let mut after_piece = false;
            for c in row.chars() {
                match c {
                    '1'..='8' => {
                        if after_digit {
                            return fail("two subsequent digits in position part of fen");
                        }
                        width += c as u32 - '0' as u32;
                        (after_digit, after_piece) = (true, false);
                    }
                    '~' => {
                        if !after_piece {
                            return fail("'~' not after piece in position part of fen");
                        }
                        (after_digit, after_piece) = (false, false);
                    }
                    _ if PieceType::from_letter(c).is_some() => {
                        width += 1;
                        (after_digit, after_piece) = (false, true);
                    }
                    _ => return fail("invalid character in position part of fen"),
                }
            }
            if width != 8 {
                return fail("expected 8 columns per row in position part of fen");
            }
        }

        for (index, row) in rows.iter().enumerate() {
            let rank = 7 - index as u8;
            let mut file = 0;
            for c in row.chars() {
                if let Some(run) = c.to_digit(10) {
                    file += run as u8;
                } else if let Some(piece) = Piece::from_symbol(c) {
                    self.set_piece(square(file, rank), piece);
                    file += 1;
                } else {
                    self.promoted |= bb(square(file - 1, rank));
                }
            }
        }
        Ok(())
    }

    fn set_castling(&mut self, field: &str) {
        self.castling_rights = 0;
        if field == "-" {
            return;
        }
        for flag in field.chars() {
            let color = Color::from_white(flag.is_ascii_uppercase());
            let backrank = color.backrank();
            let rooks = self.pieces(Rook, color) & backrank;
            let king = self.king(color).map(i32::from);
            self.castling_rights |= match flag.to_ascii_lowercase() {
                'q' if king.is_some_and(|k| lsb(rooks) < k) => rooks & rooks.wrapping_neg(),
                'q' => BB_FILE_A & backrank,
                'k' if king.is_some_and(|k| k < msb(rooks)) => bb(msb(rooks) as Square),
                'k' => BB_FILE_H & backrank,
                file => file_bb(file as u8 - b'a') & backrank,
            };
        }
    }

    pub fn board_fen(&self) -> String {
        let mut text = String::with_capacity(72);
        for rank in (0..8).rev() {
            let mut empty = 0;
            for file in 0..8 {
                match self.piece_at(square(file, rank)) {
                    None => empty += 1,
                    Some(piece) => {
                        if empty > 0 {
                            text.push_str(&empty.to_string());
                            empty = 0;
                        }
                        text.push(piece.symbol());
                    }
                }
            }
            if empty > 0 {
                text.push_str(&empty.to_string());
            }
            if rank > 0 {
                text.push('/');
            }
        }
        text
    }

    pub fn castling_xfen(&self) -> String {
        let mut text = String::new();
        for color in Color::BOTH {
            let Some(king) = self.king(color) else { continue };
            let king_file = file_of(king);
            let backrank = color.backrank();
            for rook in scan_reversed(self.clean_castling_rights() & backrank) {
                let a_side = file_of(rook) < king_file;
                let others = self.pieces(Rook, color) & backrank & !bb(rook);
                let ambiguous =
                    scan_reversed(others).any(|other| (file_of(other) < file_of(rook)) == a_side);
                let flag = match (ambiguous, a_side) {
                    (true, _) => file_char(rook),
                    (false, true) => 'q',
                    (false, false) => 'k',
                };
                text.push(if color.is_white() { flag.to_ascii_uppercase() } else { flag });
            }
        }
        if text.is_empty() { "-".into() } else { text }
    }

    /// The first four FEN fields. En passant appears only when it is legal.
    pub fn epd(&self) -> String {
        let ep = self
            .ep_square
            .filter(|_| self.has_legal_en_passant())
            .map_or_else(|| "-".to_string(), square_name);
        format!(
            "{} {} {} {}",
            self.board_fen(),
            if self.turn.is_white() { "w" } else { "b" },
            self.castling_xfen(),
            ep
        )
    }

    pub fn fen(&self) -> String {
        format!("{} {} {}", self.epd(), self.halfmove_clock, self.fullmove_number)
    }

    /// Half moves since the start of a game that began at move one.
    pub fn ply(&self) -> i64 {
        2 * (self.fullmove_number - 1) + i64::from(!self.turn.is_white())
    }

    // -- Castling rights -----------------------------------------------------

    /// Rights that the kings and rooks on the board actually support.
    pub fn clean_castling_rights(&self) -> Bitboard {
        if self.played {
            return self.castling_rights;
        }
        self.filtered_castling_rights(self.chess960)
    }

    fn filtered_castling_rights(&self, chess960: bool) -> Bitboard {
        let mut clean = 0;
        for color in Color::BOTH {
            let backrank = color.backrank();
            let mut rights = self.castling_rights & self.pieces(Rook, color) & backrank;
            let kings = self.kings(color) & backrank;
            if !chess960 {
                rights &= BB_FILE_A | BB_FILE_H;
                if kings & file_bb(4) != 0 {
                    clean |= rights;
                }
                continue;
            }
            if kings == 0 || rights == 0 {
                continue;
            }
            // One right on each side at most, with the king in between.
            let low = rights & rights.wrapping_neg();
            let high = bb(msb(rights) as Square);
            if msb(low) <= msb(kings) {
                clean |= low;
            }
            if msb(high) >= msb(kings) {
                clean |= high;
            }
        }
        clean
    }

    pub fn has_kingside_castling_rights(&self, color: Color) -> bool {
        self.has_side_rights(color, |rook, king| rook > king)
    }

    pub fn has_queenside_castling_rights(&self, color: Color) -> bool {
        self.has_side_rights(color, |rook, king| rook < king)
    }

    fn has_side_rights(&self, color: Color, side: fn(Bitboard, Bitboard) -> bool) -> bool {
        let kings = self.kings(color) & color.backrank();
        kings != 0
            && scan_forward(self.clean_castling_rights() & color.backrank())
                .any(|rook| side(bb(rook), kings))
    }

    pub fn has_chess960_castling_rights(&self) -> bool {
        let rights =
            if self.played { self.castling_rights } else { self.filtered_castling_rights(true) };
        let corners = (BB_FILE_A | BB_FILE_H) & (BB_RANK_1 | BB_RANK_8);
        rights & !corners != 0
            || Color::BOTH.into_iter().any(|color| {
                rights & color.backrank() != 0
                    && self.pieces(King, color) & color.backrank() & file_bb(4) == 0
            })
    }

    // -- Move generation -----------------------------------------------------

    fn push_pawn_moves(moves: &mut Vec<Move>, from: Square, to: Square) {
        if matches!(rank_of(to), 0 | 7) {
            for kind in [Queen, Rook, Bishop, Knight] {
                moves.push(Move { from, to, promotion: Some(kind) });
            }
        } else {
            moves.push(Move::new(from, to));
        }
    }

    fn pseudo_legal_moves(&self, from_mask: Bitboard, to_mask: Bitboard) -> Vec<Move> {
        let mut moves = Vec::with_capacity(48);
        let ours = self.occupied_by(self.turn);
        for from in scan_reversed(ours & !self.of_kind(Pawn) & from_mask) {
            for to in scan_reversed(self.attacks(from) & !ours & to_mask) {
                moves.push(Move::new(from, to));
            }
        }
        if from_mask & self.of_kind(King) != 0 {
            moves.extend(self.castling_moves(from_mask, to_mask));
        }

        let pawns = self.pieces(Pawn, self.turn) & from_mask;
        if pawns == 0 {
            return moves;
        }
        for from in scan_reversed(pawns) {
            let targets = TABLES.pawn[self.turn as usize][from as usize]
                & self.occupied_by(!self.turn)
                & to_mask;
            for to in scan_reversed(targets) {
                Self::push_pawn_moves(&mut moves, from, to);
            }
        }
        let free = !self.occupied();
        let (single, double, back) = if self.turn.is_white() {
            let single = (pawns << 8) & free;
            (single, (single << 8) & free & (rank_bb(2) | rank_bb(3)), -8i32)
        } else {
            let single = (pawns >> 8) & free;
            (single, (single >> 8) & free & (rank_bb(5) | rank_bb(4)), 8i32)
        };
        for to in scan_reversed(single & to_mask) {
            Self::push_pawn_moves(&mut moves, (to as i32 + back) as Square, to);
        }
        for to in scan_reversed(double & to_mask) {
            moves.push(Move::new((to as i32 + 2 * back) as Square, to));
        }
        moves.extend(self.pseudo_legal_ep(from_mask, to_mask));
        moves
    }

    /// The en passant target, ignoring a1 as the original does.
    fn ep_target(&self) -> Option<Square> {
        self.ep_square.filter(|&sq| sq != 0)
    }

    fn pseudo_legal_ep(&self, from_mask: Bitboard, to_mask: Bitboard) -> Vec<Move> {
        let Some(ep) = self.ep_target() else { return Vec::new() };
        if bb(ep) & to_mask == 0 || bb(ep) & self.occupied() != 0 {
            return Vec::new();
        }
        let capturers = self.pieces(Pawn, self.turn)
            & from_mask
            & TABLES.pawn[!self.turn as usize][ep as usize]
            & rank_bb(if self.turn.is_white() { 4 } else { 3 });
        scan_reversed(capturers).map(|from| Move::new(from, ep)).collect()
    }

    fn attacked_for_king(&self, path: Bitboard, occupied: Bitboard) -> bool {
        scan_reversed(path).any(|sq| self.attackers_with(!self.turn, sq, occupied) != 0)
    }

    fn castling_moves(&self, from_mask: Bitboard, to_mask: Bitboard) -> Vec<Move> {
        let mut moves = Vec::new();
        let backrank = self.turn.backrank();
        let kings = self.kings(self.turn) & backrank & from_mask;
        if kings == 0 {
            return moves;
        }
        let king = kings & kings.wrapping_neg();
        let king_sq = msb(king) as Square;
        let home = king_sq & !7;
        for rook_sq in scan_reversed(self.clean_castling_rights() & backrank & to_mask) {
            let rook = bb(rook_sq);
            let (king_to, rook_to) =
                if rook < king { (home + 2, home + 3) } else { (home + 6, home + 5) };
            let king_path = between(king_sq, king_to);
            let rook_path = between(rook_sq, rook_to);
            let others = self.occupied() ^ king ^ rook;
            let blocked = others & (king_path | rook_path | bb(king_to) | bb(rook_to)) != 0;
            if blocked
                || self.attacked_for_king(king_path | king, self.occupied() ^ king)
                || self.attacked_for_king(bb(king_to), others ^ bb(rook_to))
            {
                continue;
            }
            moves.push(self.as_king_step(Move::new(king_sq, rook_sq)));
        }
        moves
    }

    /// Castling as the king's two-square step, unless this is Chess960.
    fn as_king_step(&self, mv: Move) -> Move {
        if self.chess960 || mv.promotion.is_some() {
            return mv;
        }
        let kings = self.of_kind(King);
        match (mv.from, mv.to) {
            (E1, H1) if kings & bb(E1) != 0 => Move::new(E1, G1),
            (E1, A1) if kings & bb(E1) != 0 => Move::new(E1, C1),
            (E8, H8) if kings & bb(E8) != 0 => Move::new(E8, G8),
            (E8, A8) if kings & bb(E8) != 0 => Move::new(E8, C8),
            _ => mv,
        }
    }

    /// Castling as the king taking its own rook.
    fn as_rook_capture(&self, mv: Move) -> Move {
        let (kings, rooks) = (self.of_kind(King), self.of_kind(Rook));
        let castles = |home: Square, to: Square| kings & bb(home) != 0 && rooks & bb(to) == 0;
        match (mv.from, mv.to) {
            (E1, G1) if castles(E1, G1) => Move::new(E1, H1),
            (E1, C1) if castles(E1, C1) => Move::new(E1, A1),
            (E8, G8) if castles(E8, G8) => Move::new(E8, H8),
            (E8, C8) if castles(E8, C8) => Move::new(E8, A8),
            _ => mv,
        }
    }

    fn slider_blockers(&self, king: Square) -> Bitboard {
        let queens = self.of_kind(Queen);
        let straight = slide(king, 0, &RANKS) | slide(king, 0, &FILES);
        let snipers = (straight & (queens | self.of_kind(Rook)))
            | (slide(king, 0, &DIAGONALS) & (queens | self.of_kind(Bishop)));
        let mut blockers = 0;
        for sniper in scan_reversed(snipers & self.occupied_by(!self.turn)) {
            let line = between(king, sniper) & self.occupied();
            if line.count_ones() == 1 {
                blockers |= line;
            }
        }
        blockers & self.occupied_by(self.turn)
    }

    /// Would capturing en passant uncover an attack along the rank or diagonal?
    fn ep_skewered(&self, king: Square, capturer: Square, ep: Square) -> bool {
        let last_double = if self.turn.is_white() { ep - 8 } else { ep + 8 };
        let occupied = (self.occupied() & !bb(last_double) & !bb(capturer)) | bb(ep);
        let theirs = self.occupied_by(!self.turn);
        let queens = self.of_kind(Queen);
        slide(king, occupied, &RANKS) & theirs & (queens | self.of_kind(Rook)) != 0
            || slide(king, occupied, &DIAGONALS) & theirs & (queens | self.of_kind(Bishop)) != 0
    }

    fn is_safe(&self, king: Square, blockers: Bitboard, mv: Move) -> bool {
        if mv.from == king {
            self.is_castling(mv) || self.attackers(!self.turn, mv.to) == 0
        } else if self.is_en_passant(mv) {
            self.pin_mask(self.turn, mv.from) & bb(mv.to) != 0
                && !self.ep_skewered(king, mv.from, mv.to)
        } else {
            blockers & bb(mv.from) == 0 || ray(mv.from, mv.to) & bb(king) != 0
        }
    }

    fn evasions(
        &self,
        king: Square,
        checkers: Bitboard,
        from_mask: Bitboard,
        to_mask: Bitboard,
    ) -> Vec<Move> {
        let mut moves = Vec::new();
        let sliders = checkers & (self.of_kind(Bishop) | self.of_kind(Rook) | self.of_kind(Queen));
        let attacked = scan_reversed(sliders)
            .fold(0, |acc, checker| acc | (ray(king, checker) & !bb(checker)));
        if bb(king) & from_mask != 0 {
            let targets = king_attacks(king) & !self.occupied_by(self.turn) & !attacked & to_mask;
            moves.extend(scan_reversed(targets).map(|to| Move::new(king, to)));
        }
        if checkers.count_ones() == 1 {
            let checker = msb(checkers) as Square;
            let target = between(king, checker) | checkers;
            moves
                .extend(self.pseudo_legal_moves(!self.of_kind(King) & from_mask, target & to_mask));
            if let Some(ep) = self.ep_target()
                && bb(ep) & target == 0
            {
                let last_double = ep as i32 + if self.turn.is_white() { -8 } else { 8 };
                if last_double == i32::from(checker) {
                    moves.extend(self.pseudo_legal_ep(from_mask, to_mask));
                }
            }
        }
        moves
    }

    fn legal_moves_within(&self, from_mask: Bitboard, to_mask: Bitboard) -> Vec<Move> {
        let kings = self.pieces(King, self.turn);
        if kings == 0 {
            return self.pseudo_legal_moves(from_mask, to_mask);
        }
        let king = msb(kings) as Square;
        let blockers = self.slider_blockers(king);
        let checkers = self.attackers(!self.turn, king);
        let mut moves = if checkers != 0 {
            self.evasions(king, checkers, from_mask, to_mask)
        } else {
            self.pseudo_legal_moves(from_mask, to_mask)
        };
        moves.retain(|&mv| self.is_safe(king, blockers, mv));
        moves
    }

    pub fn legal_moves(&self) -> Vec<Move> {
        self.legal_moves_within(BB_ALL, BB_ALL)
    }

    pub fn has_legal_moves(&self) -> bool {
        !self.legal_moves().is_empty()
    }

    pub fn has_legal_en_passant(&self) -> bool {
        self.pseudo_legal_ep(BB_ALL, BB_ALL).into_iter().any(|mv| !self.is_into_check(mv))
    }

    fn is_into_check(&self, mv: Move) -> bool {
        let Some(king) = self.king(self.turn) else { return false };
        let checkers = self.attackers(!self.turn, king);
        if checkers != 0 && !self.evasions(king, checkers, bb(mv.from), bb(mv.to)).contains(&mv) {
            return true;
        }
        !self.is_safe(king, self.slider_blockers(king), mv)
    }

    fn is_pseudo_legal(&self, mv: Move) -> bool {
        if mv.is_null() {
            return false;
        }
        let Some(kind) = self.piece_type_at(mv.from) else { return false };
        if self.occupied_by(self.turn) & bb(mv.from) == 0 {
            return false;
        }
        if mv.promotion.is_some()
            && (kind != Pawn || rank_of(mv.to) != if self.turn.is_white() { 7 } else { 0 })
        {
            return false;
        }
        let mv = if kind == King {
            let castle = self.as_king_step(Move::new(mv.from, mv.to));
            if self.castling_moves(BB_ALL, BB_ALL).contains(&castle) {
                return true;
            }
            castle
        } else {
            mv
        };
        if self.occupied_by(self.turn) & bb(mv.to) != 0 {
            return false;
        }
        if kind == Pawn {
            return self.pseudo_legal_moves(bb(mv.from), bb(mv.to)).contains(&mv);
        }
        self.attacks(mv.from) & bb(mv.to) != 0
    }

    pub fn is_legal(&self, mv: Move) -> bool {
        self.is_pseudo_legal(mv) && !self.is_into_check(mv)
    }

    // -- What a move is ------------------------------------------------------

    pub fn is_en_passant(&self, mv: Move) -> bool {
        self.ep_square == Some(mv.to)
            && self.of_kind(Pawn) & bb(mv.from) != 0
            && matches!(mv.to.abs_diff(mv.from), 7 | 9)
            && self.occupied() & bb(mv.to) == 0
    }

    pub fn is_capture(&self, mv: Move) -> bool {
        (bb(mv.from) ^ bb(mv.to)) & self.occupied_by(!self.turn) != 0 || self.is_en_passant(mv)
    }

    fn is_zeroing(&self, mv: Move) -> bool {
        (bb(mv.from) ^ bb(mv.to)) & (self.of_kind(Pawn) | self.occupied_by(!self.turn)) != 0
    }

    pub fn is_castling(&self, mv: Move) -> bool {
        self.of_kind(King) & bb(mv.from) != 0
            && (file_of(mv.from).abs_diff(file_of(mv.to)) > 1
                || self.pieces(Rook, self.turn) & bb(mv.to) != 0)
    }

    // -- Playing moves -------------------------------------------------------

    /// Play a move, which the caller has already found to be pseudo-legal.
    pub fn push(&mut self, mv: Move) -> Result<()> {
        let mv = self.as_rook_capture(mv);
        let mut next = *self;
        next.castling_rights = self.clean_castling_rights();
        next.played = true;
        next.ep_square = None;
        next.halfmove_clock += 1;
        next.fullmove_number += i64::from(!self.turn.is_white());
        next.turn = !self.turn;
        if mv.is_null() {
            *self = next;
            return Ok(());
        }
        if self.is_zeroing(mv) {
            next.halfmove_clock = 0;
        }

        let (from_bb, to_bb) = (bb(mv.from), bb(mv.to));
        let mut promoted = self.promoted & from_bb != 0;
        let Some(mut kind) = next.remove_piece(mv.from) else {
            return Err(Error::new(
                "AssertionError",
                format!(
                    "push() expects move to be pseudo-legal, but got {} in {}",
                    mv.uci(),
                    self.board_fen()
                ),
            ));
        };
        let captured = next.piece_type_at(mv.to);

        next.castling_rights &= !to_bb & !from_bb;
        if kind == King && !promoted {
            next.castling_rights &= !self.turn.backrank();
        } else if captured == Some(King)
            && self.promoted & to_bb == 0
            && to_bb & (!self.turn).backrank() != 0
        {
            next.castling_rights &= !(!self.turn).backrank();
        }

        if kind == Pawn {
            let diff = i32::from(mv.to) - i32::from(mv.from);
            if diff == 16 && rank_of(mv.from) == 1 {
                next.ep_square = Some(mv.from + 8);
            } else if diff == -16 && rank_of(mv.from) == 6 {
                next.ep_square = Some(mv.from - 8);
            } else if self.ep_square == Some(mv.to)
                && matches!(diff.abs(), 7 | 9)
                && captured.is_none()
            {
                let behind = i32::from(mv.to) + if self.turn.is_white() { -8 } else { 8 };
                if let Ok(behind @ 0..64) = Square::try_from(behind) {
                    next.remove_piece(behind);
                }
            }
        }
        if let Some(piece) = mv.promotion {
            promoted = true;
            kind = piece;
        }

        if kind == King && next.occupied_by(self.turn) & to_bb != 0 {
            next.remove_piece(mv.to);
            let white = self.turn.is_white();
            let (king_to, rook_to) = match (file_of(mv.to) < file_of(mv.from), white) {
                (true, true) => (C1, D1),
                (true, false) => (C8, D8),
                (false, true) => (G1, F1),
                (false, false) => (G8, F8),
            };
            next.put(king_to, King, self.turn, false);
            next.put(rook_to, Rook, self.turn, false);
        } else {
            next.put(mv.to, kind, self.turn, promoted);
        }
        *self = next;
        Ok(())
    }

    /// The position after a move.
    pub fn after(&self, mv: Move) -> Result<Board> {
        let mut next = *self;
        next.push(mv)?;
        Ok(next)
    }

    // -- Notation ------------------------------------------------------------

    pub fn san(&self, mv: Move) -> Result<String> {
        let mut san = self.san_without_suffix(mv)?;
        let next = self.after(mv)?;
        if !mv.is_null() && next.is_check() {
            san.push(if next.has_legal_moves() { '+' } else { '#' });
        }
        Ok(san)
    }

    fn san_without_suffix(&self, mv: Move) -> Result<String> {
        if mv.is_null() {
            return Ok("--".into());
        }
        if self.is_castling(mv) {
            let long = file_of(mv.to) < file_of(mv.from);
            return Ok(if long { "O-O-O" } else { "O-O" }.into());
        }
        let Some(kind) = self.piece_type_at(mv.from) else {
            return Err(Error::new(
                "AssertionError",
                format!(
                    "san() and lan() expect move to be legal or null, but got {} in {}",
                    mv.uci(),
                    self.fen()
                ),
            ));
        };
        let capture = self.is_capture(mv);
        let mut san = String::new();
        if kind != Pawn {
            san.push(kind.upper());
            let rivals = self.pieces(kind, self.turn) & !bb(mv.from);
            let others = self
                .legal_moves_within(rivals, bb(mv.to))
                .into_iter()
                .fold(0, |acc, other| acc | bb(other.from));
            if others != 0 {
                let same_rank = others & rank_bb(rank_of(mv.from)) != 0;
                let same_file = others & file_bb(file_of(mv.from)) != 0;
                if same_rank || !same_file {
                    san.push(file_char(mv.from));
                }
                if same_file {
                    san.push((b'1' + rank_of(mv.from)) as char);
                }
            }
        } else if capture {
            san.push(file_char(mv.from));
        }
        if capture {
            san.push('x');
        }
        san.push_str(&square_name(mv.to));
        if let Some(piece) = mv.promotion {
            san.push('=');
            san.push(piece.upper());
        }
        Ok(san)
    }

    pub fn parse_san(&self, san: &str) -> Result<Move> {
        let illegal = || {
            Error::new(
                "IllegalMoveError",
                format!("illegal san: {} in {}", pystr::repr(san), self.fen()),
            )
        };
        let bare = san.strip_suffix(['+', '#']).unwrap_or(san);
        if let "O-O" | "0-0" | "O-O-O" | "0-0-0" = bare {
            let long = bare.len() == 5;
            return self
                .castling_moves(BB_ALL, BB_ALL)
                .into_iter()
                .find(|mv| self.is_castling(*mv) && (mv.to < mv.from) == long)
                .ok_or_else(illegal);
        }
        let Some(parts) = SanParts::read(san) else {
            return match san {
                "--" | "Z0" | "0000" | "@@@@" => Ok(Move::NULL),
                _ if san.contains(',') => Err(Error::new(
                    "InvalidMoveError",
                    format!("unsupported multi-leg move: {}", pystr::repr(san)),
                )),
                _ => Err(Error::new(
                    "InvalidMoveError",
                    format!("invalid san: {}", pystr::repr(san)),
                )),
            };
        };

        let to_mask = bb(parts.to) & !self.occupied_by(self.turn);
        let mut from_mask = BB_ALL;
        if let Some(file) = parts.file {
            from_mask &= file_bb(file);
        }
        if let Some(rank) = parts.rank {
            from_mask &= rank_bb(rank);
        }
        match (parts.piece, parts.file, parts.rank) {
            (Some(kind), _, _) => from_mask &= self.pieces(kind, self.turn),
            (None, Some(file), Some(rank)) => {
                // Fully specified, so any piece may be meant, castling included.
                let mv = self.find_move(square(file, rank), parts.to, parts.promotion)?;
                if mv.promotion == parts.promotion {
                    return Ok(mv);
                }
                return Err(Error::new(
                    "IllegalMoveError",
                    format!("missing promotion piece type: {} in {}", pystr::repr(san), self.fen()),
                ));
            }
            (None, file, _) => {
                from_mask &= self.of_kind(Pawn);
                if file.is_none() {
                    from_mask &= file_bb(file_of(parts.to));
                }
            }
        }

        let mut matched = self
            .legal_moves_within(from_mask, to_mask)
            .into_iter()
            .filter(|mv| mv.promotion == parts.promotion);
        let found = matched.next().ok_or_else(illegal)?;
        if matched.next().is_some() {
            return Err(Error::new(
                "AmbiguousMoveError",
                format!("ambiguous san: {} in {}", pystr::repr(san), self.fen()),
            ));
        }
        Ok(found)
    }

    fn find_move(&self, from: Square, to: Square, promotion: Option<PieceType>) -> Result<Move> {
        let promotes = self.of_kind(Pawn) & bb(from) != 0 && matches!(rank_of(to), 0 | 7);
        let promotion = promotion.or(if promotes { Some(Queen) } else { None });
        let mv = self.as_king_step(Move { from, to, promotion });
        if self.is_legal(mv) {
            return Ok(mv);
        }
        Err(Error::new(
            "IllegalMoveError",
            format!(
                "no matching legal move for {} ({} -> {}) in {}",
                mv.uci(),
                square_name(from),
                square_name(to),
                self.fen()
            ),
        ))
    }

    pub fn push_san(&mut self, san: &str) -> Result<Move> {
        let mv = self.parse_san(san)?;
        self.push(mv)?;
        Ok(mv)
    }

    pub fn parse_uci(&self, uci: &str) -> Result<Move> {
        let mv = Move::from_uci(uci)?;
        if mv.is_null() {
            return Ok(mv);
        }
        let mv = self.as_king_step(self.as_rook_capture(mv));
        if self.is_legal(mv) {
            return Ok(mv);
        }
        Err(Error::new(
            "IllegalMoveError",
            format!("illegal uci: {} in {}", pystr::repr(uci), self.fen()),
        ))
    }

    pub fn push_uci(&mut self, uci: &str) -> Result<Move> {
        let mv = self.parse_uci(uci)?;
        self.push(mv)?;
        Ok(mv)
    }

    // -- Game state ----------------------------------------------------------

    pub fn is_checkmate(&self) -> bool {
        self.is_check() && !self.has_legal_moves()
    }

    pub fn is_stalemate(&self) -> bool {
        !self.is_check() && !self.has_legal_moves()
    }

    pub fn is_insufficient_material(&self) -> bool {
        Color::BOTH.into_iter().all(|color| self.has_insufficient_material(color))
    }

    pub fn has_insufficient_material(&self, color: Color) -> bool {
        let ours = self.occupied_by(color);
        if ours & (self.of_kind(Pawn) | self.of_kind(Rook) | self.of_kind(Queen)) != 0 {
            return false;
        }
        if ours & self.of_kind(Knight) != 0 {
            let helpers = self.occupied_by(!color) & !self.of_kind(King) & !self.of_kind(Queen);
            return ours.count_ones() <= 2 && helpers == 0;
        }
        let bishops = self.of_kind(Bishop);
        if ours & bishops != 0 {
            let one_colour = bishops & BB_DARK_SQUARES == 0 || bishops & BB_LIGHT_SQUARES == 0;
            return one_colour && self.of_kind(Pawn) == 0 && self.of_kind(Knight) == 0;
        }
        true
    }

    /// Over by mate, stalemate, bare material or the seventy-five move rule.
    /// Repetition needs the moves played, which a position does not carry.
    pub fn is_game_over(&self) -> bool {
        !self.has_legal_moves() || self.is_insufficient_material() || self.halfmove_clock >= 150
    }

    /// The checks of `status()` that a position report is built from.
    pub fn status(&self) -> u32 {
        let mut status = 0;
        if let Some(king) = self.king(!self.turn)
            && self.attackers(self.turn, king) != 0
        {
            status |= STATUS_OPPOSITE_CHECK;
        }
        let checkers = self.checkers();
        if checkers == 0 {
            return status;
        }
        let count = checkers.count_ones();
        if count > 2 {
            status |= STATUS_TOO_MANY_CHECKERS;
        }
        let kings = self.kings(self.turn);
        let impossible = match self.valid_ep_square() {
            Some(ep) => {
                let (pushed_to, pushed_from) = (ep ^ 8, ep ^ 24);
                let before = (self.occupied() & !bb(pushed_to)) | bb(pushed_from);
                count > 1
                    || (msb(checkers) != i32::from(pushed_to)
                        && self.attacked_for_king(kings, before))
            }
            None => {
                count > 2
                    || (count == 2
                        && ray(lsb(checkers) as Square, msb(checkers) as Square) & kings != 0)
            }
        };
        if impossible {
            status |= STATUS_IMPOSSIBLE_CHECK;
        }
        status
    }

    fn valid_ep_square(&self) -> Option<Square> {
        let ep = self.ep_target()?;
        let white = self.turn.is_white();
        if rank_of(ep) != if white { 5 } else { 2 } {
            return None;
        }
        let (pawn, origin) = if white { (ep - 8, ep + 8) } else { (ep + 8, ep - 8) };
        let pushed = self.pieces(Pawn, !self.turn) & bb(pawn) != 0;
        let clear = self.occupied() & (bb(ep) | bb(origin)) == 0;
        (pushed && clear).then_some(ep)
    }
}

/// `-`, or up to two flags a side, White's first.
fn valid_castling_field(field: &str) -> bool {
    if field == "-" {
        return true;
    }
    let white = field.chars().take_while(|c| "KQABCDEFGH".contains(*c)).count();
    let black = field.chars().skip(white).take_while(|c| "kqabcdefgh".contains(*c)).count();
    white <= 2 && black <= 2 && white + black == field.chars().count()
}

/// The pieces of a SAN token such as `Nbxd7+` or `e8=Q`.
struct SanParts {
    piece: Option<PieceType>,
    file: Option<u8>,
    rank: Option<u8>,
    to: Square,
    promotion: Option<PieceType>,
}

impl SanParts {
    fn read(san: &str) -> Option<SanParts> {
        static PATTERN: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(
                r"^([NBKRQ])?([a-h])?([1-8])?[\-x]?([a-h][1-8])(=?[nbrqkNBRQK])?[\+#]?$",
            )
            .unwrap()
        });
        let found = PATTERN.captures(san)?;
        let first = |group: usize| found.get(group).and_then(|m| m.as_str().chars().next());
        Some(SanParts {
            piece: first(1).and_then(PieceType::from_letter),
            file: first(2).map(|c| c as u8 - b'a'),
            rank: first(3).map(|c| c as u8 - b'1'),
            to: parse_square(&found[4])?,
            promotion: found
                .get(5)
                .and_then(|m| m.as_str().chars().last())
                .and_then(PieceType::from_letter),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perft(board: &Board, depth: u32) -> u64 {
        let moves = board.legal_moves();
        if depth <= 1 {
            return moves.len() as u64;
        }
        moves.into_iter().map(|mv| perft(&board.after(mv).unwrap(), depth - 1)).sum()
    }

    #[test]
    fn move_generation_matches_the_published_perft_counts() {
        for (fen, depth, nodes) in [
            (STARTING_FEN, 4, 197_281),
            ("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1", 3, 97_862),
            ("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", 4, 43_238),
            ("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1", 3, 9_467),
            ("rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8", 3, 62_379),
        ] {
            assert_eq!(perft(&Board::from_fen(fen).unwrap(), depth), nodes, "{fen}");
        }
    }

    #[test]
    fn san_is_written_and_read_back() {
        let mut board = Board::starting();
        for san in ["e4", "f5", "exf5", "g5", "fxg6", "Nf6", "gxh7", "Rg8", "hxg8=Q"] {
            let mv = board.parse_san(san).unwrap();
            assert_eq!(board.san(mv).unwrap(), san);
            board.push(mv).unwrap();
        }
    }

    #[test]
    fn a_board_without_kings_still_answers() {
        let board = Board::from_fen("8/8/8/3P4/8/8/8/8 w - - 0 1").unwrap();
        assert_eq!(board.legal_moves().len(), 1);
        assert!(!board.is_check());
    }
}
