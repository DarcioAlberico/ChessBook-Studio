//! What is different between two texts, line by line and inside each line.

use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;

/// How much there may be to compare one by one, before what is different is
/// taken to be so as a whole.
const MOST: usize = 4_000_000;

/// How many lines may be paired by how alike they are.
const PAIRED: usize = 60;

/// Two lines beside each other, or one that has none.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub old: Option<Line>,
    pub new: Option<Line>,
    pub is_same: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Counted from one.
    pub number: usize,
    pub text: String,
    /// What the other does not have.
    pub marks: Vec<Range<usize>>,
}

/// A stretch of one and the one of the other in its place, both the same or
/// not.
type Step = (Range<usize>, Range<usize>, bool);

/// The steps from one list to another.
fn steps<T: Eq + Hash>(old: &[T], new: &[T]) -> Vec<Step> {
    let mut found = Vec::new();
    walk(old, new, 0..old.len(), 0..new.len(), &mut found);
    let mut steps: Vec<Step> = Vec::new();
    for (one, other, is_same) in found {
        if one.is_empty() && other.is_empty() {
            continue;
        }
        match steps.last_mut().filter(|last| last.2 == is_same) {
            Some(last) => (last.0.end, last.1.end) = (one.end, other.end),
            None => steps.push((one, other, is_same)),
        }
    }
    steps
}

fn walk<T: Eq + Hash>(
    old: &[T],
    new: &[T],
    mut one: Range<usize>,
    mut other: Range<usize>,
    found: &mut Vec<Step>,
) {
    let start = (one.start, other.start);
    while !one.is_empty() && !other.is_empty() && old[one.start] == new[other.start] {
        (one.start, other.start) = (one.start + 1, other.start + 1);
    }
    found.push((start.0..one.start, start.1..other.start, true));
    let end = (one.end, other.end);
    while !one.is_empty() && !other.is_empty() && old[one.end - 1] == new[other.end - 1] {
        (one.end, other.end) = (one.end - 1, other.end - 1);
    }
    if one.is_empty() || other.is_empty() {
        found.push((one.clone(), other.clone(), false));
    } else {
        let anchors = anchors(old, new, &one, &other);
        if anchors.is_empty() {
            compare(old, new, one.clone(), other.clone(), found);
        } else {
            let (mut left, mut right) = (one.start, other.start);
            for (at, there) in anchors {
                walk(old, new, left..at, right..there, found);
                found.push((at..at + 1, there..there + 1, true));
                (left, right) = (at + 1, there + 1);
            }
            walk(old, new, left..one.end, right..other.end, found);
        }
    }
    found.push((one.end..end.0, other.end..end.1, true));
}

/// What there is only once in each, as much of it as comes in the same order.
fn anchors<T: Eq + Hash>(
    old: &[T],
    new: &[T],
    one: &Range<usize>,
    other: &Range<usize>,
) -> Vec<(usize, usize)> {
    let mut places: HashMap<&T, [Option<(usize, bool)>; 2]> = HashMap::new();
    for (side, list, range) in [(0, old, one), (1, new, other)] {
        for at in range.clone() {
            let place = &mut places.entry(&list[at]).or_default()[side];
            *place = Some((at, place.is_none()));
        }
    }
    let mut pairs: Vec<(usize, usize)> = places
        .into_values()
        .filter_map(|sides| match sides {
            [Some((one, true)), Some((other, true))] => Some((one, other)),
            _ => None,
        })
        .collect();
    pairs.sort_unstable();
    // The longest run of them that goes up: the last of each length, and the
    // one before each.
    let mut ends: Vec<usize> = Vec::new();
    let mut before = vec![None; pairs.len()];
    for (at, (_, place)) in pairs.iter().enumerate() {
        let length = ends.partition_point(|end| pairs[*end].1 < *place);
        before[at] = length.checked_sub(1).map(|length| ends[length]);
        ends.truncate(length.max(ends.len().min(length + 1)));
        if length < ends.len() {
            ends[length] = at;
        } else {
            ends.push(at);
        }
    }
    let mut run: Vec<_> =
        std::iter::successors(ends.last().copied(), |at| before[*at]).map(|at| pairs[at]).collect();
    run.reverse();
    run
}

/// Each with each.
fn compare<T: Eq>(
    old: &[T],
    new: &[T],
    one: Range<usize>,
    other: Range<usize>,
    found: &mut Vec<Step>,
) {
    let width = other.len() + 1;
    if one.len().saturating_mul(width) > MOST {
        found.push((one, other, false));
        return;
    }
    // How much is the same from each place on.
    let mut same = vec![0_u32; (one.len() + 1) * width];
    for row in (0..one.len()).rev() {
        for column in (0..other.len()).rev() {
            same[row * width + column] = if old[one.start + row] == new[other.start + column] {
                same[(row + 1) * width + column + 1] + 1
            } else {
                same[(row + 1) * width + column].max(same[row * width + column + 1])
            };
        }
    }
    let (mut row, mut column) = (0, 0);
    while row < one.len() || column < other.len() {
        let (at, there) = (one.start + row, other.start + column);
        if row < one.len() && column < other.len() && old[at] == new[there] {
            found.push((at..at + 1, there..there + 1, true));
            (row, column) = (row + 1, column + 1);
        } else if column == other.len()
            || row < one.len() && same[(row + 1) * width + column] >= same[row * width + column + 1]
        {
            found.push((at..at + 1, there..there, false));
            row += 1;
        } else {
            found.push((at..at, there..there + 1, false));
            column += 1;
        }
    }
}

/// The words of a line, and each sign by itself.
fn pieces(line: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut was_word = false;
    for (at, letter) in line.char_indices() {
        let is_word = letter.is_alphanumeric();
        if at > start && !(is_word && was_word) {
            pieces.push(&line[start..at]);
            start = at;
        }
        was_word = is_word;
    }
    if start < line.len() {
        pieces.push(&line[start..]);
    }
    pieces
}

/// What each of two lines has that the other does not, and how much of them is
/// the same, from 0 to 1.
fn inside(old: &str, new: &str) -> ([Vec<Range<usize>>; 2], f32) {
    let (one, other) = (pieces(old), pieces(new));
    let mut marks = [Vec::new(), Vec::new()];
    let mut at = [0, 0];
    let mut same = 0;
    for (left, right, is_same) in steps(&one, &other) {
        let lengths = [&one[left], &other[right]].map(|ones| ones.iter().map(|it| it.len()).sum());
        for side in 0..2 {
            let length: usize = lengths[side];
            if !is_same && length > 0 {
                marks[side].push(at[side]..at[side] + length);
            }
            at[side] += length;
        }
        if is_same {
            same += lengths[0] * 2;
        }
    }
    let whole = old.len() + new.len();
    (marks, if whole == 0 { 1.0 } else { same as f32 / whole as f32 })
}

/// Which of the lines that went are what became of the ones that came, in their
/// order.
fn partners(old: &[&str], new: &[&str]) -> Vec<(usize, usize)> {
    let likeness = |row: usize, column: usize| {
        let likeness = inside(old[row].trim(), new[column].trim()).1;
        if likeness > 0.5 { likeness } else { 0.0 }
    };
    if old.len() > PAIRED || new.len() > PAIRED {
        let rows = 0..old.len().min(new.len());
        return rows.filter(|row| likeness(*row, *row) > 0.0).map(|row| (row, row)).collect();
    }
    let width = new.len() + 1;
    let alike: Vec<f32> = (0..old.len())
        .flat_map(|row| (0..new.len()).map(move |column| (row, column)))
        .map(|(row, column)| likeness(row, column))
        .collect();
    let mut best = vec![0.0_f32; (old.len() + 1) * width];
    for row in (0..old.len()).rev() {
        for column in (0..new.len()).rev() {
            let own = alike[row * new.len() + column] + best[(row + 1) * width + column + 1];
            let others = best[(row + 1) * width + column].max(best[row * width + column + 1]);
            best[row * width + column] = own.max(others);
        }
    }
    let mut partners = Vec::new();
    let (mut row, mut column) = (0, 0);
    while row < old.len() && column < new.len() {
        let present = best[row * width + column];
        if present <= best[(row + 1) * width + column] {
            row += 1;
        } else if present <= best[row * width + column + 1] {
            column += 1;
        } else {
            partners.push((row, column));
            (row, column) = (row + 1, column + 1);
        }
    }
    partners
}

/// Two texts side by side.
pub fn diff(old: &str, new: &str) -> Vec<Pair> {
    let (one, other): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let line = |lines: &[&str], at: usize, marks| Line {
        number: at + 1,
        text: lines[at].to_string(),
        marks,
    };
    let mut pairs = Vec::new();
    for (left, right, is_same) in steps(&one, &other) {
        if is_same {
            pairs.extend(left.zip(right).map(|(at, there)| Pair {
                old: Some(line(&one, at, Vec::new())),
                new: Some(line(&other, there, Vec::new())),
                is_same: true,
            }));
            continue;
        }
        let gone =
            |at: usize| Pair { old: Some(line(&one, at, Vec::new())), new: None, is_same: false };
        let come =
            |at: usize| Pair { old: None, new: Some(line(&other, at, Vec::new())), is_same: false };
        let partners = partners(&one[left.clone()], &other[right.clone()]);
        let (mut at, mut there) = (left.start, right.start);
        for (row, column) in partners {
            let (row, column) = (left.start + row, right.start + column);
            pairs.extend((at..row).map(gone));
            pairs.extend((there..column).map(come));
            let ([own, others], _) = inside(one[row], other[column]);
            pairs.push(Pair {
                old: Some(line(&one, row, own)),
                new: Some(line(&other, column, others)),
                is_same: false,
            });
            (at, there) = (row + 1, column + 1);
        }
        pairs.extend((at..left.end).map(gone));
        pairs.extend((there..right.end).map(come));
    }
    pairs
}

/// How many lines came and how many went.
pub(crate) fn count(old: &str, new: &str) -> (usize, usize) {
    let (one, other): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let changes = steps(&one, &other).into_iter().filter(|(.., is_same)| !is_same);
    changes.fold((0, 0), |(come, gone), (left, right, _)| (come + right.len(), gone + left.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(old: &str, new: &str) -> Vec<String> {
        let side = |line: &Option<Line>| {
            line.as_ref().map_or("-".to_string(), |line| {
                let mut text = line.text.clone();
                for mark in line.marks.iter().rev() {
                    text.insert(mark.end, ']');
                    text.insert(mark.start, '[');
                }
                format!("{}{text}", line.number)
            })
        };
        let show = |pair: &Pair| {
            let sign = if pair.is_same { "=" } else { "|" };
            format!("{} {sign} {}", side(&pair.old), side(&pair.new))
        };
        diff(old, new).iter().map(show).collect()
    }

    #[test]
    fn the_lines_are_put_beside_the_ones_they_became() {
        assert_eq!(show("a\nb\nc", "a\nb\nc"), ["1a = 1a", "2b = 2b", "3c = 3c"]);
        assert_eq!(show("a\nc", "a\nb\nc"), ["1a = 1a", "- | 2b", "2c = 3c"]);
        assert_eq!(show("", "a"), ["- | 1a"]);
        assert_eq!(show("a", ""), ["1a | -"]);
        assert_eq!(show("", ""), [""; 0]);
        assert_eq!(
            show("<p>o rei preto</p>\nfim", "<h1>x</h1>\n<p>o rei branco</p>\nfim"),
            ["- | 1<h1>x</h1>", "1<p>o rei [preto]</p> | 2<p>o rei [branco]</p>", "2fim = 3fim"]
        );
        // The same line many times over.
        let (old, new) = ("}\na\n}\nb\n}", "}\na\n}\nc\n}\nb\n}");
        assert_eq!(
            show(old, new),
            ["1} = 1}", "2a = 2a", "3} = 3}", "- | 4c", "- | 5}", "4b = 6b", "5} = 7}"]
        );
    }

    #[test]
    fn whatever_the_texts_both_are_there_whole() {
        let mut seed = 7_u32;
        let mut number = |below: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) % below
        };
        for round in 0..300 {
            let mut text = |lines: u32| -> String {
                (0..lines).map(|_| format!("{} é{}\n", number(6), number(2))).collect()
            };
            let (old, new) = (text(round % 23), text(round % 17));
            let pairs = diff(&old, &new);
            let side = |line: fn(&Pair) -> &Option<Line>| -> String {
                pairs
                    .iter()
                    .filter_map(|it| line(it).as_ref())
                    .map(|it| format!("{}\n", it.text))
                    .collect()
            };
            assert_eq!((side(|it| &it.old), side(|it| &it.new)), (old, new));
            for pair in pairs {
                if let (Some(old), Some(new)) = (&pair.old, &pair.new) {
                    assert_eq!(old.text == new.text, pair.is_same);
                    assert!(old.marks.iter().all(|mark| old.text.get(mark.clone()).is_some()));
                }
            }
        }
    }

    #[test]
    fn a_long_text_does_not_take_long() {
        let text = |step: usize| -> String {
            (0..30_000).map(|line| format!("linha {}\n", line / step % 900)).collect()
        };
        assert_eq!(count(&text(1), &text(1)), (0, 0));
        let (come, gone) = count(&text(1), &text(2));
        assert_eq!(come, gone);
        assert!(diff(&text(1), &text(2)).len() >= 30_000);
    }
}
