//! Finding boards on a scanned page, as ChessVisionOFF does.
//!
//! The dark squares of a printed board touch at their corners, so its ink hangs
//! together and has one outline with four sides. Every outline of such a shape
//! is straightened and judged: it has to show light and dark squares where a
//! board has them, which no photograph or frame does. The board may be turned
//! or seen at an angle.
//!
//! The figures come from that project, which measured them on its books.

use super::plane::{FALLING, Plane, RISING, SQUARE, closed, inked, joined, shrunk, straightened};
use super::shape::{Frame, Point, Quad, four_sides, outlines};
use crate::vision::array::{Grey, View, mean, quantile};

/// Share of the page below which an outline is a speck.
const SMALLEST: f64 = 0.004;

/// The longer side over the shorter one, at most.
const LONGEST: f64 = 1.62;

/// Share of the page at which more no longer counts for more.
const LARGE: f64 = 0.12;

/// How much of the frame and of the corners is on the page, and how far out a
/// corner still counts as on it.
const VISIBLE: f64 = 0.65;
const CORNERS_INSIDE: usize = 2;
const MARGIN: f64 = 0.015;

/// Above this overlap two outlines are of the same thing, and above the other
/// one of two boards is no board.
const SAME: f64 = 0.9;
const OVERLAPPING: f64 = 0.25;

/// Share of the largest outline's area, of the best score, and the score, below
/// which the others are noise.
const LEAST_AREA: f64 = 0.02;
const LEAST_SHARE: f64 = 0.25;
const LEAST_SCORE: f64 = 0.06;

/// From here on a shape is not square, and up to there it may be a board with
/// its caption.
const NOT_SQUARE: f64 = 1.02;
const WITH_CAPTION: f64 = 1.15;

/// Side of the picture a shape is judged in, and of the one it is read in.
const JUDGED: usize = 320;
pub const READ: usize = 800;

/// Squares in the small picture that the measures are taken in.
const SQUARE_SIDE: usize = 20;

/// A board on a page.
#[derive(Clone, Debug)]
pub struct Found {
    /// Where it is, in pixels of the page.
    pub quad: Quad,
    /// Straightened, [`READ`] wide.
    pub board: Grey,
}

impl Found {
    /// The board between these corners, without the frame around it.
    pub fn between(page: View, quad: Quad) -> Found {
        tightened(quad, straightened(page, &quad, READ))
    }
}

/// A shape that may be a board, and how much it looks like one.
#[derive(Clone, Copy, Debug)]
struct Candidate {
    quad: Quad,
    score: f64,
    frame: Frame,
    area: f64,
}

/// The boards on a page, the likeliest first.
pub fn find_boards(page: View) -> Vec<Quad> {
    if page.is_empty() {
        return Vec::new();
    }
    let mut plain = Vec::new();
    let mut found = candidates(page, &mut plain);
    // At half the size hatching becomes a grey, and the board is solid again.
    let (height, width) = ((page.height / 2).max(1), (page.width / 2).max(1));
    for small in candidates(shrunk(page, height, width).view(), &mut Vec::new()) {
        let quad = small.quad.scaled(2.0);
        let frame = quad.frame();
        if found.iter().all(|other| frame.overlap(&other.frame) <= SAME)
            && let Judged::Board(board) = judged(page, quad, false)
        {
            found.push(board);
        }
    }
    // A caption caught with the board puts every square out of place. The board
    // is the largest square at one end of what was caught.
    for frame in plain {
        let (short, long) = (frame.width.min(frame.height), frame.width.max(frame.height));
        if long / short < NOT_SQUARE {
            continue;
        }
        for share in [0.0, 1.0, 0.5] {
            let square = Frame {
                left: frame.left + (frame.width - short) * share,
                top: frame.top + (frame.height - short) * share,
                width: short,
                height: short,
            };
            if let Judged::Board(board) = judged(page, square.corners(), false) {
                found.push(board);
            }
        }
    }
    let found = distinct(found);
    let highest = found.first().map_or(0.0, |best| best.score);
    let mut boards: Vec<Candidate> = Vec::new();
    for board in found {
        let is_apart = |other: &Candidate| board.frame.overlap(&other.frame) <= OVERLAPPING;
        if board.score >= LEAST_SCORE.max(highest * LEAST_SHARE) && boards.iter().all(is_apart) {
            boards.push(board);
        }
    }
    boards.into_iter().map(|board| board.quad).collect()
}

/// The shapes of one page at one size. Those of a board's shape but without
/// squares go to `plain`.
fn candidates(page: View, plain: &mut Vec<Frame>) -> Vec<Candidate> {
    let smallest = (page.height * page.width) as f64 * SMALLEST;
    let ink = inked(&Plane::of(page));
    let mended = joined(&closed(&ink, FALLING), &closed(&ink, RISING));
    let mut shapes: Vec<(f64, Quad)> = Vec::new();
    for ink in [&ink, &closed(&ink, SQUARE), &mended] {
        for outline in outlines(ink, smallest) {
            let quad = four_sides(&outline).map(Quad::sorted);
            shapes.extend(quad.map(|quad| (quad.area(), quad)));
        }
    }
    // Large ones first: beside a board its own squares are specks, and to judge
    // all of them would take most of the time.
    shapes.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    let (mut found, mut largest) = (Vec::<Candidate>::new(), 0.0_f64);
    for (place, (area, quad)) in shapes.iter().enumerate() {
        let is_known = |(_, other): &&(f64, Quad)| other == quad;
        if *area < largest * LEAST_AREA
            || shapes[..place].iter().rev().take(4).any(|it| is_known(&it))
        {
            continue;
        }
        match judged(page, *quad, true) {
            Judged::Board(board) => {
                largest = largest.max(board.area);
                found.push(board);
            }
            Judged::Plain(frame) => plain.push(frame),
            Judged::Nothing => {}
        }
    }
    distinct(found)
}

enum Judged {
    Board(Candidate),
    /// Of the right shape, but without squares where a board has them.
    Plain(Frame),
    Nothing,
}

fn judged(page: View, mut quad: Quad, may_square: bool) -> Judged {
    let (height, width) = (page.height as f64, page.width as f64);
    let (area, elongation, frame) = (quad.area(), quad.elongation(), quad.frame());
    if area < height * width * SMALLEST || elongation >= LONGEST {
        return Judged::Nothing;
    }
    let squareness = 1.0 - elongation.ln() / LONGEST.ln();
    let shape = (area / (height * width) / LARGE).min(1.0) * squareness.powf(2.4);
    let seen =
        |start: f64, size: f64, end: f64| ((start + size).min(end) - start.max(0.0)).max(0.0);
    let visible = seen(frame.left, frame.width, width) * seen(frame.top, frame.height, height);
    let is_on =
        |place: f64, size: f64| (-size * MARGIN..=size - 1.0 + size * MARGIN).contains(&place);
    let inside = quad.0.iter().filter(|corner| is_on(corner.x, width) && is_on(corner.y, height));
    if visible / (frame.width * frame.height) < VISIBLE || inside.count() < CORNERS_INSIDE {
        return Judged::Nothing;
    }
    let small = small(straightened(page, &quad, JUDGED).view());
    let mut squares = contrast(&small);
    if squares <= 0.0 {
        return Judged::Plain(frame);
    }
    let pattern = (0.6 * squares + 0.4 * grid(&small)).clamp(0.0, 1.0);
    for square in squared(&quad).into_iter().flatten().filter(|_| may_square) {
        let other = contrast(&straightened(page, &square, JUDGED));
        if other > squares {
            (quad, squares) = (square, other);
        }
    }
    let score = shape * (0.55 + 0.45 * pattern);
    Judged::Board(Candidate { quad, score, frame: quad.frame(), area: quad.area() })
}

/// The best of each thing, best first, without the specks.
fn distinct(mut found: Vec<Candidate>) -> Vec<Candidate> {
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Candidate> = Vec::new();
    for candidate in found {
        if kept.iter().all(|other| candidate.frame.overlap(&other.frame) <= SAME) {
            kept.push(candidate);
        }
    }
    let largest = kept.iter().map(|candidate| candidate.area).fold(0.0, f64::max);
    kept.retain(|candidate| candidate.area >= largest * LEAST_AREA);
    kept
}

/// A shape a little longer than wide cut down to a square, from either end.
fn squared(quad: &Quad) -> Option<[Quad; 2]> {
    let [a, b, c, d] = quad.0;
    let width = (a.distance(b) + d.distance(c)) / 2.0;
    let height = (a.distance(d) + b.distance(c)) / 2.0;
    let ratio = width.max(height) / width.min(height);
    if !(NOT_SQUARE..=WITH_CAPTION).contains(&ratio) {
        return None;
    }
    let (kept, cut) = (1.0 / ratio, 1.0 - 1.0 / ratio);
    Some(if height > width {
        [
            Quad([a, b, b.towards(c, kept), a.towards(d, kept)]),
            Quad([a.towards(d, cut), b.towards(c, cut), c, d]),
        ]
    } else {
        [
            Quad([a, a.towards(b, kept), d.towards(c, kept), d]),
            Quad([a.towards(b, cut), b, c, d.towards(c, cut)]),
        ]
    })
}

/// A board at [`SQUARE_SIDE`] pixels a square.
fn small(board: View) -> Grey {
    shrunk(board, 8 * SQUARE_SIDE, 8 * SQUARE_SIDE)
}

/// How much the light and the dark squares differ, less what those of one
/// shade differ among themselves. Nothing but a board cut in the right place
/// has any of it.
pub fn contrast(board: &Grey) -> f64 {
    let shades = shrunk(board.view(), 8, 8);
    let [light, dark] = crate::vision::locate::chequered(&shades.data);
    let spread = |shades: &[f64]| crate::vision::array::deviation(shades);
    let apart = (mean(&light) - mean(&dark)).abs() / 255.0;
    let within = (spread(&light) + spread(&dark)) / (2.0 * 255.0);
    (apart * 2.4 - within * 0.9).clamp(0.0, 1.0)
}

/// How much the edges in the picture repeat where squares meet.
fn grid(small: &Grey) -> f64 {
    let side = small.width;
    let (mut across, mut down) = (vec![0.0; side - 1], vec![0.0; side - 1]);
    for a in 0..side {
        for b in 0..side - 1 {
            across[b] += (small.data[a * side + b + 1] - small.data[a * side + b]).abs();
            down[b] += (small.data[(b + 1) * side + a] - small.data[b * side + a]).abs();
        }
    }
    (peaks(&across) + peaks(&down)) / 2.0
}

fn peaks(profile: &[f64]) -> f64 {
    let highest = (1..8).map(|line| {
        let around = &profile[line * SQUARE_SIDE - 2..=line * SQUARE_SIDE + 2];
        around.iter().copied().fold(f64::MIN, f64::max)
    });
    let highest = highest.sum::<f64>() / 7.0;
    let mut sorted = profile.to_vec();
    let usual = quantile(&mut sorted, 0.55);
    let spread = quantile(&mut sorted, 0.9) - usual;
    if spread <= 1e-6 { 0.0 } else { ((highest - usual) / spread).clamp(0.0, 1.0) }
}

/// The board inside what was cut, when that took in a frame: where nine lines
/// at even distances meet the most edges. Kept only when the squares then stand
/// out much better, as edges alone would also nudge a good cut.
fn tightened(quad: Quad, board: Grey) -> Found {
    /// How far in the board may begin, and how much better the lines fit.
    const INSET: f64 = 0.12;
    const BETTER: f64 = 1.15;
    /// How much more contrast there is then, and how many times as much.
    const MORE: f64 = 0.10;
    const TIMES: f64 = 1.3;
    let side = board.width;
    let (mut across, mut down) = (vec![0.0; side - 1], vec![0.0; side - 1]);
    for (row, line) in board.data.chunks_exact(side).enumerate() {
        for (sum, pair) in across.iter_mut().zip(line.windows(2)) {
            *sum += (pair[1] - pair[0]).abs();
        }
        if let Some(next) = board.data.get((row + 1) * side..(row + 2) * side) {
            down[row] = line.iter().zip(next).map(|(a, b)| (b - a).abs()).sum();
        }
    }
    let fitted = |profile: &[f64]| {
        let (start, stop, gain, even) =
            fit_lines(&softened(profile), (side as f64 * INSET) as usize);
        if even > 0.0 && gain >= BETTER * even { (start, stop) } else { (0, side) }
    };
    let ((left, right), (top, bottom)) = (fitted(&across), fitted(&down));
    if (left, top, right, bottom) == (0, 0, side, side) {
        return Found { quad, board };
    }
    let (size, spread) = (side as f64, quad.spread());
    let corner = |x: usize, y: usize| spread.at(x as f64 / size, y as f64 / size);
    let inner = Quad(
        [(left, top), (right, top), (right, bottom), (left, bottom)].map(|(x, y)| corner(x, y)),
    );
    let inside = board.view().crop(top, left, bottom - top, right - left);
    let edges = Frame {
        left: 0.0,
        top: 0.0,
        width: (right - left - 1) as f64,
        height: (bottom - top - 1) as f64,
    };
    let tight = straightened(inside, &edges.corners(), side);
    let (before, after) = (contrast(&board), contrast(&tight));
    if after < before + MORE || after < before * TIMES {
        return Found { quad, board };
    }
    Found { quad: inner, board: tight }
}

/// The mean of each five neighbours.
fn softened(profile: &[f64]) -> Vec<f64> {
    let around = |at: usize| &profile[at.saturating_sub(2)..(at + 3).min(profile.len())];
    (0..profile.len()).map(|at| around(at).iter().sum::<f64>() / 5.0).collect()
}

/// Where nine lines begin and end that meet the most edges, how much they meet,
/// and how much they do from end to end.
fn fit_lines(profile: &[f64], inset: usize) -> (usize, usize, f64, f64) {
    let length = profile.len() + 1;
    let met = |start: usize, stop: usize| {
        let line = |index: usize| start as f64 + (stop - start) as f64 * index as f64 / 8.0;
        let at = |index: usize| (line(index).round_ties_even() as usize).min(profile.len() - 1);
        (0..=8).map(|index| profile[at(index)]).sum::<f64>()
    };
    let mut best = (0, length - 1, f64::MIN);
    for start in 0..inset.max(1) {
        for stop in length - inset.max(1)..length {
            let met = met(start, stop);
            if met > best.2 {
                best = (start, stop, met);
            }
        }
    }
    (best.0, best.1, best.2, met(0, length - 1))
}

/// The whole of a picture, when its shape may be that of a board.
pub fn whole(page: View) -> Option<Quad> {
    let (width, height) = (page.width as f64, page.height as f64);
    let corner = |x: f64, y: f64| Point { x, y };
    (width.max(height) < width.min(height) * WITH_CAPTION).then(|| {
        Quad([
            corner(0.0, 0.0),
            corner(width - 1.0, 0.0),
            corner(width - 1.0, height - 1.0),
            corner(0.0, height - 1.0),
        ])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page with a chequered board and a line around it between these corners.
    fn page(quad: &Quad) -> Grey {
        let (height, width) = (700, 600);
        let mut page = Grey::new(height, width, vec![245.0; height * width]);
        let spread = quad.spread();
        for step in 0..900 * 900 {
            let (across, down) = ((step % 900) as f64 / 900.0, (step / 900) as f64 / 900.0);
            let at = spread.at(across, down);
            let is_edge = across.min(down) < 0.005 || across.max(down) > 0.995;
            let squares = (across * 8.0) as usize + (down * 8.0) as usize;
            let is_dark = is_edge || squares % 2 == 1;
            page.data[at.y as usize * width + at.x as usize] = if is_dark { 120.0 } else { 235.0 };
        }
        page
    }

    #[test]
    fn a_board_is_found_where_it_lies_even_askew() {
        for turned in [0.0, 30.0] {
            let corner = |x: f64, y: f64| Point { x, y };
            let quad = Quad([
                corner(100.0 + turned, 150.0),
                corner(450.0, 150.0 + turned),
                corner(450.0 - turned, 500.0),
                corner(100.0, 500.0 - turned),
            ]);
            let page = page(&quad);
            let found = find_boards(page.view());
            assert_eq!(found.len(), 1);
            for (corner, wanted) in found[0].0.iter().zip(quad.0) {
                assert!(corner.distance(wanted) < 6.0, "{corner:?} for {wanted:?}");
            }
            assert!(contrast(&Found::between(page.view(), found[0]).board) > 0.5);
        }
    }

    #[test]
    fn a_page_without_squares_has_no_board() {
        let mut page = Grey::new(300, 300, vec![240.0; 90_000]);
        assert!(find_boards(page.view()).is_empty());
        for row in 60..240 {
            page.data[row * 300 + 60..row * 300 + 240].fill(90.0);
        }
        assert!(find_boards(page.view()).is_empty());
        assert!(find_boards(Grey::new(0, 0, Vec::new()).view()).is_empty());
    }

    #[test]
    fn a_frame_caught_with_the_board_is_taken_off() {
        let corner = |x: f64, y: f64| Point { x, y };
        let board = Quad([
            corner(120.0, 120.0),
            corner(480.0, 120.0),
            corner(480.0, 480.0),
            corner(120.0, 480.0),
        ]);
        let page = page(&board);
        let caught = Frame { left: 105.0, top: 105.0, width: 390.0, height: 390.0 }.corners();
        let found = Found::between(page.view(), caught);
        for (corner, wanted) in found.quad.0.iter().zip(board.0) {
            assert!(corner.distance(wanted) < 3.0, "{corner:?} for {wanted:?}");
        }
    }
}
