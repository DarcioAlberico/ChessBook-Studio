//! The vector piece set.
//!
//! Original artwork, authored for this project and licensed with it under the
//! GPLv3. Nothing here is traced from, converted out of, or derived from any
//! existing chess font or piece set. See chessbook/SPEC.md section 5.4.
//!
//! Pieces are display lists of polygons and ellipses rather than SVG paths, so
//! that the SVG backend and the raster fallback draw from one description and
//! cannot drift apart. Coordinates are on a 45x45 grid with y running down, and
//! keep clear of the edges so that neighbouring pieces never touch.

use crate::error::{Error, Result};
use crate::json::{Value, json};
use crate::pystr;

/// The grid every shape is drawn on.
pub const SQUARE_SIZE: f64 = 45.0;

/// Piece letters, in the order a book lists them.
pub const PIECE_KEYS: [char; 6] = ['K', 'Q', 'R', 'B', 'N', 'P'];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outline {
    Polygon(&'static [(f64, f64)]),
    Ellipse { cx: f64, cy: f64, rx: f64, ry: f64 },
}

/// One primitive of a piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub outline: Outline,
    /// The body takes the piece's fill, with the outline stroked around it. A
    /// detail -- the knight's eye -- must contrast with the fill instead, or it
    /// vanishes on a black piece.
    pub is_detail: bool,
}

impl Shape {
    pub fn to_value(&self) -> Value {
        let role = if self.is_detail { "detail" } else { "body" };
        match self.outline {
            Outline::Polygon(points) => json!({"kind": "polygon", "data": points, "role": role}),
            Outline::Ellipse { cx, cy, rx, ry } => {
                json!({"kind": "ellipse", "data": [cx, cy, rx, ry], "role": role})
            }
        }
    }
}

/// The plinth every piece stands on, so that they share a baseline.
const BASE: Shape = Shape {
    outline: Outline::Polygon(&[(10.5, 30.0), (34.5, 30.0), (36.5, 36.0), (8.5, 36.0)]),
    is_detail: false,
};

/// The cross is one outline, so that it strokes cleanly.
const KING: &[Shape] = &[
    Shape {
        outline: Outline::Polygon(&[
            (20.9, 3.5),
            (24.1, 3.5),
            (24.1, 7.0),
            (27.6, 7.0),
            (27.6, 10.2),
            (24.1, 10.2),
            (24.1, 14.2),
            (20.9, 14.2),
            (20.9, 10.2),
            (17.4, 10.2),
            (17.4, 7.0),
            (20.9, 7.0),
        ]),
        is_detail: false,
    },
    Shape {
        outline: Outline::Polygon(&[
            (15.0, 18.0),
            (18.2, 14.2),
            (26.8, 14.2),
            (30.0, 18.0),
            (31.6, 30.0),
            (13.4, 30.0),
        ]),
        is_detail: false,
    },
    BASE,
];

/// Five points, each capped with a bead.
const QUEEN: &[Shape] = &[
    Shape { outline: Outline::Ellipse { cx: 9.0, cy: 10.0, rx: 2.2, ry: 2.2 }, is_detail: false },
    Shape { outline: Outline::Ellipse { cx: 16.0, cy: 7.2, rx: 2.2, ry: 2.2 }, is_detail: false },
    Shape { outline: Outline::Ellipse { cx: 22.5, cy: 5.8, rx: 2.5, ry: 2.5 }, is_detail: false },
    Shape { outline: Outline::Ellipse { cx: 29.0, cy: 7.2, rx: 2.2, ry: 2.2 }, is_detail: false },
    Shape { outline: Outline::Ellipse { cx: 36.0, cy: 10.0, rx: 2.2, ry: 2.2 }, is_detail: false },
    Shape {
        outline: Outline::Polygon(&[
            (11.0, 21.5),
            (9.0, 10.0),
            (14.6, 16.6),
            (16.0, 7.2),
            (22.5, 14.6),
            (29.0, 7.2),
            (30.4, 16.6),
            (36.0, 10.0),
            (34.0, 21.5),
        ]),
        is_detail: false,
    },
    Shape {
        outline: Outline::Polygon(&[(11.6, 21.5), (33.4, 21.5), (31.2, 30.0), (13.8, 30.0)]),
        is_detail: false,
    },
    BASE,
];

/// Four merlons with three gaps between them.
const ROOK: &[Shape] = &[
    Shape {
        outline: Outline::Polygon(&[
            (11.0, 7.5),
            (16.0, 7.5),
            (16.0, 11.5),
            (19.8, 11.5),
            (19.8, 7.5),
            (25.2, 7.5),
            (25.2, 11.5),
            (29.0, 11.5),
            (29.0, 7.5),
            (34.0, 7.5),
            (34.0, 15.5),
            (11.0, 15.5),
        ]),
        is_detail: false,
    },
    Shape {
        outline: Outline::Polygon(&[(14.0, 15.5), (31.0, 15.5), (29.5, 30.0), (15.5, 30.0)]),
        is_detail: false,
    },
    BASE,
];

/// The slit in the mitre is what tells a bishop from a pawn at small sizes.
const BISHOP: &[Shape] = &[
    Shape { outline: Outline::Ellipse { cx: 22.5, cy: 6.2, rx: 2.4, ry: 2.4 }, is_detail: false },
    Shape { outline: Outline::Ellipse { cx: 22.5, cy: 16.0, rx: 7.2, ry: 9.0 }, is_detail: false },
    Shape {
        outline: Outline::Polygon(&[(21.4, 9.5), (26.6, 15.0), (25.2, 16.2), (20.0, 10.7)]),
        is_detail: true,
    },
    Shape {
        outline: Outline::Polygon(&[(15.0, 23.0), (30.0, 23.0), (31.2, 26.4), (13.8, 26.4)]),
        is_detail: false,
    },
    Shape {
        outline: Outline::Polygon(&[(15.6, 26.4), (29.4, 26.4), (31.0, 30.0), (14.0, 30.0)]),
        is_detail: false,
    },
    BASE,
];

/// A horse's head facing left: the muzzle juts out, the throat cuts back in
/// beneath it, and the ear points up off the poll.
const KNIGHT: &[Shape] = &[
    Shape {
        outline: Outline::Polygon(&[
            (13.5, 30.0),
            (14.6, 24.0),
            (17.6, 21.0),
            (13.0, 19.4),
            (9.8, 16.8),
            (11.6, 13.4),
            (16.0, 12.0),
            (19.6, 9.0),
            (21.6, 5.0),
            (24.0, 3.2),
            (25.6, 8.6),
            (29.0, 11.0),
            (31.6, 16.0),
            (32.6, 23.0),
            (32.6, 30.0),
        ]),
        is_detail: false,
    },
    Shape { outline: Outline::Ellipse { cx: 17.8, cy: 15.0, rx: 1.5, ry: 1.5 }, is_detail: true },
    BASE,
];

const PAWN: &[Shape] = &[
    Shape { outline: Outline::Ellipse { cx: 22.5, cy: 13.5, rx: 5.6, ry: 5.6 }, is_detail: false },
    Shape {
        outline: Outline::Polygon(&[(17.8, 18.4), (27.2, 18.4), (29.5, 30.0), (15.5, 30.0)]),
        is_detail: false,
    },
    Shape {
        outline: Outline::Polygon(&[(12.5, 30.0), (32.5, 30.0), (34.5, 36.0), (10.5, 36.0)]),
        is_detail: false,
    },
];

/// The display list for a piece letter of either case.
pub fn piece_shapes(piece: &str) -> Result<&'static [Shape]> {
    Ok(match piece {
        "K" | "k" => KING,
        "Q" | "q" => QUEEN,
        "R" | "r" => ROOK,
        "B" | "b" => BISHOP,
        "N" | "n" => KNIGHT,
        "P" | "p" => PAWN,
        _ => {
            return Err(Error::new("KeyError", format!("unknown piece {}", pystr::repr(piece))));
        }
    })
}
