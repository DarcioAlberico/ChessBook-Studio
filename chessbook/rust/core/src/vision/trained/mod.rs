//! Reading scanned diagrams with a trained network.
//!
//! Comparing a square with drawn templates reads the styles there is a font
//! for, and a scanned book is seldom one of them. The network was trained on
//! diagrams out of many printed books. It is ChessVisionOFF's, and so is the
//! way a board is found on a page, a reading is held to the rules, and a page
//! that lies upside down is noticed.
//!
//! It does not take the place of the templates. The pieces this program draws
//! are of a style it was never shown, and it names them wrong without a doubt;
//! [`read_by_both`] settles which of the two to believe.

mod find;
mod network;
mod plane;
mod rules;
#[cfg(test)]
pub mod sample;
pub mod shape;

use self::find::{Found, contrast, find_boards, whole};
use self::network::{Likely, Network, SIDE};
use self::rules::{Settled, pawns_apart, settle};
use self::shape::Quad;
use super::array::{Grey, View};
#[cfg(test)]
use super::classic;
use super::detect::{FenDetection, Hints, SquareReading, complete, detect_fen};
use super::locate::{BoardBox, locate_board};
use super::orient::{
    DOUBTFUL, GUESSED, Grid, OTHER_WAY, Source, TURNED, detect_orientation, leaning,
};
use super::templates::{CLASSES, load_sets};
use crate::board::Color;

/// A square below this is flagged for review.
const SURE: f64 = 0.90;

/// The most it is said to be sure.
const SUREST: f64 = 0.99;

/// How much surer one way round has to be than the other to settle it, and how
/// many ranks apart the pawns have to be when it is not.
const SURER: f64 = 0.20;
const RANKS_APART: f64 = 1.0;

/// How many men fewer one way round shows that it is the wrong one. On their
/// heads they are taken for empty squares, without a doubt.
const MISSED: i32 = 3;

/// How much the pieces have to look like the ones this program draws for it to
/// have drawn them: its own do by 0.871 and more. Those of most books look more
/// like [`super::classic`], which is compared as well.
const OURS: f64 = 0.87;

/// How much they have to look like those of a font for it to be believed where
/// the network is in doubt.
const ALIKE: f64 = 0.90;

/// A board that fills less of the picture than this leaves something out.
const MOST_OF_IT: f64 = 0.5;

/// How much of the page around a board among others is looked at with it, as a
/// share of its side: its coordinates are there.
const AROUND: f64 = 0.12;

/// How sure the least sure square has to be for a picture to be a board whose
/// squares cannot be told apart by their shades.
const PLAUSIBLE: f64 = 0.5;

/// In a picture of a board's shape, what is found below this share of it is one
/// of the squares and no board.
const SQUARES_ONLY: f64 = 0.07;

/// What is said when there are other boards in the picture.
pub const ONE_OF_MANY: &str =
    "this picture shows more than one board, and only one of them was read";

/// What the reader is called where a template set would be named.
pub const NAME: &str = "ChessVisionOFF";

/// One way of looking at a board.
struct Reading {
    settled: Settled,
    likely: [Likely; 64],
    /// How sure the least sure square is.
    weakest: f64,
}

impl Reading {
    /// Reads a straightened board, as it lies or turned half round.
    fn of(board: &Grey, is_turned: bool) -> Reading {
        let (cell, network) = (board.width / 8, Network::built_in());
        let likely = std::array::from_fn(|square| {
            let place = if is_turned { 63 - square } else { square };
            let view = board.view().crop(place / 8 * cell, place % 8 * cell, cell, cell);
            let mut picture: Vec<f32> = plane::shrunk(view, SIDE, SIDE)
                .data
                .iter()
                .map(|level| level.round() as f32 / 255.0)
                .collect();
            if is_turned {
                picture.reverse();
            }
            network.name(&picture)
        });
        let settled = settle(&likely);
        let sure = |square: usize| likely[square][usize::from(settled.position[square])];
        let weakest = (0..64).map(sure).fold(1.0, f64::min);
        Reading { settled, likely, weakest }
    }

    /// How many squares have a man on them.
    fn men(&self) -> i32 {
        let position = self.settled.position.iter();
        position.filter(|piece| CLASSES[usize::from(**piece)].is_some()).count() as i32
    }

    fn is_doubtful(&self) -> bool {
        !self.settled.is_legal || self.weakest < SURE
    }

    /// Whether this one is to be believed rather than the other.
    fn is_better(&self, other: &Reading) -> bool {
        (self.settled.is_legal, self.weakest) > (other.settled.is_legal, other.weakest)
    }
}

/// Which of the two ways round a picture lies, and whether that is a guess.
struct Turned {
    is_turned: bool,
    is_guess: bool,
}

/// Whether the board is upside down, from what it reads as either way.
fn turned(upright: &Reading, over: &Reading) -> Turned {
    let surer = upright.weakest - over.weakest;
    let (a, b) = (&upright.settled, &over.settled);
    if a.is_legal != b.is_legal {
        let (legal, other) = if a.is_legal { (a, b) } else { (b, a) };
        // A diagram without a king is not legal and may be right all the same.
        // One that was made legal is no better then.
        if legal.changed.is_empty() || !other.lacks_only_a_king {
            return Turned { is_turned: b.is_legal, is_guess: (surer > 0.0) != a.is_legal };
        }
    }
    if surer.abs() >= SURER {
        return Turned { is_turned: surer < 0.0, is_guess: false };
    }
    let missed = upright.men() - over.men();
    if missed.abs() >= MISSED {
        return Turned { is_turned: missed < 0, is_guess: false };
    }
    let apart = (pawns_apart(&a.position), pawns_apart(&b.position));
    let apart = apart.0.unwrap_or(0.0) - apart.1.unwrap_or(0.0);
    if apart.abs() >= RANKS_APART {
        return Turned { is_turned: apart < 0.0, is_guess: false };
    }
    // Books are printed upright.
    Turned { is_turned: false, is_guess: true }
}

/// Reads one board both ways, unless one look is enough.
fn read_board(board: &Grey, hints: &Hints) -> (Reading, Turned) {
    let known = |is_turned| Turned { is_turned, is_guess: false };
    if let Some(is_turned) = hints.upside_down {
        return (Reading::of(board, is_turned), known(is_turned));
    }
    let upright = Reading::of(board, false);
    let pawns = pawns_apart(&upright.settled.position);
    // Nothing the other way round could be surer by enough. But of a board on
    // its head the pawns may be missed, without a doubt.
    if !upright.is_doubtful() && pawns.is_some_and(|apart| apart > 0.0) {
        return (upright, known(false));
    }
    let over = Reading::of(board, true);
    let has_no_pawns = pawns.or(pawns_apart(&over.settled.position)).is_none();
    if !upright.is_doubtful() && has_no_pawns {
        return (upright, known(false));
    }
    let way = turned(&upright, &over);
    (if way.is_turned { over } else { upright }, way)
}

/// Reads the diagram in a picture, be it drawn or scanned, by comparison and
/// with the network.
pub fn read_by_both(page: View, hints: Hints) -> FenDetection {
    read_both_ways(page, hints, || boards_of(page))
}

/// Reads every diagram in a picture, as they would be read in a book. When
/// there is none, the one reading says why.
pub fn read_each(page: View, hints: Hints) -> Vec<FenDetection> {
    let boards = boards_of(page);
    let mut found = Vec::new();
    if boards.len() > 1 {
        found.extend(boards.iter().map(|quad| read_there(page, quad, hints)));
        found.retain(FenDetection::ok);
    }
    if found.len() < 2 {
        return vec![read_both_ways(page, hints, || boards)];
    }
    in_rows(found)
}

/// Reads one of the boards of a page.
fn read_there(page: View, quad: &Quad, hints: Hints) -> FenDetection {
    let frame = quad.frame();
    let (across, down) = (frame.width * AROUND, frame.height * AROUND);
    let from = |start: f64, more: f64| (start - more).max(0.0) as usize;
    let to = |end: f64, more: f64, size: usize| ((end + more).max(0.0) as usize).min(size);
    let (left, top) = (from(frame.left, across), from(frame.top, down));
    let right = to(frame.left + frame.width, across, page.width);
    let bottom = to(frame.top + frame.height, down, page.height);
    let part = page.crop(top, left, bottom - top, right - left);
    let board = quad.shifted(-(left as f64), -(top as f64));
    let mut found = read_both_ways(part, hints, || vec![board]);
    found.shift(top, left);
    found.is_part = true;
    found
}

/// Puts boards in rows from top to bottom, and in a row from left to right.
fn in_rows(mut boards: Vec<FenDetection>) -> Vec<FenDetection> {
    let place = |board: &FenDetection| {
        let of = |place: BoardBox| (place.top, place.left, place.height);
        board.board_box.map_or((0, 0, 0), of)
    };
    boards.sort_by_key(|board| place(board).0);
    let mut start = 0;
    while let Some(first) = boards.get(start) {
        let (top, _, height) = place(first);
        let in_row = |board: &FenDetection| place(board).0 < top + height / 2;
        let end = start + boards[start..].partition_point(in_row).max(1);
        boards[start..end].sort_by_key(|board| place(board).1);
        start = end;
    }
    boards
}

/// Reads one diagram. `boards` says which there are on the page, the likeliest
/// first, and is only asked when that matters.
fn read_both_ways(page: View, hints: Hints, boards: impl FnOnce() -> Vec<Quad>) -> FenDetection {
    // What is upside down can only be read by the network.
    if hints.upside_down == Some(true) {
        return read_network(page, hints, &boards());
    }
    let mut drawn = detect_fen(page, hints, load_sets(), true);
    drawn.is_part = is_part(page, &drawn);
    let pieces = || drawn.squares.iter().filter(|square| square.piece.is_some());
    let alike = pieces().map(|square| square.fit).sum::<f64>() / pieces().count().max(1) as f64;
    if alike >= OURS && drawn.template_set.starts_with("vector") {
        return drawn;
    }
    let scanned = read_network(page, hints, &boards());
    if alike >= ALIKE && scanned.confidence < SURE { drawn } else { scanned }
}

/// Reads the diagram in a picture with the network. One without a board gives
/// an empty result that says why.
pub fn read_scanned(page: View, hints: Hints) -> FenDetection {
    read_network(page, hints, &boards_of(page))
}

/// The boards on a page, the likeliest first.
fn boards_of(page: View) -> Vec<Quad> {
    let mut boards = find_boards(page);
    if whole(page).is_some() {
        boards.retain(|quad| share_of(page, quad) > SQUARES_ONLY);
    }
    boards
}

fn read_network(page: View, hints: Hints, boards: &[Quad]) -> FenDetection {
    // What is found in other ways is looked at when the first is in doubt.
    let located = || locate_board(page).ok().map(|(board, _)| board.corners());
    let places: [&dyn Fn() -> Option<Quad>; 3] =
        [&|| boards.first().copied(), &|| whole(page), &located];
    let mut best: Option<(Found, Reading, Turned)> = None;
    for quad in places.iter().filter_map(|place| place()) {
        let found = Found::between(page, quad);
        let has_squares = contrast(&found.board) > 0.0;
        let (reading, way) = read_board(&found.board, &hints);
        // Any picture can be read as something. Of one without squares, such as
        // a photograph, only what makes sense as a position is taken.
        let makes_sense = reading.settled.is_legal && reading.weakest >= PLAUSIBLE;
        if (has_squares || makes_sense)
            && best.as_ref().is_none_or(|(_, other, _)| reading.is_better(other))
        {
            best = Some((found, reading, way));
        }
        if best.as_ref().is_some_and(|(_, reading, _)| !reading.is_doubtful()) {
            break;
        }
    }
    let Some((found, reading, way)) = best else {
        let why = "no chessboard pattern was found in this image";
        return FenDetection::nothing(Some(why.into()));
    };
    told(page, hints, &found, &reading, &way, boards.len())
}

/// Whether a picture shows much more than the board that was read in it.
pub fn is_part(page: View, read: &FenDetection) -> bool {
    read.corners().is_some_and(|quad| share_of(page, &quad) < MOST_OF_IT)
}

/// How much of the picture is the board.
fn share_of(page: View, quad: &Quad) -> f64 {
    quad.area() / (page.height * page.width) as f64
}

/// The part of the page a board lies in, cut off at its edges.
fn box_of(page: View, quad: &Quad) -> BoardBox {
    let frame = quad.frame();
    let within = |place: f64, size: usize| place.clamp(0.0, size as f64) as usize;
    let (left, top) = (within(frame.left, page.width), within(frame.top, page.height));
    let right = within(frame.left + frame.width + 1.0, page.width);
    let bottom = within(frame.top + frame.height + 1.0, page.height);
    BoardBox { top, left, height: bottom - top, width: right - left }
}

/// What was read, in the words the other reader uses.
fn told(
    page: View,
    hints: Hints,
    found: &Found,
    reading: &Reading,
    way: &Turned,
    boards: usize,
) -> FenDetection {
    let mut result = FenDetection::nothing(None);
    let board = box_of(page, &found.quad);
    (result.board_box, result.quad) = (Some(board), Some(found.quad));
    result.upside_down = way.is_turned;
    result.is_part = boards > 1 || share_of(page, &found.quad) < MOST_OF_IT;
    (result.template_set, result.sure_from) = (NAME.into(), SURE);
    // It is never certain: of the boards it is surest of, a few are wrong.
    result.confidence = reading.weakest.min(SUREST);
    let printed = (!way.is_turned).then(|| detect_orientation(page, &board, None));
    let printed = printed.filter(|read| read.source == Source::Coordinates);
    let position = &reading.settled.position;
    let grid: Grid = std::array::from_fn(|row| {
        std::array::from_fn(|column| CLASSES[usize::from(position[row * 8 + column])])
    });
    let leaning = leaning(&grid);
    (result.orientation, result.orientation_source) = match (hints.orientation, printed) {
        (Some(bottom), _) => (bottom, Source::Given),
        (None, Some(read)) => {
            result.warnings.extend(read.warnings);
            result.orientation_confidence = read.confidence;
            (read.bottom, Source::Coordinates)
        }
        (None, None) if leaning <= TURNED => {
            result.warnings.push(GUESSED.into());
            (Color::Black, Source::Pieces)
        }
        (None, None) => (Color::White, Source::Upright),
    };
    if result.orientation_source == Source::Given {
        result.orientation_confidence = 1.0;
    }
    result.squares = (0..64)
        .map(|square| {
            let (likely, piece) = (&reading.likely[square], reading.settled.position[square]);
            let others = (0..CLASSES.len()).filter(|other| *other != usize::from(piece));
            let runner_up = others.max_by(|a, b| likely[*a].total_cmp(&likely[*b]));
            let sure = likely[usize::from(piece)];
            SquareReading {
                square: String::new(),
                piece: CLASSES[usize::from(piece)],
                is_light: (square / 8 + square % 8) % 2 == 0,
                confidence: sure,
                fit: sure,
                runner_up: runner_up.and_then(|other| CLASSES[other]),
            }
        })
        .collect();
    complete(&mut result, hints.caption);
    for &square in &reading.settled.changed {
        let name = |piece: Option<char>| piece.map_or("None".into(), String::from);
        let read = CLASSES[usize::from(rules::likeliest(&reading.likely[square]))];
        let now = &result.squares[square];
        let repair = format!("{}: {} → {}", now.square, name(read), name(now.piece));
        result.repaired.push(repair);
    }
    let is_given = result.orientation_source == Source::Given;
    let agreeing = if result.orientation.is_white() { leaning } else { -leaning };
    let doubts = [
        (!reading.settled.is_legal, "the position read from this diagram is not legal; check it"),
        (way.is_guess, "it is not certain that this picture is the right way up"),
        (!is_given && agreeing <= DOUBTFUL, OTHER_WAY),
        (boards > 1, ONE_OF_MANY),
    ];
    result.warnings.extend(doubts.into_iter().filter(|(is_so, _)| *is_so).map(|(_, it)| it.into()));
    result
}

#[cfg(test)]
mod tests {
    use super::rules::Position;
    use super::*;

    const MIDDLE: &str = "r2q1rk1/pp2bppp/2n1bn2/3p4/3N4/2N1B3/PPP1BPPP/R2Q1RK1";

    /// A page of a side, turned by so many degrees.
    fn page(side: usize, turned: f64) -> Grey {
        Grey::from_bytes(side, side, &sample::page(MIDDLE, side, turned))
    }

    #[test]
    fn a_scan_is_read_however_it_was_made() {
        let mut dark = page(700, 2.0);
        // Uneven light, and grain that is the same every time.
        let mut grain = 7_u32;
        for (at, level) in dark.data.iter_mut().enumerate() {
            grain = grain.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let light = 0.6 + 0.2 * (at % 700) as f64 / 700.0;
            *level = (*level * light + f64::from(grain >> 28) - 8.0).clamp(0.0, 255.0);
        }
        for (name, page) in [
            ("straight", page(700, 0.0)),
            ("crooked", page(700, 4.0)),
            ("the other way", page(700, -4.0)),
            ("small", page(450, 0.0)),
            ("dark", dark),
        ] {
            let read = read_scanned(page.view(), Hints::default());
            assert_eq!(read.placement, MIDDLE, "{name}: {:?}", read.warnings);
            assert!(!read.upside_down && read.orientation.is_white(), "{name}");
            assert_eq!((read.template_set.as_str(), read.castling.as_str()), (NAME, "-"));
            assert!(read.confidence <= SUREST, "{name}");
        }
    }

    #[test]
    fn what_this_program_draws_is_left_to_the_templates() {
        // The network is sure of what it reads there, and wrong.
        let drawn = crate::vision::detect::tests::drawn(MIDDLE);
        assert_ne!(read_scanned(drawn.view(), Hints::default()).placement, MIDDLE);
        let read = read_by_both(drawn.view(), Hints::default());
        assert_eq!((read.placement.as_str(), &read.template_set[..6]), (MIDDLE, "vector"));
        let read = read_by_both(page(700, 2.0).view(), Hints::default());
        assert_eq!((read.placement.as_str(), read.template_set.as_str()), (MIDDLE, NAME));
    }

    #[test]
    fn a_picture_on_its_head_is_read_all_the_same() {
        let mut page = page(700, 0.0);
        page.data.reverse();
        let read = read_scanned(page.view(), Hints::default());
        assert!(read.upside_down);
        assert_eq!(read.placement, MIDDLE);
        // The user knows better.
        let hints = Hints { upside_down: Some(false), ..Hints::default() };
        let read = read_scanned(page.view(), hints);
        assert!(!read.upside_down);
        assert_ne!(read.placement, MIDDLE);
    }

    #[test]
    fn the_user_says_who_is_at_the_bottom() {
        let hints = Hints { orientation: Some(Color::Black), ..Hints::default() };
        let read = read_scanned(page(700, 0.0).view(), hints);
        assert_eq!(read.placement, MIDDLE.chars().rev().collect::<String>());
        assert_eq!(read.orientation_source, Source::Given);
        assert!(!read.warnings.iter().any(|warning| warning == OTHER_WAY));
        let read = read_scanned(page(700, 0.0).view(), Hints::default());
        assert_eq!(read.orientation_source, Source::Upright);
        assert!(read.inferred_fields.contains(&"orientation"));
    }

    #[test]
    fn a_board_seen_by_black_is_turned_and_says_so() {
        let seen_by_black: String = MIDDLE.chars().rev().collect();
        let page = Grey::from_bytes(700, 700, &sample::page(&seen_by_black, 700, 0.0));
        let read = read_scanned(page.view(), Hints::default());
        assert_eq!((read.placement.as_str(), read.orientation), (MIDDLE, Color::Black));
        assert!(!read.upside_down && read.inferred_fields.contains(&"orientation"));
        assert_eq!(
            (read.orientation_source, read.warnings),
            (Source::Pieces, vec![GUESSED.into()])
        );
    }

    #[test]
    fn every_board_of_a_page_is_read_and_what_a_drawing_would_lose_is_said() {
        let board = page(700, 0.0);
        let mut pair = Grey::new(700, 1400, vec![245.0; 700 * 1400]);
        for (row, line) in board.view().rows().enumerate() {
            pair.data[row * 1400..][..700].copy_from_slice(line);
        }
        let read = read_scanned(pair.view(), Hints::default());
        assert_eq!(read.placement, MIDDLE);
        assert!(read.is_part && read.warnings.is_empty(), "{:?}", read.warnings);
        assert_eq!(read_each(pair.view(), Hints::default()).len(), 1);
        assert!(!read_each(board.view(), Hints::default())[0].is_part);
        for (row, line) in board.view().rows().enumerate() {
            pair.data[row * 1400 + 700..][..700].copy_from_slice(line);
        }
        let read = read_scanned(pair.view(), Hints::default());
        assert!(read.warnings.iter().any(|it| it.contains("more than one")), "{:?}", read.warnings);

        // Three in two rows, of which one is crooked and one drawn by this
        // program.
        const OTHER: &str = "8/2k5/3p4/p2P1p2/P2P1P2/8/4K3/8";
        let other = Grey::from_bytes(700, 700, &sample::page(OTHER, 700, -3.0));
        let drawn = crate::vision::detect::tests::drawn(MIDDLE);
        let mut page = Grey::new(1400, 1400, vec![245.0; 1400 * 1400]);
        for (part, top, left) in [(&other, 20, 700), (&board, 0, 0), (&drawn, 760, 60)] {
            for (row, line) in part.view().rows().enumerate().take(1400 - top) {
                page.data[(top + row) * 1400 + left..][..line.len()].copy_from_slice(line);
            }
        }
        let read = read_each(page.view(), Hints::default());
        let placements: Vec<&str> = read.iter().map(|read| read.placement.as_str()).collect();
        assert_eq!(placements, [MIDDLE, OTHER, MIDDLE]);
        assert!(read.iter().all(|read| read.is_part));
        assert!(read[..2].iter().all(|read| read.warnings.is_empty()));
        assert!(read[2].template_set.starts_with("vector"));
        let corner = read[1].corners().unwrap().0[0];
        let place = read[1].board_box.unwrap();
        assert!(corner.x > 760.0 && corner.y > 100.0, "{corner:?}");
        assert!(place.left > 760 && place.top > 80, "{place:?}");
    }

    #[test]
    fn a_picture_of_something_else_is_no_diagram() {
        let plain = Grey::new(300, 300, vec![240.0; 90_000]);
        let shaded = Grey::new(300, 300, (0..90_000).map(|at| (at / 300) as f64 * 0.8).collect());
        for page in [plain, shaded, Grey::new(0, 0, Vec::new())] {
            let read = read_scanned(page.view(), Hints::default());
            assert!(!read.ok(), "{}", read.placement);
            assert_eq!(read.warnings.len(), 1);
        }
    }

    #[test]
    fn the_way_round_is_told_by_what_can_be_read() {
        let reading = |position: Position, weakest: f64, is_legal: bool| Reading {
            settled: Settled { position, changed: Vec::new(), is_legal, lacks_only_a_king: false },
            likely: [[0.0; 13]; 64],
            weakest,
        };
        let way = |a: Reading, b: Reading| {
            let way = turned(&a, &b);
            (way.is_turned, way.is_guess)
        };
        let none = [0; 64];
        assert_eq!(way(reading(none, 0.5, false), reading(none, 0.6, true)), (true, false));
        // The surer one is not legal.
        assert_eq!(way(reading(none, 0.5, true), reading(none, 0.6, false)), (false, true));
        assert_eq!(way(reading(none, 0.5, true), reading(none, 0.9, true)), (true, false));
        let (mut upright, mut over) = (none, none);
        (upright[8], upright[48]) = (1, 7);
        (over[8], over[48]) = (7, 1);
        assert_eq!(way(reading(upright, 0.5, true), reading(over, 0.5, true)), (true, false));
        assert_eq!(way(reading(none, 0.5, true), reading(none, 0.5, true)), (false, true));
    }
}
