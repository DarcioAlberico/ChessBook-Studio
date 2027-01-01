//! Outlines of ink, and the four-sided shapes they come down to.

use super::plane::Plane;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    fn to(self, other: Point) -> Point {
        Point { x: other.x - self.x, y: other.y - self.y }
    }

    /// The point this share of the way to another.
    pub fn towards(self, other: Point, share: f64) -> Point {
        let way = self.to(other);
        Point { x: self.x + way.x * share, y: self.y + way.y * share }
    }

    fn dot(self, other: Point) -> f64 {
        self.x * other.x + self.y * other.y
    }

    fn cross(self, other: Point) -> f64 {
        self.x * other.y - self.y * other.x
    }

    pub fn distance(self, other: Point) -> f64 {
        self.to(other).dot(self.to(other)).sqrt()
    }
}

/// A rectangle along the edges of the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl Frame {
    /// The part of two frames that both cover, as a share of what either does.
    pub fn overlap(&self, other: &Frame) -> f64 {
        let across =
            (self.left + self.width).min(other.left + other.width) - self.left.max(other.left);
        let down = (self.top + self.height).min(other.top + other.height) - self.top.max(other.top);
        let both = across.max(0.0) * down.max(0.0);
        both / (self.width * self.height + other.width * other.height - both)
    }

    pub fn corners(&self) -> Quad {
        let (right, bottom) = (self.left + self.width, self.top + self.height);
        let corner = |x: f64, y: f64| Point { x, y };
        Quad([
            corner(self.left, self.top),
            corner(right, self.top),
            corner(right, bottom),
            corner(self.left, bottom),
        ])
    }
}

/// Four corners: top left, top right, bottom right and bottom left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad(pub [Point; 4]);

impl Quad {
    /// Puts four corners in order, by the angle around their middle. To go by
    /// their sums alone names one corner twice when a board stands on its tip.
    pub fn sorted(mut corners: [Point; 4]) -> Quad {
        let middle = Point {
            x: corners.iter().map(|corner| corner.x).sum::<f64>() / 4.0,
            y: corners.iter().map(|corner| corner.y).sum::<f64>() / 4.0,
        };
        let angle = |corner: &Point| {
            let way = middle.to(*corner);
            way.y.atan2(way.x)
        };
        corners.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
        let sum = |place: &usize| corners[*place].x + corners[*place].y;
        let first = (0..4).min_by(|a, b| sum(a).total_cmp(&sum(b))).unwrap_or(0);
        corners.rotate_left(first);
        Quad(corners)
    }

    pub fn area(&self) -> f64 {
        let next = self.0.iter().cycle().skip(1);
        self.0.iter().zip(next).map(|(a, b)| a.cross(*b)).sum::<f64>().abs() / 2.0
    }

    /// The longer side over the shorter one, as it lies and not as the page
    /// does.
    pub fn elongation(&self) -> f64 {
        let Some(tight) = tightest(&self.0) else { return f64::INFINITY };
        let [a, b, c, _] = tight.0;
        let (one, other) = (a.distance(b), b.distance(c));
        if one.min(other) <= 0.0 { f64::INFINITY } else { one.max(other) / one.min(other) }
    }

    /// The whole pixels around it.
    pub fn frame(&self) -> Frame {
        // A corner on a whole pixel may have been worked out a hair before it.
        let whole = |place: f64| (place + 1e-6).trunc();
        let (left, right) = ends(self.0.iter().map(|corner| whole(corner.x)));
        let (top, bottom) = ends(self.0.iter().map(|corner| whole(corner.y)));
        Frame { left, top, width: (right - left).max(1.0), height: (bottom - top).max(1.0) }
    }

    pub fn scaled(&self, scale: f64) -> Quad {
        Quad(self.0.map(|corner| Point { x: corner.x * scale, y: corner.y * scale }))
    }

    pub fn shifted(&self, right: f64, down: f64) -> Quad {
        Quad(self.0.map(|corner| Point { x: corner.x + right, y: corner.y + down }))
    }

    /// Where the points of a square come to lie in it.
    pub fn spread(&self) -> Spread {
        let [a, b, c, d] = self.0;
        let (one, two) = (c.to(b), c.to(d));
        let bent = Point { x: a.x - b.x + c.x - d.x, y: a.y - b.y + c.y - d.y };
        let whole = one.cross(two);
        let is_flat = whole.abs() < 1e-12;
        let g = if is_flat { 0.0 } else { bent.cross(two) / whole };
        let h = if is_flat { 0.0 } else { one.cross(bent) / whole };
        Spread {
            x: [b.x - a.x + g * b.x, d.x - a.x + h * d.x, a.x],
            y: [b.y - a.y + g * b.y, d.y - a.y + h * d.y, a.y],
            depth: [g, h],
        }
    }
}

fn ends(numbers: impl Iterator<Item = f64>) -> (f64, f64) {
    numbers.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), it| (low.min(it), high.max(it)))
}

/// The perspective that takes a square of side 1 to four corners.
pub struct Spread {
    x: [f64; 3],
    y: [f64; 3],
    depth: [f64; 2],
}

impl Spread {
    pub fn at(&self, across: f64, down: f64) -> Point {
        let depth = self.depth[0] * across + self.depth[1] * down + 1.0;
        let along = |line: &[f64; 3]| (line[0] * across + line[1] * down + line[2]) / depth;
        Point { x: along(&self.x), y: along(&self.y) }
    }

    /// Which point of the square comes to lie here. None does when the corners
    /// are all on one line.
    pub fn back(&self, place: Point) -> Option<Point> {
        let ([a, b, c], [d, e, f], [g, h]) = (self.x, self.y, self.depth);
        // How far across and down it is solves two equations.
        let (one, two) = (
            Point { x: a - g * place.x, y: d - g * place.y },
            Point { x: b - h * place.x, y: e - h * place.y },
        );
        let wanted = Point { x: place.x - c, y: place.y - f };
        let whole = one.cross(two);
        let share = |part: f64| part / whole;
        (whole.abs() > 1e-9)
            .then(|| Point { x: share(wanted.cross(two)), y: share(one.cross(wanted)) })
    }
}

/// The smallest rectangle around some points, at whatever angle.
pub fn tightest(points: &[Point]) -> Option<Quad> {
    let hull = hull(points);
    let mut best: Option<(f64, Quad)> = None;
    for (place, from) in hull.iter().enumerate() {
        let to = hull[(place + 1) % hull.len()];
        let length = from.distance(to);
        if length == 0.0 {
            continue;
        }
        let way = from.to(to);
        let along = Point { x: way.x / length, y: way.y / length };
        let aside = Point { x: -along.y, y: along.x };
        let (left, right) = ends(hull.iter().map(|point| point.dot(along)));
        let (low, high) = ends(hull.iter().map(|point| point.dot(aside)));
        let area = (right - left) * (high - low);
        if best.as_ref().is_none_or(|(smallest, _)| area < *smallest) {
            let corner = |a: f64, b: f64| Point {
                x: along.x * a + aside.x * b,
                y: along.y * a + aside.y * b,
            };
            let corners =
                [corner(left, low), corner(right, low), corner(right, high), corner(left, high)];
            best = Some((area, Quad(corners)));
        }
    }
    best.map(|(_, quad)| quad)
}

/// The corners of the shape a band around the points would take.
fn hull(points: &[Point]) -> Vec<Point> {
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    sorted.dedup();
    if sorted.len() < 3 {
        return sorted;
    }
    let half = |points: &mut dyn Iterator<Item = &Point>| {
        let mut side: Vec<Point> = Vec::new();
        for &point in points {
            while let [.., a, b] = side[..]
                && a.to(b).cross(a.to(point)) <= 0.0
            {
                side.pop();
            }
            side.push(point);
        }
        side.pop();
        side
    };
    let mut hull = half(&mut sorted.iter());
    hull.extend(half(&mut sorted.iter().rev()));
    hull
}

/// Steps to the eight neighbours, from the one to the right and up.
const AROUND: [(isize, isize); 8] =
    [(1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1), (0, 1), (1, 1)];

/// The outlines of all ink, of the outside and of the holes, by the points
/// where they turn. Only those at least as large as `smallest` pixels are kept.
/// <https://doi.org/10.1016/0734-189X(85)90016-7>
pub fn outlines(ink: &Plane, smallest: f64) -> Vec<Vec<Point>> {
    const SEEN: i8 = 2;
    const SEEN_ON_THE_RIGHT: i8 = -2;
    // A rim without ink, so that no step leads out.
    let wide = ink.width + 2;
    let mut pixels = vec![0_i8; wide * (ink.height + 2)];
    for (row, line) in ink.data.chunks_exact(ink.width.max(1)).enumerate() {
        for (pixel, ink) in pixels[(row + 1) * wide + 1..].iter_mut().zip(line) {
            *pixel = *ink as i8;
        }
    }
    let steps = AROUND.map(|(across, down)| across + down * wide as isize);
    let point = |at: usize| Point { x: (at % wide) as f64 - 1.0, y: (at / wide) as f64 - 1.0 };
    let mut outlines = Vec::new();
    for place in wide..pixels.len() - wide {
        let (before, here) = (pixels[place - 1], pixels[place]);
        let is_hole = here == 0 && before >= 1;
        if !(is_hole || here == 1 && before == 0) {
            continue;
        }
        let start = if is_hole { place - 1 } else { place };
        let beside = |at: usize, turn: usize| at.wrapping_add_signed(steps[turn % 8]);
        // Round from where it was come from, to the first ink.
        let from = if is_hole { 0 } else { 4 };
        let first = (1..8).map(|back| (from + 8 - back) % 8);
        let Some(mut turn) = first.into_iter().find(|turn| pixels[beside(start, *turn)] != 0)
        else {
            pixels[start] = SEEN_ON_THE_RIGHT;
            continue;
        };
        let (last, mut at) = (beside(start, turn), start);
        let mut before = turn ^ 4;
        let mut outline = Vec::new();
        loop {
            let end = turn;
            while pixels[beside(at, turn + 1)] == 0 {
                turn += 1;
            }
            turn = (turn + 1) % 8;
            // Whether the pixel to the right was passed, and is empty.
            if turn.wrapping_sub(1) < end {
                pixels[at] = SEEN_ON_THE_RIGHT;
            } else if pixels[at] == 1 {
                pixels[at] = SEEN;
            }
            if turn != before {
                outline.push(point(at));
                before = turn;
            }
            let next = beside(at, turn);
            if next == start && at == last {
                break;
            }
            (at, turn) = (next, (turn + 4) % 8);
        }
        let (left, right) = ends(outline.iter().map(|point| point.x));
        let (top, bottom) = ends(outline.iter().map(|point| point.y));
        if (right - left) * (bottom - top) >= smallest {
            outlines.push(outline);
        }
    }
    outlines
}

/// The closed line with fewer points that stays within `reach` of this one.
/// <https://en.wikipedia.org/wiki/Ramer-Douglas-Peucker_algorithm>, in the way
/// OpenCV chooses where to begin and what to drop in the end.
pub fn simplified(line: &[Point], reach: f64) -> Vec<Point> {
    let count = line.len();
    let reach = reach * reach;
    let (mut start, mut far, mut farthest) = (0, 0, 0.0);
    for _ in 0..3 {
        start = (start + far) % count;
        farthest = 0.0;
        for step in 1..count {
            let way = line[start].to(line[(start + step) % count]);
            if way.dot(way) > farthest {
                (farthest, far) = (way.dot(way), step);
            }
        }
    }
    if farthest <= reach {
        return vec![line[start]];
    }
    let far = (start + far) % count;
    let (mut left, mut kept) = (vec![(far, start), (start, far)], Vec::new());
    while let Some((from, to)) = left.pop() {
        let chord = line[from].to(line[to]);
        let (mut widest, mut split) = (0.0, from);
        let mut at = (from + 1) % count;
        while at != to {
            let aside = chord.cross(line[from].to(line[at])).abs();
            if aside > widest {
                (widest, split) = (aside, at);
            }
            at = (at + 1) % count;
        }
        if widest * widest <= reach * chord.dot(chord) {
            kept.push(line[from]);
        } else {
            left.extend([(split, to), (from, split)]);
        }
    }
    without_flat_corners(kept, reach)
}

/// Drops the corners that hardly turn.
fn without_flat_corners(mut line: Vec<Point>, reach: f64) -> Vec<Point> {
    let count = line.len();
    let mut left = count;
    let mut read = count - 1;
    let mut next = |line: &[Point]| {
        let point = line[read];
        read = (read + 1) % count;
        point
    };
    let mut start = next(&line);
    let mut write = 0;
    let mut point = next(&line);
    let mut step = 0;
    while step < count && left > 2 {
        let end = next(&line);
        let chord = start.to(end);
        let aside = start.to(point).cross(chord);
        let is_flat = aside * aside <= 0.5 * reach * chord.dot(chord)
            && chord.x != 0.0
            && chord.y != 0.0
            && start.to(point).dot(point.to(end)) >= 0.0;
        if is_flat {
            left -= 1;
            start = end;
            point = next(&line);
            step += 1;
        } else {
            start = point;
            point = end;
        }
        line[write] = start;
        write = (write + 1) % count;
        step += 1;
    }
    line.truncate(left);
    line
}

/// The four sides an outline comes down to, or the smallest rectangle around
/// one that has more or fewer.
pub fn four_sides(outline: &[Point]) -> Option<[Point; 4]> {
    if outline.len() < 4 {
        return None;
    }
    let next = outline.iter().cycle().skip(1);
    let around: f64 = outline.iter().zip(next).map(|(a, b)| a.distance(*b)).sum();
    let simple = simplified(outline, 0.02 * around);
    simple.try_into().ok().or_else(|| Some(tightest(outline)?.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn outlines_go_round_the_ink_and_round_its_holes() {
        let mut ink = Plane { height: 7, width: 8, data: vec![0; 56] };
        for y in 1..6 {
            for x in 1..7 {
                ink.data[y * 8 + x] = u8::from(!(2..4).contains(&y) || !(3..5).contains(&x));
            }
        }
        ink.data[6 * 8 + 7] = 0;
        let found = outlines(&ink, 0.0);
        assert_eq!(found.len(), 2);
        let outside = [point(1.0, 1.0), point(1.0, 5.0), point(6.0, 5.0), point(6.0, 1.0)];
        assert_eq!(found[0], outside);
        let hole = [(2, 2), (2, 3), (3, 4), (4, 4), (5, 3), (5, 2), (4, 1), (3, 1)];
        let mut around = found[1].clone();
        around.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut hole = hole.map(|(x, y)| point(f64::from(x), f64::from(y))).to_vec();
        hole.sort_by(|a, b| a.x.total_cmp(&b.x));
        assert_eq!(around.len(), hole.len());
        assert!(hole.iter().all(|point| around.contains(point)), "{around:?}");
        assert_eq!(outlines(&ink, 10.0).len(), 1, "the hole is too small");
    }

    #[test]
    fn a_wavy_square_comes_down_to_its_corners() {
        let mut line = Vec::new();
        for (from, to) in
            [((0, 0), (0, 100)), ((0, 100), (100, 100)), ((100, 100), (100, 0)), ((100, 0), (0, 0))]
        {
            for step in 0..10 {
                let along = |a: i32, b: i32| f64::from(a + (b - a) * step / 10);
                let wave = if step % 2 == 0 { 0.0 } else { 1.0 };
                line.push(point(along(from.0, to.0) + wave, along(from.1, to.1)));
            }
        }
        let corners = Quad::sorted(four_sides(&line).unwrap());
        assert!((corners.area() - 10_000.0).abs() < 300.0, "{corners:?}");
        assert!(corners.elongation() < 1.03);
    }

    #[test]
    fn corners_are_put_in_order_even_on_a_tip() {
        let tip = [point(100.0, 200.0), point(0.0, 100.0), point(200.0, 100.0), point(100.0, 0.0)];
        let quad = Quad::sorted(tip);
        assert_eq!(quad.0[0], point(100.0, 0.0));
        assert_eq!(quad.area(), 20_000.0);
        assert!((quad.elongation() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_square_is_spread_over_any_four_corners() {
        let quad = Quad([point(10.0, 5.0), point(90.0, 15.0), point(80.0, 70.0), point(0.0, 60.0)]);
        let spread = quad.spread();
        // And what was spread is found again, also outside of it.
        for (across, down) in [(0.0, 0.0), (0.25, 0.75), (1.0, 1.0), (1.1, -0.1)] {
            let back = spread.back(spread.at(across, down)).unwrap();
            assert!(back.distance(point(across, down)) < 1e-9, "{back:?}");
        }
        let line = Quad([0.0, 1.0, 2.0, 3.0].map(|at| point(at, at)));
        assert_eq!(line.spread().back(point(1.0, 1.0)), None);
        for (place, (across, down)) in
            [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].into_iter().enumerate()
        {
            assert!(spread.at(across, down).distance(quad.0[place]) < 1e-9);
        }
        let frame = Frame { left: 0.0, top: 0.0, width: 10.0, height: 10.0 };
        assert_eq!(frame.overlap(&Frame { left: 5.0, ..frame }), 50.0 / 150.0);
        assert_eq!(frame.corners().frame(), frame);
    }
}
