//! Pages with a diagram for the tests, as none out of a book is to be had there.
//!
//! The tests of the window use this file too.

use super::classic::{SQUARE, square};

/// Side of a board.
pub const BOARD: usize = 8 * SQUARE;

/// A board of a position with White at the bottom, [`BOARD`] pixels wide.
pub fn board(placement: &str) -> Vec<u8> {
    let pieces = placement.chars().filter(|letter| *letter != '/').flat_map(|letter| {
        let run = letter.to_digit(10);
        std::iter::repeat_n(run.is_none().then_some(letter), run.unwrap_or(1) as usize)
    });
    let mut board = vec![0; BOARD * BOARD];
    for (place, piece) in pieces.enumerate() {
        let (rank, file) = (place / 8, place % 8);
        let square = square(piece, (rank + file) % 2 == 0);
        for (row, line) in square.as_chunks::<SQUARE>().0.iter().enumerate() {
            let start = (rank * SQUARE + row) * BOARD + file * SQUARE;
            board[start..start + SQUARE].copy_from_slice(line);
        }
    }
    board
}

/// A square page with that board in a frame, turned by so many degrees.
pub fn page(placement: &str, side: usize, turned: f64) -> Vec<u8> {
    let board = board(placement);
    let (sine, cosine) = turned.to_radians().sin_cos();
    let scale = BOARD as f64 * 1.4 / side as f64;
    let pixel = |at: usize| {
        let from_middle = |place: usize| (place as f64 + 0.5 - side as f64 / 2.0) * scale;
        let (x, y) = (from_middle(at % side), from_middle(at / side));
        let half = BOARD as f64 / 2.0;
        let (x, y) = (x * cosine + y * sine + half, y * cosine - x * sine + half);
        let beyond = (-x.min(y)).max(x.max(y) - BOARD as f64);
        match beyond {
            0.0.. if beyond < 4.0 => 20,
            0.0.. => 245,
            _ => board[y as usize * BOARD + x as usize],
        }
    };
    (0..side * side).map(pixel).collect()
}
