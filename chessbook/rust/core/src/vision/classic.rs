//! Chess pieces the way most books print them: a white one is an outline, a
//! black one is filled, and the knight looks to the left.
//!
//! Drawn for this project, in the manner of no font in particular. They stand
//! for the books there is no font for: a diagram that looks more like these than
//! like the pieces this program draws was not drawn by it.

/// Side of a square.
pub const SQUARE: usize = 64;

type Point = (f64, f64);

/// A piece: the right half of its outline from the top down, as how far from
/// the middle and how far down, and the lines inside it.
const PAWN: [&str; 2] = ["0 15 5 17 7 22 5 27 9 30 10 34 7 39 13 46 15 54 0 54", ""];
const ROOK: [&str; 2] = [
    "0 13 4 13 4 17 9 17 9 13 15 13 15 23 10 27 10 42 14 46 14 50 18 50 18 55 0 55",
    "22 27 42 27, 22 42 42 42",
];
const BISHOP: [&str; 2] = [
    "0 8 3 10 3 13 9 20 12 28 11 35 8 39 10 46 4 48 10 50 20 50 21 55 6 55 0 52",
    "22 36 42 36, 32 20 32 30, 27 25 37 25",
];
const QUEEN: [&str; 2] = [
    "0 11 2 11 4 32 10 13 13 14 12 34 21 18 24 20 17 42 15 47 17 55 0 55",
    "17 43 32 40 47 43, 17 49 32 46 47 49",
];
const KING: [&str; 2] = [
    "0 6 2 6 2 10 6 10 6 14 2 14 2 20 6 25 12 22 20 23 24 29 23 36 16 43 16 54 0 56",
    "18 43 32 40 46 43, 18 49 32 46 46 49, 32 20 32 40",
];
/// The knight has no halves: all of its outline, from the left.
const KNIGHT: [&str; 2] = [
    "30 8 33 13 42 16 49 25 52 38 52 55 20 55 21 48 28 40 31 33 25 35 20 39 16 42 11 40 11 34 \
     17 25 19 17 25 13 24 8",
    "24 20 26 21",
];

fn points(text: &str) -> Vec<Point> {
    let numbers: Vec<f64> = text.split_whitespace().map(|it| it.parse().unwrap()).collect();
    numbers.as_chunks().0.iter().map(|[x, y]| (*x, *y)).collect()
}

fn lines_between(points: &[Point]) -> impl Iterator<Item = (Point, Point)> {
    points.windows(2).map(|pair| (pair[0], pair[1]))
}

/// The sides of a piece, and the lines inside it.
fn drawing(piece: char) -> [Vec<(Point, Point)>; 2] {
    let piece = piece.to_ascii_uppercase();
    let [outline, inside] = match piece {
        'P' => PAWN,
        'N' => KNIGHT,
        'B' => BISHOP,
        'R' => ROOK,
        'Q' => QUEEN,
        _ => KING,
    };
    let mut outline = points(outline);
    if piece != 'N' {
        let left: Vec<Point> = outline.iter().rev().map(|(x, y)| (32.0 - x, *y)).collect();
        outline.iter_mut().for_each(|point| point.0 += 32.0);
        outline.extend(left);
    }
    outline.push(outline[0]);
    let inside = inside.split(',').map(points);
    [
        lines_between(&outline).collect(),
        inside.flat_map(|line| lines_between(&line).collect::<Vec<_>>()).collect(),
    ]
}

/// How far a point is from a line between two others.
fn distance((x, y): Point, (a, b): (Point, Point)) -> f64 {
    let (across, down) = (b.0 - a.0, b.1 - a.1);
    let length = (across * across + down * down).max(1e-9);
    let along = (((x - a.0) * across + (y - a.1) * down) / length).clamp(0.0, 1.0);
    (x - a.0 - along * across).hypot(y - a.1 - along * down)
}

/// A square, with what stands on it.
pub fn square(piece: Option<char>, is_light: bool) -> Vec<u8> {
    const INK: u8 = 20;
    const PAPER: u8 = 245;
    let ground = if is_light { PAPER } else { 175 };
    let Some(piece) = piece else { return vec![ground; SQUARE * SQUARE] };
    let [sides, lines] = drawing(piece);
    let (fill, detail) = if piece.is_lowercase() { (INK, PAPER) } else { (PAPER, INK) };
    let level = |at: usize| {
        let point @ (x, y) = ((at % SQUARE) as f64 + 0.5, (at / SQUARE) as f64 + 0.5);
        let near = |lines: &[(Point, Point)]| {
            lines.iter().map(|line| distance(point, *line)).fold(f64::MAX, f64::min)
        };
        // Inside is what has an odd number of sides to its right.
        let crossed = |&&(a, b): &&(Point, Point)| {
            (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0
        };
        if near(&lines) < 1.1 {
            detail
        } else if near(&sides) < 1.3 {
            INK
        } else if sides.iter().filter(crossed).count() % 2 == 1 {
            fill
        } else {
            ground
        }
    };
    (0..SQUARE * SQUARE).map(level).collect()
}
