//! How alike two texts are, as Python's `difflib.SequenceMatcher` measures it.

use std::collections::HashMap;

/// Whether both texts are at least `limit` alike.
///
/// Counting characters gives a cheap upper bound; the real comparison is
/// quadratic and runs only when the bound lets it through.
pub fn alike(a: &str, b: &str, limit: f64) -> bool {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let ratio = |matches: usize| match a.len() + b.len() {
        0 => 1.0,
        total => 2.0 * matches as f64 / total as f64,
    };
    ratio(shared_characters(&a, &b)) >= limit && ratio(matching_characters(&a, &b)) >= limit
}

fn shared_characters(a: &[char], b: &[char]) -> usize {
    let mut available: HashMap<char, usize> = HashMap::new();
    for &c in b {
        *available.entry(c).or_default() += 1;
    }
    a.iter()
        .filter(|c| match available.get_mut(c) {
            Some(left) if *left > 0 => {
                *left -= 1;
                true
            }
            _ => false,
        })
        .count()
}

/// Characters in the blocks found by taking the longest match, then the
/// longest on each side of it, and so on.
fn matching_characters(a: &[char], b: &[char]) -> usize {
    let mut positions: HashMap<char, Vec<usize>> = HashMap::new();
    for (index, &c) in b.iter().enumerate() {
        positions.entry(c).or_default().push(index);
    }
    // In a long text, difflib does not start a match on a common character.
    if b.len() >= 200 {
        positions.retain(|_, found| found.len() <= b.len() / 100 + 1);
    }
    let mut matches = 0;
    let mut queue = vec![(0, a.len(), 0, b.len())];
    while let Some((a_low, a_high, b_low, b_high)) = queue.pop() {
        let (mut i, mut j, mut size) =
            longest_match(&a[a_low..a_high], a_low, &positions, b_low, b_high);
        // The match grows over the common characters it did not start on.
        while i > a_low && j > b_low && a[i - 1] == b[j - 1] {
            (i, j, size) = (i - 1, j - 1, size + 1);
        }
        while i + size < a_high && j + size < b_high && a[i + size] == b[j + size] {
            size += 1;
        }
        if size > 0 {
            matches += size;
            if a_low < i && b_low < j {
                queue.push((a_low, i, b_low, j));
            }
            if i + size < a_high && j + size < b_high {
                queue.push((i + size, a_high, j + size, b_high));
            }
        }
    }
    matches
}

/// The first of the longest common runs: `(start in a, start in b, length)`.
fn longest_match(
    a: &[char],
    a_low: usize,
    positions: &HashMap<char, Vec<usize>>,
    b_low: usize,
    b_high: usize,
) -> (usize, usize, usize) {
    let mut best = (a_low, b_low, 0);
    // Length of the run ending at each position of b, for the previous row.
    let mut lengths: HashMap<usize, usize> = HashMap::new();
    for (i, c) in a.iter().enumerate() {
        let mut row = HashMap::new();
        for &j in positions.get(c).into_iter().flatten() {
            if j < b_low {
                continue;
            }
            if j >= b_high {
                break;
            }
            let length =
                1 + j.checked_sub(1).and_then(|j| lengths.get(&j)).copied().unwrap_or_default();
            row.insert(j, length);
            if length > best.2 {
                best = (a_low + i + 1 - length, j + 1 - length, length);
            }
        }
        lengths = row;
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_are_counted_as_difflib_counts_them() {
        let count = |a: &str, b: &str| {
            matching_characters(&Vec::from_iter(a.chars()), &Vec::from_iter(b.chars()))
        };
        assert_eq!(count("abxcd", "abcd"), 4);
        assert_eq!(count("private Thread", "private volatile Thread"), 14);
        assert!(alike("", "", 1.0) && !alike("a", "b", 0.1));
    }
}
