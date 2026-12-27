//! Taking the hatching off the dark squares of a printed board.
//!
//! Printed diagrams often shade a dark square with lines instead of grey. The
//! lines are as black as the pieces, and their slope, spacing and place change
//! from one source to the next, so no template can be drawn for them. But the
//! empty dark squares of the same board show where the lines run. What lies
//! under a line is unknown, and is filled in from what shows between the lines.
//! The piece that remains stands on white paper, like one on a light square.

use super::array::{Grey, quantile};
use super::raster::gaussian_blur;
use super::templates::CELL;

/// Blurring by this much turns hatching into an even grey.
pub const SOFT: f32 = 3.0;

/// How far around a line its filling is taken from.
const REACH: f64 = 2.0;

/// How much rougher than a light square a hatched one is at least: in levels,
/// and in proportion, as a noisy scan is rough on both.
const ROUGH: (f64, f64) = (12.0, 3.0);

/// A border this wide around a square is seldom touched by a piece.
const RIM: usize = 4;

/// The lines are looked for as many pixels as this away, which is as far as two
/// of them lie apart in hatching that reads as a shade.
const REACH_OF_LINES: i32 = 4;

pub fn softened(cell: &Grey, radius: f32) -> Grey {
    Grey::from_bytes(CELL, CELL, &gaussian_blur(&cell.to_bytes(), CELL, radius))
}

/// Whether the dark squares are drawn with lines or dots. `soft` holds the same
/// cells softened.
///
/// The smoothest quarter of each colour is compared, as that leaves the pieces
/// out of it.
pub fn is_hatched(cells: &[Grey], soft: &[Grey], shades: &[bool]) -> bool {
    let roughness = |shade: bool| {
        let own = (0..cells.len()).filter(|&index| shades[index] == shade);
        let mut found: Vec<f64> =
            own.map(|index| distance(&cells[index].data, &soft[index].data)).collect();
        quantile(&mut found, 0.25)
    };
    let (light, dark) = (roughness(true), roughness(false));
    dark > ROUGH.0 && dark > light * ROUGH.1
}

/// The even grey of a cell, and after it how rough each part of it is. Neither
/// depends on where the lines run. The grey alone would not do: a white piece
/// with its black outline may be as dark, all in all, as the hatching.
pub fn grain(cell: &Grey, soft: &Grey) -> Grey {
    let lines = cell.data.iter().zip(&soft.data).map(|(level, soft)| (level - soft).abs());
    let rough = softened(&Grey::new(CELL, CELL, lines.collect()), SOFT);
    Grey::new(2 * CELL, CELL, [soft.data.as_slice(), &rough.data].concat())
}

fn distance(a: &[f64], b: &[f64]) -> f64 {
    let total: f64 = a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum();
    (total / a.len().max(1) as f64).sqrt()
}

/// The cells with the hatching gone from the dark squares. `empty` lists dark
/// squares that hold no piece, and so show the lines alone.
pub fn without_hatching(cells: &[Grey], shades: &[bool], empty: &[usize]) -> Vec<Grey> {
    let clean = |(index, cell): (usize, &Grey)| {
        if shades[index] {
            return cell.clone();
        }
        let others = empty.iter().filter(|&&empty| empty != index);
        let nearest = others
            .map(|&empty| (nearest_shift(cell, &cells[empty]), &cells[empty]))
            .min_by(|(a, _), (b, _)| a.1.total_cmp(&b.1));
        nearest.map_or_else(|| cell.clone(), |((shift, _), empty)| fill(cell, empty, shift))
    };
    cells.iter().enumerate().map(clean).collect()
}

/// How far to move the lines of an empty square, down and across, in halves of
/// a pixel.
type Shift = (i32, i32);

/// The lines need not run through every square at the same place, so those of an
/// empty one are moved until they meet the ones at the rim of the cell. Says
/// how far, and what difference remains.
fn nearest_shift(cell: &Grey, empty: &Grey) -> (Shift, f64) {
    let search = |around: Shift, reach: i32, step: i32| {
        let along = move |place: i32| (-reach..=reach).map(move |by| place + by * step);
        along(around.0)
            .flat_map(|down| along(around.1).map(move |across| (down, across)))
            .map(|shift| (shift, mismatch(cell, empty, shift)))
            .fold((around, f64::INFINITY), |best, next| if next.1 < best.1 { next } else { best })
    };
    let (whole, _) = search((0, 0), REACH_OF_LINES, 2);
    search(whole, 1, 1)
}

/// The level that an empty square, so moved, has at `index`. None beyond its
/// edge.
fn moved(empty: &Grey, index: usize, (down, across): Shift) -> Option<f64> {
    let from = |place: usize, by: i32| {
        let halves = 2 * place as i32 + by;
        let (low, high) = (halves.div_euclid(2), (halves + 1).div_euclid(2));
        (low >= 0 && high < CELL as i32).then_some((low as usize, high as usize))
    };
    let (rows, columns) = (from(index / CELL, down)?, from(index % CELL, across)?);
    let at = |row: usize, column: usize| empty.data[row * CELL + column];
    let row = |row: usize| at(row, columns.0) + at(row, columns.1);
    Some((row(rows.0) + row(rows.1)) / 4.0)
}

/// How far the rim of a cell is from that of an empty square, so moved.
fn mismatch(cell: &Grey, empty: &Grey, shift: Shift) -> f64 {
    let is_rim = |place: usize| !(RIM..CELL - RIM).contains(&place);
    let (mut total, mut count) = (0.0, 0_u32);
    for index in (0..CELL * CELL).filter(|index| is_rim(index / CELL) || is_rim(index % CELL)) {
        if let Some(level) = moved(empty, index, shift) {
            total += (cell.data[index] - level).powi(2);
            count += 1;
        }
    }
    total / f64::from(count.max(1))
}

/// Every pixel in so far as the hatching left it visible, and what is visible
/// around it for the rest.
fn fill(cell: &Grey, hatching: &Grey, shift: Shift) -> Grey {
    let paper = quantile(&mut hatching.data.clone(), 0.95).max(1.0);
    let visible = |index: usize| {
        moved(hatching, index, shift).map_or(0.0, |level| (level / paper).clamp(0.0, 1.0).powi(2))
    };
    let visible: Vec<f64> = (0..cell.data.len()).map(visible).collect();
    let seen: Vec<f64> = cell.data.iter().zip(&visible).map(|(level, part)| level * part).collect();
    let (around, share) = (spread(&seen), spread(&visible));
    let levels = (0..cell.data.len()).map(|index| {
        let filling = (around[index] / share[index].max(1e-6)).min(255.0);
        seen[index] + (1.0 - visible[index]) * filling
    });
    Grey::new(CELL, CELL, levels.collect())
}

/// A Gaussian blur of numbers, with nothing beyond the edges.
fn spread(values: &[f64]) -> Vec<f64> {
    let reach = (3.0 * REACH) as usize;
    let weights: Vec<f64> =
        (0..=reach).map(|step| (-((step * step) as f64) / (2.0 * REACH * REACH)).exp()).collect();
    let along = |values: &[f64]| -> Vec<f64> {
        // Transposed on the way out, so that twice is across and then down.
        let place = |index: usize| (index % CELL, index / CELL);
        (0..CELL * CELL)
            .map(place)
            .map(|(row, column)| {
                let near = column.saturating_sub(reach)..=(column + reach).min(CELL - 1);
                near.map(|x| values[row * CELL + x] * weights[x.abs_diff(column)]).sum()
            })
            .collect()
    };
    along(&along(values))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Slanting lines eight pixels apart that start at `phase`, and on them a
    /// white disc with a black outline if there is one.
    fn square(phase: usize, has_disc: bool) -> Grey {
        let level = |index: usize| {
            let (row, column) = (index / CELL, index % CELL);
            let from_middle = ((row as f64 - 23.5).hypot(column as f64 - 23.5)) as usize;
            match from_middle {
                0..11 if has_disc => 255.0,
                11..14 if has_disc => 0.0,
                _ if (row + column + phase) % 8 < 3 => 0.0,
                _ => 255.0,
            }
        };
        Grey::new(CELL, CELL, (0..CELL * CELL).map(level).collect())
    }

    #[test]
    fn a_hatched_board_is_told_from_a_plain_one() {
        let shades: Vec<bool> = (0..64).map(|index| (index / 8 + index % 8) % 2 == 0).collect();
        let board = |dark: Grey| -> Vec<Grey> {
            let white = Grey::new(CELL, CELL, vec![255.0; CELL * CELL]);
            shades.iter().map(|&light| if light { white.clone() } else { dark.clone() }).collect()
        };
        let is_hatched = |cells: Vec<Grey>| {
            let soft: Vec<Grey> = cells.iter().map(|cell| softened(cell, SOFT)).collect();
            super::is_hatched(&cells, &soft, &shades)
        };
        assert!(is_hatched(board(square(0, false))));
        assert!(!is_hatched(board(Grey::new(CELL, CELL, vec![140.0; CELL * CELL]))));
    }

    #[test]
    fn the_lines_go_and_the_piece_stays() {
        // The lines start elsewhere in the square that shows them.
        let cells = [square(3, true), square(0, false), square(6, false)];
        let cleaned = without_hatching(&cells, &[false; 3], &[1]);
        // It cannot show its own lines, so it stays as it is.
        assert_eq!(cleaned[1], cells[1]);
        assert!(cleaned[2].data.iter().all(|level| *level > 200.0));
        let at = |row: usize, column: usize| cleaned[0].data[row * CELL + column];
        assert!(at(24, 24) > 200.0 && at(6, 6) > 200.0 && at(40, 6) > 200.0);
        assert!(at(24, 11) < 90.0 && at(24, 36) < 90.0 && at(11, 24) < 90.0);
    }

    #[test]
    fn lines_are_moved_by_halves_of_a_pixel() {
        let empty = square(0, false);
        assert_eq!(moved(&empty, 0, (0, 0)), Some(empty.data[0]));
        assert_eq!(moved(&empty, 2, (0, 1)), Some(127.5));
        assert_eq!(moved(&empty, 0, (0, -1)), None);
        assert_eq!(nearest_shift(&empty, &empty).1, 0.0);
    }
}
