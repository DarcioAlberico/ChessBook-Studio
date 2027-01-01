//! Pixel operations as OpenCV has them, for the boards to be found in a scan
//! where ChessVisionOFF finds them.

use super::shape::Quad;
use crate::vision::array::{Grey, View};

/// A picture in bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct Plane {
    pub height: usize,
    pub width: usize,
    pub data: Vec<u8>,
}

impl Plane {
    pub fn of(grey: View) -> Plane {
        let data = grey.values().map(|level| level.clamp(0.0, 255.0).round() as u8).collect();
        Plane { height: grey.height, width: grey.width, data }
    }

    fn rows(&self) -> impl Iterator<Item = &[u8]> {
        self.data.chunks_exact(self.width.max(1))
    }
}

/// Convolves with the same symmetric kernel across and down. `beyond` says
/// which pixel stands in for one outside.
fn smoothed(plane: &Plane, kernel: &[f32], beyond: fn(isize, isize) -> isize) -> Vec<f32> {
    let (height, width, reach) = (plane.height, plane.width, kernel.len() / 2);
    let mut across = vec![0.0_f32; height * width];
    let mut line = vec![0.0_f32; width + 2 * reach];
    for (row, out) in plane.rows().zip(across.chunks_exact_mut(width)) {
        for (x, level) in line.iter_mut().enumerate() {
            let from = beyond(x as isize - reach as isize, width as isize);
            *level = f32::from(row[from as usize]);
        }
        for (tap, weight) in kernel.iter().enumerate() {
            for (sum, level) in out.iter_mut().zip(&line[tap..]) {
                *sum += weight * level;
            }
        }
    }
    let mut out = vec![0.0_f32; height * width];
    for (y, out) in out.chunks_exact_mut(width).enumerate() {
        for (tap, weight) in kernel.iter().enumerate() {
            let from = beyond((y + tap) as isize - reach as isize, height as isize) as usize;
            for (sum, level) in out.iter_mut().zip(&across[from * width..][..width]) {
                *sum += weight * level;
            }
        }
    }
    out
}

/// The pixel as far inside the edge as this place is outside it.
fn mirrored(place: isize, size: isize) -> isize {
    if size == 1 {
        return 0;
    }
    let around = place.rem_euclid(2 * (size - 1));
    around.min(2 * (size - 1) - around)
}

fn nearest(place: isize, size: isize) -> isize {
    place.clamp(0, size - 1)
}

/// Which pixels are darker than what lies around them: 1 for ink.
pub fn inked(plane: &Plane) -> Plane {
    /// How much darker than its surroundings ink is, and how wide those are.
    const DARKER: i16 = 8;
    const AROUND: usize = 41;
    if plane.data.is_empty() {
        return plane.clone();
    }
    let bytes = |levels: Vec<f32>| levels.into_iter().map(|level| (level + 0.5) as u8).collect();
    let soft = smoothed(plane, &[0.0625, 0.25, 0.375, 0.25, 0.0625], mirrored);
    let soft = Plane { data: bytes(soft), ..*plane };
    let spread = 0.3 * ((AROUND as f32 - 1.0) * 0.5 - 1.0) + 0.8;
    let bell = (0..AROUND).map(|tap| {
        let away = tap as f32 - (AROUND / 2) as f32;
        (-away * away / (2.0 * spread * spread)).exp()
    });
    let bell: Vec<f32> = bell.collect();
    let total: f32 = bell.iter().sum();
    let bell: Vec<f32> = bell.iter().map(|weight| weight / total).collect();
    let around: Vec<u8> = bytes(smoothed(&soft, &bell, nearest));
    let is_ink = |(level, around): (&u8, &u8)| i16::from(*level) - i16::from(*around) <= -DARKER;
    Plane {
        data: soft.data.iter().zip(&around).map(|pair| u8::from(is_ink(pair))).collect(),
        ..soft
    }
}

/// Steps from a pixel to those that a closing looks at beside it.
pub type Steps = &'static [(isize, isize)];
pub const SQUARE: Steps =
    &[(-1, -1), (0, -1), (1, -1), (-1, 0), (0, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];
pub const FALLING: Steps = &[(-1, -1), (0, 0), (1, 1)];
pub const RISING: Steps = &[(1, -1), (0, 0), (-1, 1)];

/// Ink with the gaps closed that are narrower than these steps.
pub fn closed(ink: &Plane, steps: Steps) -> Plane {
    let grown = swept(ink, steps, 0, u8::max);
    swept(&grown, steps, 1, u8::min)
}

fn swept(ink: &Plane, steps: Steps, start: u8, take: fn(u8, u8) -> u8) -> Plane {
    let (width, height) = (ink.width as isize, ink.height as isize);
    let mut data = vec![start; ink.data.len()];
    for &(across, down) in steps {
        for y in (-down).max(0)..height.min(height - down) {
            let (first, last) = ((-across).max(0), width.min(width - across));
            if first >= last {
                continue;
            }
            let length = (last - first) as usize;
            let to = &mut data[(y * width + first) as usize..][..length];
            let from = &ink.data[((y + down) * width + first + across) as usize..][..length];
            for (to, from) in to.iter_mut().zip(from) {
                *to = take(*to, *from);
            }
        }
    }
    Plane { data, ..*ink }
}

pub fn joined(ink: &Plane, other: &Plane) -> Plane {
    let data = ink.data.iter().zip(&other.data).map(|(a, b)| a | b).collect();
    Plane { data, ..*ink }
}

/// The square picture, `side` wide, of what lies between four corners. Outside
/// the picture it is black.
pub fn straightened(grey: View, quad: &Quad, side: usize) -> Grey {
    let place = quad.spread();
    let last = (side.max(2) - 1) as f64;
    let (height, width) = (grey.height as isize, grey.width as isize);
    let level = |x: isize, y: isize| {
        let is_inside = (0..width).contains(&x) && (0..height).contains(&y);
        if is_inside { grey.at(y as usize, x as usize) } else { 0.0 }
    };
    let mut data = Vec::with_capacity(side * side);
    for row in 0..side {
        for column in 0..side {
            let at = place.at(column as f64 / last, row as f64 / last);
            let (left, top) = (at.x.floor(), at.y.floor());
            let (across, down) = (at.x - left, at.y - top);
            let (x, y) = (left as isize, top as isize);
            let upper = level(x, y) * (1.0 - across) + level(x + 1, y) * across;
            let lower = level(x, y + 1) * (1.0 - across) + level(x + 1, y + 1) * across;
            data.push((upper * (1.0 - down) + lower * down).round());
        }
    }
    Grey::new(side, side, data)
}

/// What of each pixel goes into each of `to`: the first and the shares.
fn shares(from: usize, to: usize) -> Vec<(usize, Vec<f64>)> {
    let scale = from as f64 / to as f64;
    let share = |index: usize| {
        let (start, stop) = (index as f64 * scale, ((index + 1) as f64 * scale).min(from as f64));
        let (first, last) = (start.floor() as usize, (stop - 1e-9).floor() as usize);
        let covered = |pixel: usize| ((pixel + 1) as f64).min(stop) - (pixel as f64).max(start);
        (first, (first..=last).map(|pixel| covered(pixel) / (stop - start)).collect())
    };
    (0..to).map(share).collect()
}

/// A smaller picture, each pixel the mean of those it covers.
pub fn shrunk(grey: View, height: usize, width: usize) -> Grey {
    let (rows, columns) = (shares(grey.height, height), shares(grey.width, width));
    let mut data = vec![0.0; height * width];
    for ((top, down), out) in rows.iter().zip(data.chunks_exact_mut(width)) {
        for (row, weight) in down.iter().enumerate() {
            let line = grey.row(top + row);
            for ((left, across), sum) in columns.iter().zip(out.iter_mut()) {
                let covered = line[*left..].iter().zip(across);
                *sum += weight * covered.map(|(level, share)| level * share).sum::<f64>();
            }
        }
    }
    Grey::new(height, width, data)
}

#[cfg(test)]
mod tests {
    use super::super::shape::Point;
    use super::*;

    fn drawn(lines: &[&str]) -> Plane {
        let data = lines.iter().flat_map(|line| line.bytes().map(|byte| u8::from(byte == b'#')));
        Plane { height: lines.len(), width: lines[0].len(), data: data.collect() }
    }

    #[test]
    fn ink_is_what_is_darker_than_its_surroundings_whatever_the_paper() {
        for paper in [250.0, 110.0] {
            let mut grey = Grey::new(60, 60, vec![paper; 3600]);
            for y in 25..35 {
                grey.data[y * 60 + 25..y * 60 + 35].fill(paper - 80.0);
            }
            let ink = inked(&Plane::of(grey.view()));
            assert_eq!((ink.data[30 * 60 + 30], ink.data[5 * 60 + 5]), (1, 0));
        }
    }

    #[test]
    fn a_closing_along_the_diagonal_joins_squares_that_touch_at_a_corner() {
        // As OpenCV closes them, also what it adds at the edges.
        let apart = drawn(&["##...", "##...", ".....", "...##", "...##"]);
        let falling = drawn(&["##...", "###..", ".###.", "..###", "...##"]);
        let rising = drawn(&["###..", "##...", "#...#", "...##", "..###"]);
        assert_eq!(closed(&apart, FALLING), falling);
        assert_eq!(closed(&apart, RISING), rising);
        assert_eq!(joined(&apart, &falling), falling);
    }

    #[test]
    fn a_picture_is_straightened_and_shrunk() {
        let grey = Grey::new(4, 4, (0..16).map(f64::from).collect());
        let point = |x: f64, y: f64| Point { x, y };
        let quad = Quad([point(0.0, 0.0), point(3.0, 0.0), point(3.0, 3.0), point(0.0, 3.0)]);
        assert_eq!(straightened(grey.view(), &quad, 4), grey);
        let turned = Quad([quad.0[2], quad.0[3], quad.0[0], quad.0[1]]);
        assert_eq!(straightened(grey.view(), &turned, 4).data[0], 15.0);
        assert_eq!(shrunk(grey.view(), 2, 2).data, [2.5, 4.5, 10.5, 12.5]);
        let uneven = shrunk(Grey::new(1, 3, vec![0.0, 3.0, 6.0]).view(), 1, 2);
        assert!((uneven.data[0] - 1.0).abs() < 1e-9 && (uneven.data[1] - 5.0).abs() < 1e-9);
    }
}
