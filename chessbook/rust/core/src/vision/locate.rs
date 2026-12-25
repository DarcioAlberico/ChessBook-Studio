//! Finding the board in a picture.

use super::array::{View, arange, deviation, mean, median, quantile, sum};

/// Where the board sits in the picture it was found in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardBox {
    pub top: usize,
    pub left: usize,
    pub height: usize,
    pub width: usize,
}

impl BoardBox {
    fn whole(grey: View) -> BoardBox {
        BoardBox { top: 0, left: 0, height: grey.height, width: grey.width }
    }

    pub fn crop<'a>(&self, grey: View<'a>) -> View<'a> {
        grey.crop(self.top, self.left, self.height, self.width)
    }

    /// The box without this part of it on every side.
    pub fn inset(&self, fraction: f64) -> Option<BoardBox> {
        let cut = |size: usize| (size as f64 * fraction) as usize;
        let (down, across) = (cut(self.height), cut(self.width));
        let height = self.height.checked_sub(2 * down)?;
        let width = self.width.checked_sub(2 * across)?;
        (height.min(width) >= SMALLEST).then_some(BoardBox {
            top: self.top + down,
            left: self.left + across,
            height,
            width,
        })
    }
}

/// Side of the smallest picture that can hold a diagram.
const SMALLEST: usize = 32;

const NO_PATTERN: &str = "no chessboard pattern was found in this image";

/// Where the board is, and what is doubtful about it; or why there is none.
///
/// The box and not the crop, since the labels that say which way round it is
/// lie outside it.
///
/// Two methods run and the picture decides. Fitting a ruler of nine lines finds
/// a board inside a frame, a coordinate margin or beside a marker. Scoring
/// whole crops is better on a blurred scan, whose boundaries are too smeared
/// for a ruler. They are judged on how well the cut lines up with the squares,
/// because a crop a few pixels out samples the last file from the wrong place.
pub fn locate_board(grey: View) -> Result<(BoardBox, String), String> {
    if grey.is_empty() {
        return Err("the image is empty".into());
    }
    if grey.height.min(grey.width) < SMALLEST {
        return Err("the image is too small to hold a diagram".into());
    }
    let crop = search_crops(grey);
    let Some(ruled) = fit_grid(grey) else {
        return crop.ok_or_else(|| NO_PATTERN.into());
    };
    Ok(match crop {
        Some((found, note)) if alignment(found.crop(grey)) > alignment(ruled.crop(grey)) => {
            (found, note)
        }
        _ => (ruled, String::new()),
    })
}

/// The sixty-four cells of a board, row 0 at the top.
pub fn cells(board: View<'_>) -> impl Iterator<Item = View<'_>> {
    (0..64).map(move |index| {
        let (row, column) = (index / 8, index % 8);
        let (top, left) = (row * board.height / 8, column * board.width / 8);
        let height = (row + 1) * board.height / 8 - top;
        let width = (column + 1) * board.width / 8 - left;
        board.crop(top, left, height, width)
    })
}

/// Splits a value for each square by the two colours of a chequer pattern.
pub fn chequered<T: Copy>(values: &[T]) -> [Vec<T>; 2] {
    [0, 1].map(|colour| {
        let own =
            values.iter().enumerate().filter(|(index, _)| (index / 8 + index % 8) % 2 == colour);
        own.map(|(_, value)| *value).collect()
    })
}

fn corners<'a>(cell: View<'a>) -> [View<'a>; 4] {
    let (height, width) = ((cell.height / 6).max(1), (cell.width / 6).max(1));
    let (bottom, right) = (cell.height - height, cell.width - width);
    [(0, 0), (0, right), (bottom, 0), (bottom, right)]
        .map(|(top, left)| cell.crop(top, left, height, width))
}

/// The square's own colour, sampled in the corners, where a piece rarely
/// reaches. The mean and not the median: chess fonts shade dark squares with
/// sparse hatching, and the median of one is as white as a light square.
pub fn corner_shade(cell: View) -> f64 {
    let samples: Vec<f64> = corners(cell).iter().flat_map(View::values).collect();
    mean(&samples)
}

/// How squarely a cut lines up with the squares it claims to have cut.
///
/// The four corners of a well cut cell lie on one square and agree. On a cut
/// that is out by part of a square they straddle two, though the cells may
/// still alternate enough to satisfy [`boardness`].
fn alignment(board: View) -> f64 {
    if board.height < 16 || board.width < 16 {
        return 0.0;
    }
    let mut spreads = Vec::with_capacity(64);
    let mut shades = Vec::with_capacity(64);
    for cell in cells(board) {
        let corners = corners(cell).map(|corner| corner.mean());
        let highest = corners.into_iter().fold(f64::NEG_INFINITY, f64::max);
        let lowest = corners.into_iter().fold(f64::INFINITY, f64::min);
        spreads.push(highest - lowest);
        shades.push(mean(&corners));
    }
    let [a, b] = chequered(&shades);
    let separation = (mean(&a) - mean(&b)).abs();
    if separation < 1.0 {
        return 0.0;
    }
    // The median, as a piece reaching into a corner of its own square is no
    // sign of a bad cut.
    (1.0 - median(&mut spreads) / separation).max(0.0)
}

/// How much a crop looks like a chessboard: how cleanly the corners of its
/// squares split into two brightnesses in a chequer pattern.
fn boardness(board: View) -> f64 {
    if board.height < SMALLEST || board.width < SMALLEST {
        return 0.0;
    }
    let shades: Vec<f64> = cells(board).map(corner_shade).collect();
    let [a, b] = chequered(&shades);
    let separation = (mean(&a) - mean(&b)).abs();
    let spread = deviation(&a) + deviation(&b) + 1e-6;
    separation / (separation + spread)
}

/// Scores whole crops and keeps the most chessboard-like. The uncropped
/// picture stays a candidate: a font diagram has white light squares, which
/// cropping to the content eats into.
fn search_crops(grey: View) -> Option<(BoardBox, String)> {
    let bases = [Some(BoardBox::whole(grey)), content_box(grey)];
    let bases: Vec<BoardBox> = bases.into_iter().flatten().collect();
    let trimmed = bases.iter().flat_map(|base| {
        [0.02, 0.04, 0.06, 0.09, 0.12].into_iter().map_while(|fraction| base.inset(fraction))
    });
    let mut best: Option<(BoardBox, f64)> = None;
    for candidate in bases.iter().copied().chain(trimmed) {
        let score = boardness(candidate.crop(grey));
        if best.is_none_or(|(_, highest)| score > highest) {
            best = Some((candidate, score));
        }
    }
    let (board, _) = best.filter(|(_, score)| *score >= 0.25)?;
    let ratio = board.width as f64 / board.height as f64;
    let note = if (0.9..=1.1).contains(&ratio) {
        String::new()
    } else {
        format!(
            "the detected board is {ratio:.2} times as wide as it is tall, so the crop may be wrong"
        )
    };
    Some((board, note))
}

/// The bounding box of what differs from the background around the picture.
fn content_box(grey: View) -> Option<BoardBox> {
    let (bottom, right) = (grey.height - 1, grey.width - 1);
    let sides = [
        grey.crop(0, 0, 1, grey.width),
        grey.crop(bottom, 0, 1, grey.width),
        grey.crop(0, 0, grey.height, 1),
        grey.crop(0, right, grey.height, 1),
    ];
    let background = median(&mut sides.iter().flat_map(View::values).collect::<Vec<_>>());
    let is_content = |level: &f64| (level - background).abs() > 12.0;
    let mut rows: Option<(usize, usize)> = None;
    let (mut left, mut right) = (grey.width, 0);
    for (index, row) in grey.rows().enumerate() {
        if let Some(first) = row.iter().position(is_content) {
            rows = Some((rows.map_or(index, |(top, _)| top), index));
            left = left.min(first);
            right = right.max(row.iter().rposition(is_content).unwrap_or(first));
        }
    }
    let (top, bottom) = rows?;
    Some(BoardBox { top, left, height: bottom - top + 1, width: right - left + 1 })
}

/// How much each of the nine lines counts. The inner seven are real edges in
/// every rank and file. The outer two are whatever was drawn around the board,
/// and a double border at full weight would drag the ruler outwards.
const RULER: [f64; 9] = [0.5, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.5];

/// A ruler laid on the picture. The order is the order of preference.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
struct Fit {
    score: f64,
    left: f64,
    top: f64,
    pitch: f64,
}

/// Finds the nine evenly spaced lines on both axes at once.
///
/// One spacing serves both, because squares are square: on its own, an axis can
/// settle on half the true spacing, where nine lines still land on four real
/// boundaries, but both never do so together.
fn fit_grid(grey: View) -> Option<BoardBox> {
    let region = content_box(grey).unwrap_or_else(|| BoardBox::whole(grey));
    let patch = region.crop(grey);
    let side = patch.height.min(patch.width);
    if side < SMALLEST {
        return None;
    }
    let across = edge_profile(patch, true);
    let down = edge_profile(patch, false);
    let largest = side as f64 / 8.0;
    let smallest = (largest * 0.40).max(4.0);
    if largest < smallest {
        return None;
    }
    // Each axis is scored against its own noise, or the louder one outvotes
    // the other.
    let noise = [&across, &down].map(|profile| Some(mean(profile)).filter(|x| *x != 0.0));
    let [noise_across, noise_down] = noise.map(|noise| noise.unwrap_or(1.0));
    let fit = |pitch: f64| {
        let (left, score_x) = best_offset(&across, patch.width, pitch);
        let (top, score_y) = best_offset(&down, patch.height, pitch);
        Fit { score: score_x / noise_across + score_y / noise_down, left, top, pitch }
    };
    let better = |best: Fit, fit: Fit| if fit > best { fit } else { best };
    let coarse = arange(smallest, largest + 0.5, 0.5).map(fit).reduce(better)?;
    // Refined to a fraction of a pixel: the pitch is multiplied by eight to
    // reach the far edge, and the eighth file pays for all of the error.
    let around = arange(coarse.pitch - 0.75, coarse.pitch + 0.75, 0.05);
    let best = around.filter(|pitch| *pitch > 1.0).map(fit).fold(coarse, better);

    // Nine lines no louder than nine arbitrary places are not a grid.
    if best.score.is_nan() || best.score < sum(&RULER) * 3.0 * 2.0 {
        return None;
    }
    let size = (8.0 * best.pitch).round_ties_even() as usize;
    let board = BoardBox {
        top: region.top + best.top.round_ties_even() as usize,
        left: region.left + best.left.round_ties_even() as usize,
        height: size,
        width: size,
    };
    clamp(board, grey)
}

/// Pulls a box back inside the picture; a board flush with the edge has its
/// boundary half a pixel outside.
fn clamp(board: BoardBox, grey: View) -> Option<BoardBox> {
    let height = board.height.min(grey.height.checked_sub(board.top)?);
    let width = board.width.min(grey.width.checked_sub(board.left)?);
    (height.min(width) >= SMALLEST).then_some(BoardBox { height, width, ..board })
}

/// Where a ruler of this spacing fits best along a profile, and how well.
fn best_offset(profile: &[f64], span: usize, pitch: f64) -> (f64, f64) {
    let limit = (span as f64 - 8.0 * pitch).max(0.0);
    let marks: [f64; 9] = std::array::from_fn(|line| line as f64 * pitch);
    let mut best = (0.0, f64::NEG_INFINITY);
    for offset in arange(0.0, limit + 1.0, 0.25) {
        // Sampled between pixels: a boundary lies between two rows, which is
        // where the difference was measured.
        let score = sum(&std::array::from_fn::<f64, 9, _>(|line| {
            sample(profile, (offset + marks[line]) - 0.5) * RULER[line]
        }));
        if score > best.1 {
            best = (offset, score);
        }
    }
    best
}

/// The value of a profile at a place between two of its points, zero outside.
fn sample(profile: &[f64], place: f64) -> f64 {
    let last = profile.len() - 1;
    if place < 0.0 || place > last as f64 {
        return 0.0;
    }
    let index = place as usize;
    let (low, share) = (profile[index], place - index as f64);
    if share == 0.0 { low } else { (profile[index + 1] - low) * share + low }
}

/// How strongly each line across the picture, or down it, reads as a boundary.
///
/// Summing the change along the line would let the pieces drown the grid, as
/// the flat bases of a whole rank line up. A low quantile asks instead whether
/// the line changes all the way along, which only a boundary between squares
/// does.
fn edge_profile(patch: View, is_across: bool) -> Vec<f64> {
    let mut line = Vec::with_capacity(patch.height.max(patch.width));
    let profile: Vec<f64> = if is_across {
        let columns = 1..patch.width;
        columns
            .map(|column| {
                line.clear();
                line.extend(patch.rows().map(|row| (row[column] - row[column - 1]).abs()));
                quantile(&mut line, 0.25)
            })
            .collect()
    } else {
        let rows = 1..patch.height;
        rows.map(|row| {
            line.clear();
            let pairs = patch.row(row).iter().zip(patch.row(row - 1));
            line.extend(pairs.map(|(below, above)| (below - above).abs()));
            quantile(&mut line, 0.25)
        })
        .collect()
    };
    // Only how far a line stands above its neighbourhood matters: a page
    // darker on one side must not tilt the fit.
    let around = |index: usize| {
        let nearby = &profile[index.saturating_sub(4)..(index + 5).min(profile.len())];
        nearby.iter().fold(0.0, |total, value| total + value * (1.0 / 9.0))
    };
    profile.iter().enumerate().map(|(index, value)| (value - around(index)).max(0.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::super::array::Grey;
    use super::*;

    fn board(side: usize, margin: usize) -> Grey {
        let size = 8 * side + 2 * margin;
        let level = |index: usize| {
            let (row, column) = (index / size, index % size);
            let on_board = |place| (margin..margin + 8 * side).contains(&place);
            if !on_board(row) || !on_board(column) {
                return 255.0;
            }
            let is_dark = ((row - margin) / side + (column - margin) / side) % 2 == 1;
            if is_dark { 140.0 } else { 230.0 }
        };
        Grey::new(size, size, (0..size * size).map(level).collect())
    }

    #[test]
    fn a_board_is_found_where_it_is() {
        for margin in [0, 25] {
            let (found, note) = locate_board(board(30, margin).view()).unwrap();
            let expected = BoardBox { top: margin, left: margin, height: 240, width: 240 };
            assert_eq!((found, note.as_str()), (expected, ""));
        }
    }

    #[test]
    fn a_picture_without_a_board_says_why() {
        let locate = |side: usize| {
            locate_board(Grey::new(side, side, vec![255.0; side * side]).view()).unwrap_err()
        };
        assert_eq!(locate(0), "the image is empty");
        assert_eq!(locate(10), "the image is too small to hold a diagram");
        assert_eq!(locate(200), NO_PATTERN);
    }
}
