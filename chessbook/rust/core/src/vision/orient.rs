//! Which way round a diagram is.
//!
//! Nothing inside the squares says so: a board read the wrong way round is not
//! a wrong-looking diagram but a plausible one of a different position. There
//! are two sources of evidence.
//!
//! The coordinates in the margin state the answer. No label has to be read
//! correctly for it: the eight labels of a side are scored as a whole sequence,
//! up against down, which is what makes template matching workable against a
//! book's unknown typeface.
//!
//! Without them, the pawns and the kings say something: both sides' pawns have
//! come from their own end, and most kings are still near it. That is a tendency
//! and not a rule, and nearly every diagram is printed with White at the bottom.
//! So it takes a lot for the other way to be believed, and such a reading says
//! that it was guessed.

use std::path::PathBuf;
use std::sync::OnceLock;

use super::array::{Grey, View, dot, quantile};
use super::detect::BoardBox;
use super::glyph::{self, Font};
use super::raster::resize;
use super::templates::normalised;
use crate::board::Color;
use crate::json::{Value, json};
use crate::render::fontembed::{FONT_DIRS, expand, files_below};

/// Every label is compared at this size.
const GLYPH: usize = 28;

pub const RANKS: &str = "12345678";
pub const FILES: &str = "abcdefgh";

/// Below this a margin holds no legible coordinates, but a smudge, a page
/// number or a caption.
const LEGIBLE: f64 = 0.30;

/// How something the picture may not say was arrived at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Source {
    /// The caller said so.
    Given,
    Coordinates,
    Pieces,
    Caption,
    /// The pieces stand upright, and books put White at the bottom.
    Upright,
    #[default]
    Default,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Given => "given",
            Source::Coordinates => "coordinates",
            Source::Pieces => "pieces",
            Source::Caption => "caption",
            Source::Upright => "upright",
            Source::Default => "default",
        }
    }
}

/// An orientation by the name callers know it by: who sits at the bottom.
pub fn facing(bottom: Color) -> &'static str {
    if bottom.is_white() { "white" } else { "black" }
}

/// Who sits at the bottom of the board, and on what grounds.
#[derive(Clone, Debug, PartialEq)]
pub struct OrientationReading {
    pub bottom: Color,
    pub source: Source,
    pub confidence: f64,
    pub warnings: Vec<String>,
}

impl OrientationReading {
    fn guess(source: Source, warning: &str) -> OrientationReading {
        let warnings = vec![warning.to_string()];
        OrientationReading { bottom: Color::White, source, confidence: 0.0, warnings }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "value": facing(self.bottom),
            "source": self.source.name(),
            "confidence": self.confidence,
            "warnings": self.warnings,
        })
    }
}

/// What stands where on the screen, row 0 at the top, by FEN letter.
pub type Grid = [[Option<char>; 8]; 8];

/// Decides which way round the board at `board` is. The pieces count only when
/// the margins carry no coordinates.
pub fn detect_orientation(grey: View, board: &BoardBox, grid: Option<&Grid>) -> OrientationReading {
    from_coordinates(grey, board).or_else(|| grid.map(orientation_from_pieces)).unwrap_or_else(
        || {
            OrientationReading::guess(
                Source::Default,
                "this diagram carries no coordinates, so White at the bottom was assumed",
            )
        },
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Direction {
    Vertical,
    Horizontal,
}

fn from_coordinates(grey: View, board: &BoardBox) -> Option<OrientationReading> {
    let (bottom, right) = (board.top + board.height, board.left + board.width);
    let (above, before) = (board.top, board.left);
    let below = grey.height.saturating_sub(bottom);
    let after = grey.width.saturating_sub(right);
    use Direction::{Horizontal, Vertical};
    // A book may put its labels on either side, but never far off: what is
    // further is the text of the page.
    let (high, wide) = (board.height * 3 / 16, board.width * 3 / 16);
    let (left, top) = (before.saturating_sub(wide), above.saturating_sub(high));
    let margins = [
        (Vertical, true, grey.crop(board.top, left, board.height, before - left)),
        (Vertical, false, grey.crop(board.top, right, board.height, after.min(wide))),
        (Horizontal, false, grey.crop(bottom, board.left, below.min(high), board.width)),
        (Horizontal, true, grey.crop(top, board.left, above - top, board.width)),
    ];
    let votes: Vec<(Color, f64)> = margins
        .into_iter()
        .filter_map(|(direction, is_before, margin)| {
            sequence_vote(&labels(margin, direction, is_before)?, direction)
        })
        .collect();
    let first = votes.first()?.0;
    let weight = |color| {
        let own = votes.iter().filter(|(vote, _)| *vote == color);
        own.fold(0.0, |total, (_, strength)| total + strength)
    };
    let (white, black) = (weight(Color::White), weight(Color::Black));
    let total = white + black;
    let mut warnings = Vec::new();
    if votes.iter().any(|(vote, _)| *vote != first) {
        warnings.push(
            "the rank and file labels disagree about which way round this diagram is; \
             check it before using the position"
                .to_string(),
        );
    }
    Some(OrientationReading {
        bottom: Color::from_white(white >= black),
        source: Source::Coordinates,
        confidence: if total == 0.0 { 0.0 } else { ((white - black).abs() / total).min(1.0) },
        warnings,
    })
}

type Label = Option<Vec<f64>>;

/// The marks in a margin that line up with the eight squares beside it: those
/// nearest to the board that can be labels. `is_before` is whether the margin
/// ends at the board rather than begins there.
fn labels(margin: View, direction: Direction, is_before: bool) -> Option<[Label; 8]> {
    let is_vertical = direction == Direction::Vertical;
    let (thickness, length) =
        if is_vertical { (margin.width, margin.height) } else { (margin.height, margin.width) };
    if thickness < 6 || length < 32 {
        return None;
    }
    let limit = ink_limit(margin);
    let mut inked = vec![0_usize; thickness];
    for (row, levels) in margin.rows().enumerate() {
        for (column, level) in levels.iter().enumerate() {
            inked[if is_vertical { column } else { row }] += usize::from(*level < limit);
        }
    }
    // A line inked along much of its length is the board's own: its frame, or
    // the blurred edge of its dark squares, which are half of it. Left in, it
    // would stretch every label beside it to the height of its band.
    let is_label = |&count: &usize| (0.005..0.4).contains(&(count as f64 / length as f64));
    let mut lines: Vec<(usize, usize)> = Vec::new();
    for place in (0..thickness).filter(|place| is_label(&inked[*place])) {
        match lines.last_mut() {
            Some((_, end)) if *end == place => *end += 1,
            _ => lines.push((place, place + 1)),
        }
    }
    if is_before {
        lines.reverse();
    }
    let marks = |(first, end): (usize, usize)| -> [Label; 8] {
        std::array::from_fn(|index| {
            let (start, stop) = (index * length / 8, (index + 1) * length / 8);
            let band = if is_vertical {
                margin.crop(start, first, stop - start, end - first)
            } else {
                margin.crop(first, start, end - first, stop - start)
            };
            normalise_label(band, (stop - start) as f64 * LARGEST)
        })
    };
    lines.into_iter().map(marks).find(|marks| marks.iter().flatten().count() >= FEWEST)
}

/// How many of the eight labels have to be seen for them to be a sequence.
const FEWEST: usize = 4;

/// The most of its square's side that a label takes up. What is larger is a
/// piece of a line of text.
const LARGEST: f64 = 0.7;

/// How much darker than the background a pixel of ink is at least, and what
/// part of the way to the darkest there is: the grain of a scan is darker too.
const INK: f64 = 25.0;
const INKED: f64 = 0.4;

/// The level below which a pixel is ink.
fn ink_limit(patch: View) -> f64 {
    let background = background(patch);
    let darkest = quantile(&mut patch.values().collect::<Vec<_>>(), 0.01);
    background - INK.max((background - darkest) * INKED)
}

fn background(patch: View) -> f64 {
    quantile(&mut patch.values().collect::<Vec<_>>(), 0.9)
}

/// Crops a mark to its own ink and pads it to a square, so that a 1 and an 8
/// are compared as shapes at one scale.
fn normalise_label(band: View, largest: f64) -> Label {
    if band.is_empty() {
        return None;
    }
    let (background, limit) = (background(band), ink_limit(band));
    let is_ink = |level: &f64| *level < limit;
    if band.values().filter(is_ink).count() < 4 {
        return None;
    }
    let inked_row = |row: &usize| band.row(*row).iter().any(is_ink);
    let inked_column = |column: &usize| band.rows().any(|row| is_ink(&row[*column]));
    let top = (0..band.height).find(inked_row)?;
    let height = (0..band.height).rev().find(inked_row)? + 1 - top;
    let left = (0..band.width).find(inked_column)?;
    let width = (0..band.width).rev().find(inked_column)? + 1 - left;
    if height.min(width) < 2 || height.max(width) as f64 > largest {
        return None;
    }
    let side = height.max(width);
    let mut square = Grey::new(side, side, vec![background; side * side]);
    let (down, across) = ((side - height) / 2, (side - width) / 2);
    for (row, levels) in band.crop(top, left, height, width).rows().enumerate() {
        let start = (down + row) * side + across;
        square.data[start..start + width].copy_from_slice(levels);
    }
    let pixels = resize(&square.to_bytes(), side, side, GLYPH);
    let label = normalised(&Grey::from_bytes(GLYPH, GLYPH, &pixels).data);
    label.iter().any(|value| *value != 0.0).then_some(label)
}

/// Which reading of the eight labels fits better, and by how much.
///
/// Whole sequences are compared rather than labels: half the labels may be
/// misread and the other half still settles it, since the wrong reading has to
/// explain all eight in the wrong order.
fn sequence_vote(labels: &[Label; 8], direction: Direction) -> Option<(Color, f64)> {
    // With White at the bottom ranks go up the side and files to the right.
    let letters: Vec<char> = match direction {
        Direction::Vertical => RANKS.chars().rev().collect(),
        Direction::Horizontal => FILES.chars().collect(),
    };
    let (mut white, mut black, mut seen) = (0.0, 0.0, 0_u32);
    for (index, label) in labels.iter().enumerate() {
        let Some(label) = label else { continue };
        seen += 1;
        white += likeness(label, letters[index]);
        black += likeness(label, letters[7 - index]);
    }
    if seen == 0 {
        return None;
    }
    let (white, black) = (white / f64::from(seen), black / f64::from(seen));
    if white.max(black) < LEGIBLE {
        return None;
    }
    Some((Color::from_white(white >= black), (white - black).abs()))
}

/// The best correlation between a label and any rendering of a character.
fn likeness(label: &[f64], character: char) -> f64 {
    let references = references().iter().filter(|(name, _)| *name == character);
    references.map(|(_, reference)| dot(label, reference)).max_by(f64::total_cmp).unwrap_or(0.0)
}

/// Faces to draw the reference labels in. The list need not be complete: the
/// comparison of sequences tolerates a book set in none of them.
const TEXT_FACES: [&str; 12] = [
    "arial.ttf",
    "times.ttf",
    "georgia.ttf",
    "calibri.ttf",
    "cour.ttf",
    "DejaVuSans.ttf",
    "DejaVuSerif.ttf",
    "LiberationSans-Regular.ttf",
    "LiberationSerif-Regular.ttf",
    "Helvetica.ttc",
    "Times.ttc",
    "Georgia.ttf",
];

/// Aileron Regular (CC0, <https://dotcolon.net/fonts/aileron>), for a machine
/// with none of the faces above.
const SPARE_FACE: &[u8] = include_bytes!("aileron.ttf");

/// The faces in these directories and those inside them: Linux keeps every
/// family in a directory of its own.
fn text_faces(directories: &[PathBuf]) -> Vec<PathBuf> {
    let is_text_face = |path: &PathBuf| {
        path.file_name()
            .is_some_and(|found| TEXT_FACES.iter().any(|name| found.eq_ignore_ascii_case(name)))
    };
    directories.iter().flat_map(|base| files_below(base)).filter(is_text_face).collect()
}

/// Every coordinate character in every face there is.
fn references() -> &'static [(char, Vec<f64>)] {
    static REFERENCES: OnceLock<Vec<(char, Vec<f64>)>> = OnceLock::new();
    REFERENCES.get_or_init(|| {
        let paths = text_faces(&FONT_DIRS.map(expand)).into_iter();
        let found: Vec<_> =
            paths.filter_map(|path| draw_references(&glyph::read(&path)?)).flatten().collect();
        if found.is_empty() {
            return draw_references(SPARE_FACE).unwrap_or_default();
        }
        found
    })
}

fn draw_references(data: &[u8]) -> Option<Vec<(char, Vec<f64>)>> {
    let font = Font::new(data, (GLYPH * 2) as u16, false)?;
    let corner = (GLYPH as i32, GLYPH as i32 / 2);
    let labels = RANKS.chars().chain(FILES.chars()).filter_map(|character| {
        let drawn = font.draw(character, GLYPH * 3, GLYPH * 3, corner);
        Some((character, normalise_label(drawn.view(), f64::INFINITY)?))
    });
    Some(labels.collect())
}

/// How much a white pawn and a white king on each square of the upper half of a
/// board speak against White at the bottom, in tenths of a logit. On the square
/// where it would be seen from the other side, each speaks as much for it. A
/// black man says what a white one would on the other side of the middle line.
///
/// Fitted to 80,000 positions of games. The other men add nothing to these two.
const PAWN: [[i32; 8]; 4] = [
    [0, 0, 0, 0, 0, 0, 0, 0],
    [15, 12, 12, -3, -14, 6, 9, 12],
    [9, 11, 9, 10, 3, 6, 6, 8],
    [6, 5, 6, 3, 1, 2, 3, 4],
];
const KING: [[i32; 8]; 4] = [
    [21, 25, 20, 20, 17, 11, 15, 5],
    [16, 19, 18, 18, 18, 10, 9, 9],
    [11, 10, 11, 11, 9, 5, 5, -3],
    [5, 5, 6, 4, 1, -1, -2, -1],
];

/// At or below this the board is taken to be seen from Black's side. Of 18,361
/// positions in books, 2 in 10,000 are so the right way round, and 79 in 100 the
/// wrong way.
pub const TURNED: i32 = -60;

/// At or below this it is only said that it may be: 6 in 1,000 the right way
/// round, and 87 in 100 the wrong way.
pub const DOUBTFUL: i32 = -30;

/// How much the pawns and the kings speak for White at the bottom, in tenths of
/// a logit. Seen from the other side the same board gives the opposite.
pub fn leaning(grid: &Grid) -> i32 {
    let mut total = 0;
    for (row, line) in grid.iter().enumerate() {
        for (column, piece) in line.iter().enumerate() {
            let Some(piece) = piece else { continue };
            let table = match piece.to_ascii_lowercase() {
                'p' => &PAWN,
                'k' => &KING,
                _ => continue,
            };
            let row = if piece.is_uppercase() { row } else { 7 - row };
            total += if row < 4 { -table[row][column] } else { table[7 - row][7 - column] };
        }
    }
    total
}

/// What is said of a board whose men may go the other way.
pub const OTHER_WAY: &str = "the pieces stand as if this board were the other way round; check it";

/// What is said when nothing but the pieces tells which way round it is.
pub const GUESSED: &str = "this diagram carries no coordinates, so which way round it is was \
                           guessed from where the pieces stand";

/// Guesses from where each side's men stand. The confidence says how lopsided
/// the evidence was.
pub fn orientation_from_pieces(grid: &Grid) -> OrientationReading {
    let has = |is_white: bool| {
        grid.iter().flatten().flatten().any(|piece| piece.is_uppercase() == is_white)
    };
    if !has(true) || !has(false) {
        return OrientationReading::guess(
            Source::Default,
            "only one side has pieces on this board, so which way round it is cannot be \
             guessed; White at the bottom was assumed",
        );
    }
    let leaning = leaning(grid);
    let mut reading = OrientationReading {
        bottom: Color::from_white(leaning > TURNED),
        confidence: (f64::from(leaning.abs()) / 20.0).tanh(),
        ..OrientationReading::guess(Source::Pieces, GUESSED)
    };
    if reading.bottom.is_white() && leaning <= DOUBTFUL {
        reading.warnings.push(OTHER_WAY.into());
    }
    reading
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ranks down the left of a board, with White at the bottom.
    fn page_with_ranks() -> Grey {
        let font = Font::new(SPARE_FACE, 40, false).unwrap();
        let mut page = Grey::new(400, 480, vec![255.0; 400 * 480]);
        for (row, character) in RANKS.chars().rev().enumerate() {
            let label = font.draw(character, 50, 60, (10, 0));
            for (y, levels) in label.view().rows().enumerate() {
                let start = (row * 50 + y) * 480;
                page.data[start..start + 60].copy_from_slice(levels);
            }
        }
        page
    }

    const BOARD: BoardBox = BoardBox { top: 0, left: 80, height: 400, width: 400 };

    #[test]
    fn a_label_drawn_in_the_spare_face_is_recognised() {
        let reading = detect_orientation(page_with_ranks().view(), &BOARD, None);
        assert_eq!((reading.bottom, reading.source), (Color::White, Source::Coordinates));
    }

    #[test]
    fn the_blurred_edge_of_the_dark_squares_is_no_part_of_a_label() {
        let page = page_with_ranks();
        let mut blurred = page.clone();
        for y in (0..400).filter(|y| y / 50 % 2 == 1) {
            blurred.data[y * 480 + 79] = 211.0;
        }
        let margin =
            |page: &Grey| labels(page.view().crop(0, 0, 400, 80), Direction::Vertical, true);
        assert_eq!(margin(&blurred), margin(&page));
    }

    #[test]
    fn the_grain_of_a_scan_does_not_hide_the_labels() {
        let mut page = page_with_ranks();
        let mut grain = 7_u32;
        for level in &mut page.data {
            grain = grain.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *level = (*level * 0.8 + f64::from(grain >> 26) - 32.0).clamp(0.0, 255.0);
        }
        let reading = detect_orientation(page.view(), &BOARD, None);
        assert_eq!((reading.bottom, reading.source), (Color::White, Source::Coordinates));
    }

    #[test]
    fn the_text_of_the_page_is_no_row_of_labels() {
        // Lines of letters close together, above and below the board.
        let font = Font::new(SPARE_FACE, 24, false).unwrap();
        let mut page = Grey::new(600, 600, vec![255.0; 360_000]);
        for top in [40, 70, 510, 540] {
            for (place, character) in "hgfedcba".chars().cycle().take(42).enumerate() {
                let letter = font.draw(character, 28, 14, (0, 0));
                for (y, levels) in letter.view().rows().enumerate() {
                    let start = (top + y) * 600 + place * 14;
                    page.data[start..start + 14].copy_from_slice(levels);
                }
            }
        }
        let board = BoardBox { top: 100, left: 100, height: 400, width: 400 };
        assert_eq!(detect_orientation(page.view(), &board, None).source, Source::Default);
    }

    #[test]
    fn a_face_in_a_directory_of_its_family_is_found() {
        let base = std::env::temp_dir().join(format!("sigil-chess-faces-{}", std::process::id()));
        let family = base.join("truetype").join("dejavu");
        std::fs::create_dir_all(&family).unwrap();
        std::fs::write(family.join("DejaVuSerif.ttf"), SPARE_FACE).unwrap();
        std::fs::write(family.join("Other.ttf"), SPARE_FACE).unwrap();
        let found = text_faces(std::slice::from_ref(&base));
        std::fs::remove_dir_all(&base).unwrap();
        assert_eq!(found, [family.join("DejaVuSerif.ttf")]);
    }

    #[test]
    fn one_side_alone_says_nothing() {
        let mut grid = Grid::default();
        grid[7][4] = Some('K');
        assert_eq!(orientation_from_pieces(&grid).source, Source::Default);
        grid[0][4] = Some('k');
        let reading = orientation_from_pieces(&grid);
        assert_eq!((reading.source, reading.bottom), (Source::Pieces, Color::White));
        assert!(reading.confidence > 0.9);
    }

    /// The board of a placement as White sees it, and as Black does.
    fn both_ways(placement: &str) -> [Grid; 2] {
        let squares = placement.split('/').flat_map(str::chars).flat_map(|letter| {
            let run = letter.to_digit(10).map_or(1, |run| run as usize);
            std::iter::repeat_n((!letter.is_ascii_digit()).then_some(letter), run)
        });
        let squares: Vec<_> = squares.collect();
        let grid = |at: &dyn Fn(usize) -> usize| -> Grid {
            std::array::from_fn(|row| std::array::from_fn(|column| squares[at(row * 8 + column)]))
        };
        [grid(&|square| square), grid(&|square| 63 - square)]
    }

    #[test]
    fn a_board_seen_by_black_is_told_by_its_pawns_and_kings() {
        for placement in [
            "r2q1rk1/pp2bppp/2n1bn2/3p4/3N4/2N1B3/PPP1BPPP/R2Q1RK1",
            // White has come far, and its men stand nearer to Black's end.
            "r4rk1/1b2Qppp/p3p3/1p1nP1N1/3R4/8/qPP2PPP/2K4R",
            "8/5pk1/4p1p1/3pP2p/3P3P/5KP1/5P2/8",
        ] {
            let [white, black] = both_ways(placement);
            assert_eq!(leaning(&white), -leaning(&black));
            let (white, black) = (orientation_from_pieces(&white), orientation_from_pieces(&black));
            assert_eq!((white.bottom, black.bottom), (Color::White, Color::Black), "{placement}");
            assert_eq!((white.warnings.len(), black.warnings.len()), (1, 1));
        }
    }

    #[test]
    fn an_ending_that_may_be_either_way_round_keeps_white_at_the_bottom() {
        // Kings that have crossed the board, and one pawn about to promote.
        let [white, _] = both_ways("1K6/3P4/8/8/8/8/2r5/3k4");
        let reading = orientation_from_pieces(&white);
        assert!(reading.bottom.is_white());
        assert_eq!(reading.warnings, [GUESSED, OTHER_WAY]);
    }

    #[test]
    fn an_empty_picture_is_no_trouble() {
        let empty = Grey::new(0, 0, Vec::new());
        let board = BoardBox { top: 0, left: 0, height: 10, width: 10 };
        let reading = detect_orientation(empty.view(), &board, None);
        assert_eq!(reading.source, Source::Default);
    }
}
