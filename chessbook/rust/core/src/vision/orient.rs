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
//! Without them, White's men are usually nearer White's end. That is a tendency
//! and not a rule, so such a reading says that it was guessed.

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
    // A book may put its labels on either side.
    let margins = [
        (Vertical, grey.crop(board.top, 0, board.height, before)),
        (Vertical, grey.crop(board.top, right, board.height, after)),
        (Horizontal, grey.crop(bottom, board.left, below, board.width)),
        (Horizontal, grey.crop(0, board.left, above, board.width)),
    ];
    let votes: Vec<(Color, f64)> = margins
        .into_iter()
        .filter_map(|(direction, margin)| sequence_vote(&labels(margin, direction)?, direction))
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

/// The marks in a margin that line up with the eight squares beside it.
fn labels(margin: View, direction: Direction) -> Option<[Label; 8]> {
    let is_vertical = direction == Direction::Vertical;
    let (thickness, length) =
        if is_vertical { (margin.width, margin.height) } else { (margin.height, margin.width) };
    if thickness < 6 || length < 32 {
        return None;
    }
    let limit = background(margin) - INK;
    let mut inked = vec![0_usize; thickness];
    for (row, levels) in margin.rows().enumerate() {
        for (column, level) in levels.iter().enumerate() {
            inked[if is_vertical { column } else { row }] += usize::from(*level < limit);
        }
    }
    // A line inked along much of its length is the board's own: its frame, or
    // the blurred edge of its dark squares, which are half of it. Left in, it
    // would stretch every label beside it to the height of its band.
    let is_label = |&count: &usize| count > 0 && (count as f64 / length as f64) < 0.4;
    let first = inked.iter().position(is_label)?;
    let last = inked.iter().rposition(is_label)?;
    let thickness = last - first + 1;
    let strip = if is_vertical {
        margin.crop(0, first, length, thickness)
    } else {
        margin.crop(first, 0, thickness, length)
    };
    Some(std::array::from_fn(|index| {
        let (start, stop) = (index * length / 8, (index + 1) * length / 8);
        normalise_label(if is_vertical {
            strip.crop(start, 0, stop - start, thickness)
        } else {
            strip.crop(0, start, thickness, stop - start)
        })
    }))
}

/// How much darker than the background a pixel of ink is.
const INK: f64 = 25.0;

fn background(patch: View) -> f64 {
    quantile(&mut patch.values().collect::<Vec<_>>(), 0.9)
}

/// Crops a mark to its own ink and pads it to a square, so that a 1 and an 8
/// are compared as shapes at one scale.
fn normalise_label(band: View) -> Label {
    if band.is_empty() {
        return None;
    }
    let background = background(band);
    let is_ink = |level: &f64| *level < background - INK;
    if band.values().filter(is_ink).count() < 4 {
        return None;
    }
    let inked_row = |row: &usize| band.row(*row).iter().any(is_ink);
    let inked_column = |column: &usize| band.rows().any(|row| is_ink(&row[*column]));
    let top = (0..band.height).find(inked_row)?;
    let height = (0..band.height).rev().find(inked_row)? + 1 - top;
    let left = (0..band.width).find(inked_column)?;
    let width = (0..band.width).rev().find(inked_column)? + 1 - left;
    if height.min(width) < 2 {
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
    let (mut white, mut black, mut seen) = (0.0, 0.0, 0);
    for (index, label) in labels.iter().enumerate() {
        let Some(label) = label else { continue };
        seen += 1;
        white += likeness(label, letters[index]);
        black += likeness(label, letters[7 - index]);
    }
    if seen < 4 {
        return None; // too few to call it a sequence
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
        Some((character, normalise_label(drawn.view())?))
    });
    Some(labels.collect())
}

/// Guesses from where each side's men stand. The confidence says how lopsided
/// the evidence was.
pub fn orientation_from_pieces(grid: &Grid) -> OrientationReading {
    let mean_row = |is_white: bool| {
        let (mut total, mut count) = (0, 0);
        for (row, line) in grid.iter().enumerate() {
            let own = line.iter().flatten().filter(|piece| piece.is_uppercase() == is_white);
            let own = own.count();
            total += row * own;
            count += own;
        }
        (count > 0).then(|| total as f64 / count as f64)
    };
    let (Some(white), Some(black)) = (mean_row(true), mean_row(false)) else {
        return OrientationReading::guess(
            Source::Default,
            "only one side has pieces on this board, so which way round it is cannot be \
             guessed; White at the bottom was assumed",
        );
    };
    let separation = white - black;
    OrientationReading {
        bottom: Color::from_white(separation >= 0.0),
        // Seven rows apart is as lopsided as a board can be.
        confidence: (separation.abs() / 7.0).min(1.0),
        ..OrientationReading::guess(
            Source::Pieces,
            "this diagram carries no coordinates, so which way round it is was guessed from \
             where the pieces stand",
        )
    }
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
        let margin = |page: &Grey| labels(page.view().crop(0, 0, 400, 80), Direction::Vertical);
        assert_eq!(margin(&blurred), margin(&page));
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
        assert_eq!((reading.source, reading.confidence), (Source::Pieces, 1.0));
        assert_eq!(reading.bottom, Color::White);
    }

    #[test]
    fn an_empty_picture_is_no_trouble() {
        let empty = Grey::new(0, 0, Vec::new());
        let board = BoardBox { top: 0, left: 0, height: 10, width: 10 };
        let reading = detect_orientation(empty.view(), &board, None);
        assert_eq!(reading.source, Source::Default);
    }
}
