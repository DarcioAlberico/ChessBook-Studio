//! The reference cells a square is compared with.
//!
//! Templates are drawn, never collected: the vector piece set and every chess
//! font with a profile are rendered into cells of one size. So the recogniser
//! is exact on the diagrams this project makes, and supporting a new source
//! means adding a profile rather than gathering pictures.
//!
//! A set is one visual style: empty and the twelve pieces, on both shades.
//! Every set is tried and the one that explains the board best is kept, which
//! also names the style of the source.

use std::sync::OnceLock;

use super::array::{Grey, View, dot, mean};
use super::classic;
use super::glyph::{self, Font};
use super::raster::{Canvas, gaussian_blur, resize};
use crate::board::{Color, Piece};
use crate::render::fontembed::find_font_file;
use crate::render::fontprofile::{available_profiles, load_profile};
use crate::render::pieces::{Outline, SQUARE_SIZE, piece_shapes};

/// Side of a cell when it is compared.
pub const CELL: usize = 48;

/// Part of a cell cut off each side before comparing, to be rid of grid lines.
/// Templates lose the same, or a piece would be a seventh larger in the picture
/// than in its template, enough to take a rook for a king.
pub const CELL_INSET: f64 = 0.06;

/// Templates are drawn at this size and then trimmed, which loses no detail.
const DRAWN: usize = 55;

/// What a square can hold: nothing, or a piece by its FEN letter.
pub const CLASSES: [Option<char>; 13] = [
    None,
    Some('P'),
    Some('N'),
    Some('B'),
    Some('R'),
    Some('Q'),
    Some('K'),
    Some('p'),
    Some('n'),
    Some('b'),
    Some('r'),
    Some('q'),
    Some('k'),
];

/// Square colours of the vector sets; printed diagrams use one of the three.
const SCHEMES: [(&str, [u8; 3], [u8; 3]); 3] = [
    ("vector-wood", [0xF0, 0xD9, 0xB5], [0xB5, 0x88, 0x63]),
    ("vector-grey", [0xFF; 3], [0xC0; 3]),
    ("vector-mono", [0xFF; 3], [0x80; 3]),
];

/// Every set is also kept softened by these radii. A scan is blurred, and a
/// sharp reference correlates so badly with it that only the empty squares
/// would be read.
const BLURS: [u8; 3] = [0, 1, 2];

/// One visual style's reference cells.
#[derive(Clone, Debug, Default)]
pub struct TemplateSet {
    pub identifier: String,
    pub display_name: String,
    /// `vector` or `font`.
    pub source: String,
    /// Normalised cells by the shade of the square and then by class.
    cells: [[Option<Vec<f64>>; CLASSES.len()]; 2],
}

/// Where a piece stands in [`CLASSES`].
pub fn class_of(piece: Option<char>) -> Option<usize> {
    CLASSES.iter().position(|class| *class == piece)
}

impl TemplateSet {
    pub fn new(identifier: String, display_name: String, source: String) -> TemplateSet {
        TemplateSet { identifier, display_name, source, ..TemplateSet::default() }
    }

    pub fn is_complete(&self) -> bool {
        self.cells.iter().flatten().all(Option::is_some)
    }

    pub fn cell(&self, class: usize, is_light: bool) -> Option<&[f64]> {
        self.cells[usize::from(is_light)].get(class)?.as_deref()
    }

    pub fn insert(&mut self, class: usize, is_light: bool, normalised: Vec<f64>) {
        if let Some(cell) = self.cells[usize::from(is_light)].get_mut(class) {
            *cell = Some(normalised);
        }
    }
}

/// Cuts the rim off a cell, for templates and candidates alike.
pub fn trim_cell(cell: View) -> View {
    let inset = |size: usize| ((size as f64 * CELL_INSET) as usize).max(1);
    let (down, across) = (inset(cell.height), inset(cell.width));
    if cell.height > 4 * down && cell.width > 4 * across {
        cell.crop(down, across, cell.height - 2 * down, cell.width - 2 * across)
    } else {
        cell
    }
}

/// Resamples a cell to the size everything is compared at. The one place a
/// cell changes size, so that templates and candidates cannot drift apart.
pub fn fit_cell(cell: View) -> Grey {
    let cell = cell.to_grey();
    if (cell.height, cell.width) == (CELL, CELL) || cell.data.is_empty() {
        return cell;
    }
    Grey::from_bytes(CELL, CELL, &resize(&cell.to_bytes(), cell.height, cell.width, CELL))
}

/// Moves the mean to zero and the length to one, so that correlation ignores
/// how bright and how contrasted the source is.
pub fn normalised(values: &[f64]) -> Vec<f64> {
    let middle = mean(values);
    let centred: Vec<f64> = values.iter().map(|value| value - middle).collect();
    let length = dot(&centred, &centred).sqrt();
    if length == 0.0 || centred.is_empty() {
        return centred;
    }
    centred.iter().map(|value| value / length).collect()
}

/// One style as it was drawn: sharp cells, by shade and class.
struct Drawing {
    identifier: String,
    display_name: String,
    source: &'static str,
    cells: Vec<(usize, bool, Grey)>,
}

impl Drawing {
    /// Draws every class on both shades with `draw`.
    fn new(
        identifier: String,
        display_name: String,
        source: &'static str,
        draw: impl Fn(Option<char>, bool) -> Option<Grey>,
    ) -> Option<Drawing> {
        let squares = [true, false].into_iter().flat_map(|is_light| {
            CLASSES.into_iter().enumerate().map(move |(class, piece)| (class, piece, is_light))
        });
        let cells = squares.map(|(class, piece, is_light)| {
            Some((class, is_light, fit_cell(trim_cell(draw(piece, is_light)?.view()))))
        });
        Some(Drawing { identifier, display_name, source, cells: cells.collect::<Option<_>>()? })
    }

    fn softened(&self, radius: u8) -> TemplateSet {
        let suffix = if radius == 0 { String::new() } else { format!("~{radius}") };
        let mut set = TemplateSet::new(
            format!("{}{suffix}", self.identifier),
            self.display_name.clone(),
            self.source.into(),
        );
        for (class, is_light, cell) in &self.cells {
            let soft = (radius > 0).then(|| {
                let pixels = gaussian_blur(&cell.to_bytes(), CELL, f32::from(radius));
                Grey::from_bytes(CELL, CELL, &pixels)
            });
            let cell = soft.as_ref().unwrap_or(cell);
            set.insert(*class, *is_light, normalised(&cell.data));
        }
        set
    }
}

/// The project's own piece set.
fn vector_drawing(name: &str, light: [u8; 3], dark: [u8; 3]) -> Option<Drawing> {
    Drawing::new(name.into(), name.into(), "vector", |piece, is_light| {
        // The plain mean of the channels, not the luma pictures are read with.
        let shade: u16 = (if is_light { light } else { dark }).map(u16::from).iter().sum();
        let mut canvas = Canvas::new(DRAWN, (shade / 3) as u8);
        if let Some(piece) = piece {
            draw_piece(&mut canvas, Piece::from_symbol(piece)?)?;
        }
        Some(canvas.to_grey())
    })
}

fn draw_piece(canvas: &mut Canvas, piece: Piece) -> Option<()> {
    const STROKE: u8 = 0x11;
    let scale = DRAWN as f64 / SQUARE_SIZE;
    let (fill, detail) = if piece.color == Color::White { (0xFF, 0x11) } else { (0x2B, 0xF2) };
    for shape in piece_shapes(&piece.symbol().to_string()).ok()? {
        let ink = if shape.is_detail { detail } else { fill };
        let outline = (!shape.is_detail).then_some(STROKE);
        match shape.outline {
            Outline::Polygon(points) => {
                let points: Vec<_> = points.iter().map(|(x, y)| (x * scale, y * scale)).collect();
                canvas.polygon(&points, ink, outline);
            }
            Outline::Ellipse { cx, cy, rx, ry } => {
                let corners = [cx - rx, cy - ry, cx + rx, cy + ry].map(|place| place * scale);
                canvas.ellipse(corners, ink, outline);
            }
        }
    }
    Some(())
}

/// The pieces of most books, whether or not there is a font here.
fn classic_drawing() -> Option<Drawing> {
    let name = || "classic".to_string();
    Drawing::new(name(), name(), "vector", |piece, is_light| {
        Some(Grey::from_bytes(classic::SQUARE, classic::SQUARE, &classic::square(piece, is_light)))
    })
}

/// A chess font's squares. `None` when the font is not on this machine, or
/// when its profile is of no use: that must not stop the others.
fn font_drawing(identifier: &str) -> Option<Drawing> {
    let profile = load_profile(identifier).ok()?;
    let data = glyph::read(&find_font_file(&profile, &[])?)?;
    let font = Font::new(&data, DRAWN as u16, profile.symbol_encoded)?;
    // A chess font's cell is as wide as its characters and as high as its
    // line, which is not square in every family.
    let width = font.advance('p').round_ties_even().max(1.0) as usize;
    let height = usize::try_from(font.ascent + font.descent).ok()?;
    let name = format!("font:{identifier}");
    Drawing::new(name, profile.display_name.clone(), "font", |piece, is_light| {
        let character = profile.square(piece, is_light).ok()?.chars().next()?;
        Some(font.draw(character, height, width, (0, 0)))
    })
}

/// Every set this machine can draw, sharp and softened. Drawn once.
pub fn load_sets() -> &'static [TemplateSet] {
    static SETS: OnceLock<Vec<TemplateSet>> = OnceLock::new();
    SETS.get_or_init(|| {
        let mut profiles: Vec<String> = available_profiles().into_keys().collect();
        profiles.sort_unstable();
        let vector =
            SCHEMES.iter().filter_map(|&(name, light, dark)| vector_drawing(name, light, dark));
        let fonts = profiles.iter().filter_map(|identifier| font_drawing(identifier));
        vector
            .chain(classic_drawing())
            .chain(fonts)
            .flat_map(|drawing| BLURS.map(|radius| drawing.softened(radius)))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vector_sets_are_always_there() {
        let sets = load_sets();
        assert!(sets.len() >= 9 && sets.iter().all(TemplateSet::is_complete));
        assert_eq!(sets[1].identifier, "vector-wood~1");
        let pawn = sets[0].cell(1, true).unwrap();
        assert!((dot(pawn, pawn) - 1.0).abs() < 1e-9);
        // An empty square is flat, and correlates with nothing.
        assert!(sets[0].cell(0, true).unwrap().iter().all(|level| *level == 0.0));
    }

    #[test]
    fn a_cell_is_trimmed_only_when_there_is_enough_of_it() {
        let cell = Grey::new(50, 50, vec![1.0; 2500]);
        assert_eq!(trim_cell(cell.view()).height, 44);
        assert_eq!(fit_cell(trim_cell(cell.view())).data, vec![1.0; CELL * CELL]);
        let small = Grey::new(4, 4, vec![1.0; 16]);
        assert_eq!(trim_cell(small.view()).height, 4);
    }
}
