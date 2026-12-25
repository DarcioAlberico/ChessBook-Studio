//! Pixel operations that agree with Pillow to the last level.
//!
//! The templates and the thresholds were settled on what Pillow computes, in
//! its fixed-point arithmetic, so its rounding is reproduced here rather than
//! approximated: resampling, blurring, compositing, polygons and ellipses.

use std::f64::consts::PI;

use super::array::Grey;

/// The ITU-R 601 luma of a colour.
pub fn luma([red, green, blue]: [u8; 3]) -> u8 {
    let weighted = u32::from(red) * 19595 + u32::from(green) * 38470 + u32::from(blue) * 7471;
    ((weighted + 0x8000) >> 16) as u8
}

/// The colour of a translucent pixel lying on white paper.
pub fn on_white([red, green, blue, alpha]: [u8; 4]) -> [u8; 3] {
    /// Extra bits kept while blending.
    const PRECISION: u32 = 7;
    if alpha == 0 {
        return [255; 3];
    }
    let alpha = u32::from(alpha);
    let whole = alpha * 255 + 255 * (255 - alpha);
    let above = alpha * 255 * 255 * (1 << PRECISION) / whole;
    let below = 255 * (1 << PRECISION) - above;
    [red, green, blue].map(|level| {
        let mixed = u32::from(level) * above + 255 * below + (0x80 << PRECISION);
        ((((mixed >> 8) + mixed) >> 8) >> PRECISION) as u8
    })
}

/// Bits after the point in a resampling weight.
const WEIGHT_BITS: u32 = 32 - 8 - 2;

fn lanczos(x: f64) -> f64 {
    let sinc = |x: f64| if x == 0.0 { 1.0 } else { (x * PI).sin() / (x * PI) };
    if (-3.0..3.0).contains(&x) { sinc(x) * sinc(x / 3.0) } else { 0.0 }
}

/// For each pixel of the result, the first pixel it draws on and the weights.
fn weights(from: usize, to: usize) -> Vec<(usize, Vec<i32>)> {
    let scale = from as f64 / to as f64;
    let stretch = scale.max(1.0);
    let support = 3.0 * stretch;
    (0..to)
        .map(|index| {
            let centre = (index as f64 + 0.5) * scale;
            let first = (centre - support + 0.5).max(0.0) as usize;
            let last = ((centre + support + 0.5) as usize).min(from);
            let exact: Vec<f64> = (first..last)
                .map(|x| lanczos((x as f64 - centre + 0.5) * (1.0 / stretch)))
                .collect();
            let total = exact.iter().fold(0.0, |total, weight| total + weight);
            let fixed = exact.iter().map(|weight| {
                let weight = if total == 0.0 { *weight } else { weight / total };
                let scaled = weight * f64::from(1 << WEIGHT_BITS);
                (if scaled < 0.0 { scaled - 0.5 } else { scaled + 0.5 }) as i32
            });
            (first, fixed.collect())
        })
        .collect()
}

fn clip(total: i32) -> u8 {
    (total >> WEIGHT_BITS).clamp(0, 255) as u8
}

/// Resamples to a `side` by `side` square with a Lanczos filter, across and
/// then down, in bytes in between.
pub fn resize(pixels: &[u8], height: usize, width: usize, side: usize) -> Vec<u8> {
    const HALF: i32 = 1 << (WEIGHT_BITS - 1);
    let across: Vec<u8> = if width == side {
        pixels.to_vec()
    } else {
        let weights = weights(width, side);
        let rows = pixels.chunks_exact(width.max(1));
        rows.flat_map(|row| {
            weights.iter().map(|(first, weights)| {
                let covered = row[*first..].iter().zip(weights);
                clip(covered.fold(HALF, |sum, (&level, weight)| sum + i32::from(level) * weight))
            })
        })
        .collect()
    };
    if height == side {
        return across;
    }
    let mut out = Vec::with_capacity(side * side);
    for (first, weights) in weights(height, side) {
        let mut sums = vec![HALF; side];
        for (row, weight) in across[first * side..].chunks_exact(side).zip(weights) {
            for (sum, &level) in sums.iter_mut().zip(row) {
                *sum += i32::from(level) * weight;
            }
        }
        out.extend(sums.into_iter().map(clip));
    }
    out
}

/// Blurs a square picture by three box blurs each way, which is close to a
/// Gaussian of this radius.
pub fn gaussian_blur(pixels: &[u8], side: usize, radius: f32) -> Vec<u8> {
    let radius = box_radius(radius, 3);
    let mut out = pixels.to_vec();
    for _ in 0..2 {
        for line in out.chunks_exact_mut(side.max(1)) {
            for _ in 0..3 {
                box_blur(line, radius);
            }
        }
        out = transposed(&out, side);
    }
    out
}

/// The box whose repeated use has the spread of a Gaussian of this radius.
/// <https://www.mia.uni-saarland.de/Publications/gwosdek-ssvm11.pdf>
fn box_radius(radius: f32, passes: u8) -> f32 {
    let spread = radius * radius / f32::from(passes);
    let length = (12.0 * f64::from(spread) + 1.0).sqrt() as f32;
    let whole = ((f64::from(length) - 1.0) / 2.0).floor() as f32;
    let mut part = (2.0 * whole + 1.0) * (whole * (whole + 1.0) - 3.0 * spread);
    part /= 6.0 * (spread - (whole + 1.0) * (whole + 1.0));
    whole + part
}

/// One pass over one line. The pixels at the ends stand in for those beyond.
fn box_blur(line: &mut [u8], radius: f32) {
    let source: Vec<u32> = line.iter().map(|&level| u32::from(level)).collect();
    let Some(last) = source.len().checked_sub(1) else { return };
    let whole = radius as isize;
    let inner = ((1 << 24) as f32 / (radius * 2.0 + 1.0)) as u32;
    let outer = ((1 << 24) - (whole as u32 * 2 + 1) * inner) / 2;
    let at = |place: isize| source[place.clamp(0, last as isize) as usize];
    for (x, level) in line.iter_mut().enumerate() {
        let x = x as isize;
        let box_sum: u32 = (x - whole..=x + whole).map(at).sum();
        let rim = at(x - whole - 1) + at(x + whole + 1);
        *level = ((box_sum * inner + rim * outer + (1 << 23)) >> 24) as u8;
    }
}

fn transposed(pixels: &[u8], side: usize) -> Vec<u8> {
    (0..side).flat_map(|x| (0..side).map(move |y| pixels[y * side + x])).collect()
}

/// A square canvas of one byte a pixel.
pub struct Canvas {
    side: i32,
    pixels: Vec<u8>,
}

/// One side of a polygon.
#[derive(Clone, Copy)]
struct Edge {
    x: (i32, i32),
    y: (i32, i32),
    start: (i32, i32),
    slope: f32,
}

impl Edge {
    fn new((x0, y0): (i32, i32), (x1, y1): (i32, i32)) -> Edge {
        Edge {
            x: (x0.min(x1), x0.max(x1)),
            y: (y0.min(y1), y0.max(y1)),
            start: (x0, y0),
            slope: if y0 == y1 { 0.0 } else { (x1 - x0) as f32 / (y1 - y0) as f32 },
        }
    }

    fn x_at(&self, y: i32) -> f32 {
        (y - self.start.1) as f32 * self.slope + self.start.0 as f32
    }

    fn covers(&self, y: i32) -> bool {
        (self.y.0..=self.y.1).contains(&y)
    }

    fn is_flat(&self) -> bool {
        self.y.0 == self.y.1
    }
}

impl Canvas {
    pub fn new(side: usize, level: u8) -> Canvas {
        Canvas { side: side as i32, pixels: vec![level; side * side] }
    }

    pub fn to_grey(&self) -> Grey {
        Grey::from_bytes(self.side as usize, self.side as usize, &self.pixels)
    }

    /// Fills a row from `x0` to `x1`, both included.
    fn span(&mut self, x0: i32, y: i32, x1: i32, ink: u8) {
        if (0..self.side).contains(&y) {
            let row = y * self.side;
            for x in x0.max(0)..=x1.min(self.side - 1) {
                self.pixels[(row + x) as usize] = ink;
            }
        }
    }

    pub fn polygon(&mut self, points: &[(f64, f64)], fill: u8, outline: Option<u8>) {
        let points: Vec<(i32, i32)> = points.iter().map(|&(x, y)| (x as i32, y as i32)).collect();
        let sides = || points.iter().copied().zip(points.iter().copied().cycle().skip(1));
        self.fill(&edges(&points), fill);
        if let Some(ink) = outline {
            for (from, to) in sides() {
                self.line(from, to, ink);
            }
        }
    }

    /// Scan line by scan line, between the sides it crosses.
    fn fill(&mut self, edges: &[Edge], ink: u8) {
        let slanted: Vec<Edge> = edges.iter().copied().filter(|edge| !edge.is_flat()).collect();
        let top = edges.iter().map(|edge| edge.y.0).min().unwrap_or(0).clamp(0, self.side);
        let bottom = edges.iter().map(|edge| edge.y.1).max().unwrap_or(-1).min(self.side);
        for y in top..=bottom {
            let mut crossings = crossings(&slanted, y, bottom);
            crossings.sort_by(f32::total_cmp);
            let mut x = if crossings.is_empty() { -1 } else { 0 };
            for pair in crossings.as_chunks::<2>().0 {
                let end = round_down(pair[1]);
                if end < x {
                    continue;
                }
                let start = round_up(pair[0]).max(x);
                if end < start {
                    continue;
                }
                self.flat_edges(edges, y, &mut x, ink);
                self.span(start, y, end, ink);
                x = end + 1;
            }
            self.flat_edges(edges, y, &mut x, ink);
        }
    }

    /// Draws the horizontal sides on this row that the filling has reached.
    fn flat_edges(&mut self, edges: &[Edge], y: i32, x: &mut i32, ink: u8) {
        for edge in edges.iter().filter(|edge| edge.is_flat() && edge.y.0 == y) {
            let (mut start, end) = edge.x;
            if *x != -1 && *x < start {
                continue;
            }
            if *x > start {
                start = *x;
                if end < start {
                    continue;
                }
            }
            self.span(start, y, end, ink);
            *x = end + 1;
        }
    }

    /// Bresenham's line, without its last point.
    fn line(&mut self, (mut x, mut y): (i32, i32), (x1, y1): (i32, i32), ink: u8) {
        let (width, height) = ((x1 - x).abs(), (y1 - y).abs());
        let (step_x, step_y) = ((x1 - x).signum(), (y1 - y).signum());
        let is_wide = width > height;
        let (long, short) = if is_wide { (width, height) } else { (height, width) };
        let mut error = 2 * short - long;
        for _ in 0..long {
            self.span(x, y, x, ink);
            let sideways = short > 0 && error >= 0;
            if sideways {
                error -= 2 * long;
            }
            error += 2 * short;
            if is_wide || sideways {
                x += step_x;
            }
            if !is_wide || sideways {
                y += step_y;
            }
        }
    }

    /// An ellipse in the box between two corners.
    pub fn ellipse(&mut self, corners: [f64; 4], fill: u8, outline: Option<u8>) {
        let [x0, y0, x1, y1] = corners.map(|place| place as i32);
        let (width, height) = (x1 - x0, y1 - y0);
        if width < 0 || height < 0 {
            return;
        }
        let mut draw = |thickness, ink| {
            for (left, y, right) in ellipse_spans(width, height, thickness) {
                let x = |place: i32| x0 + (place + width) / 2;
                self.span(x(left), y0 + (y + height) / 2, x(right), ink);
            }
        };
        draw(width + height, fill);
        if let Some(ink) = outline {
            draw(1, ink);
        }
    }
}

fn edges(points: &[(i32, i32)]) -> Vec<Edge> {
    let mut edges: Vec<Edge> = Vec::with_capacity(points.len());
    for (index, pair) in points.windows(2).enumerate() {
        let (from, to) = (pair[0], pair[1]);
        let before = index.checked_sub(1).map(|index| points[index]);
        // A horizontal side straight after another one continues it.
        if let (Some(before), Some(last)) = (before, edges.last_mut())
            && from.1 == to.1
            && from.1 == before.1
        {
            if to.0 > from.0 && from.0 > before.0 {
                last.x.1 = to.0;
                continue;
            }
            if to.0 < from.0 && from.0 < before.0 {
                last.x.0 = to.0;
                continue;
            }
        }
        edges.push(Edge::new(from, to));
    }
    if let (Some(&first), Some(&last)) = (points.first(), points.last())
        && first != last
    {
        edges.push(Edge::new(last, first));
    }
    edges
}

/// Where the sides cross a row. Sides that meet in a corner are made to
/// overlap, so that a slender tip does not come out as separate dots.
fn crossings(edges: &[Edge], y: i32, bottom: i32) -> Vec<f32> {
    let mut found: Vec<f32> = Vec::with_capacity(edges.len() * 2);
    for (index, edge) in edges.iter().enumerate().filter(|(_, edge)| edge.covers(y)) {
        let x = edge.x_at(y);
        found.push(x);
        if y == edge.y.1 && y < bottom {
            found.push(x);
        } else if edge.slope != 0.0 && found.len() % 2 == 1 && x.round() == x {
            let step = if y == bottom { -1 } else { 1 };
            let corner = edges[..index].iter().enumerate().find(|(_, other)| {
                let is_same_way = (edge.slope > 0.0) == (other.slope > 0.0) && other.slope != 0.0;
                is_same_way && x == other.x_at(y) && other.covers(y + step)
            });
            let Some((place, other)) = corner else { continue };
            let (a, b) = (edge.x_at(y + step), other.x_at(y + step));
            let is_rising = edge.slope > 0.0;
            if let Some(crossing) = found.get_mut(place) {
                *crossing = match (y == edge.y.1, is_rising) {
                    (true, true) => a.max(b) + 1.0,
                    (true, false) => a.min(b) - 1.0,
                    (false, true) => a.min(b),
                    (false, false) => a.max(b) + 1.0,
                };
            }
        }
    }
    found
}

fn round_up(x: f32) -> i32 {
    let size = (x.abs() + 0.5).floor() as i32;
    if x >= 0.0 { size } else { -size }
}

fn round_down(x: f32) -> i32 {
    let size = (x.abs() - 0.5).ceil() as i32;
    if x >= 0.0 { size } else { -size }
}

/// A quarter of an ellipse, followed from its side up to its top in steps of
/// two half pixels, always to the neighbour nearest the curve.
struct Quarter {
    size: (i64, i64),
    next: Option<(i32, i32)>,
    end: (i32, i32),
}

impl Quarter {
    fn new(a: i32, b: i32) -> Quarter {
        Quarter {
            size: (i64::from(a) * i64::from(a), i64::from(b) * i64::from(b)),
            next: (a >= 0 && b >= 0).then_some((a, b % 2)),
            end: (a % 2, b),
        }
    }

    fn distance(&self, (x, y): (i32, i32)) -> i64 {
        let (x, y) = (i64::from(x), i64::from(y));
        let (a, b) = self.size;
        (a * y * y + b * x * x - a * b).abs()
    }
}

impl Iterator for Quarter {
    type Item = (i32, i32);

    fn next(&mut self) -> Option<(i32, i32)> {
        let (x, y) = self.next?;
        self.next = (self.next != Some(self.end)).then(|| {
            let mut best = (x, y + 2);
            if x > 1 {
                for other in [(x - 2, y + 2), (x - 2, y)] {
                    if self.distance(best) > self.distance(other) {
                        best = other;
                    }
                }
            }
            best
        });
        Some((x, y))
    }
}

/// The rows of an ellipse of this thickness, about its centre in half pixels.
fn ellipse_spans(a: i32, b: i32, thickness: i32) -> Vec<(i32, i32, i32)> {
    let mut spans = Vec::new();
    let mut outer = Quarter::new(a, b);
    let mut inner = Quarter::new(a - 2 * (thickness - 1), b - 2 * (thickness - 1));
    let innermost = a % 2;
    let mut current = outer.next();
    let mut left = innermost;
    while let Some((right, y)) = current {
        let mut row_left = left;
        current = outer.find(|point| point.1 > y);
        left = loop {
            match inner.next() {
                Some((x, inner_y)) if inner_y <= y => row_left = x,
                Some((x, _)) => break x,
                None => break innermost,
            }
        };
        let has_right = row_left > 0 || row_left < right;
        for y in if y > 0 { vec![-y, y] } else { vec![-y] } {
            spans.push((-right, y, -row_left));
            if has_right {
                spans.push((if row_left == 0 { 2 } else { row_left }, y, right));
            }
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_become_the_grey_pillow_gives() {
        assert_eq!(luma([0xF0, 0xD9, 0xB5]), 220);
        assert_eq!(luma([0xB5, 0x88, 0x63]), 145);
        assert_eq!(on_white([10, 20, 30, 0]), [255; 3]);
        assert_eq!(on_white([10, 20, 30, 255]), [10, 20, 30]);
    }

    #[test]
    fn a_flat_picture_stays_flat() {
        let flat = vec![200; 60 * 70];
        assert_eq!(resize(&flat, 60, 70, 48), vec![200; 48 * 48]);
        assert_eq!(gaussian_blur(&[90; 81], 9, 2.0), vec![90; 81]);
    }

    #[test]
    fn shapes_stay_on_the_canvas() {
        let mut canvas = Canvas::new(8, 0);
        canvas.polygon(&[(-5.0, -5.0), (20.0, -5.0), (20.0, 20.0), (-5.0, 20.0)], 9, None);
        assert_eq!(canvas.pixels, vec![9; 64]);
        canvas.ellipse([-4.0, -4.0, 30.0, 30.0], 7, Some(3));
        canvas.polygon(&[], 1, Some(1));
    }
}
