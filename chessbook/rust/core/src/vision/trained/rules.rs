//! The likeliest position that the rules of chess allow.
//!
//! Each square is read by itself, and nothing keeps such a reading from having
//! two white kings. But the network says how likely every piece is, not only
//! the likeliest: so the fewest and cheapest changes are looked for that leave
//! no rule broken. Whose turn it is is not known, and so check is no matter.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet};

use super::network::Likely;

/// What stands on each square, by its place in the classes of the network.
pub type Position = [u8; 64];

const EMPTY: u8 = 0;
/// Pawn, knight, bishop, rook, queen and king, White's and then Black's.
const SIDES: [[u8; 6]; 2] = [[1, 2, 3, 4, 5, 6], [7, 8, 9, 10, 11, 12]];

/// How many squares may be changed. A position that takes more was not read,
/// and one made up in its place would be worse than none.
const MOST_CHANGES: usize = 6;

/// How many positions are looked at. Counted and not timed, for the same
/// picture to be read the same on a busy machine.
const MOST_LOOKED_AT: usize = 600;

/// How many other pieces are tried on a square, besides none at all.
const OTHERS: usize = 4;

/// A king is never put where the network sees less of one than this. A diagram
/// of an idea may have none.
const SEEN_KING: f64 = 0.01;

/// A reading that the rules were applied to.
#[derive(Clone, Debug, PartialEq)]
pub struct Settled {
    pub position: Position,
    /// The squares changed to get there.
    pub changed: Vec<usize>,
    /// Whether no rule is broken any more.
    pub is_legal: bool,
    /// Whether all that is wrong is a king that is not seen anywhere.
    pub lacks_only_a_king: bool,
}

/// A broken rule: the squares of which one has to change, and to what if that
/// is known.
struct Broken {
    squares: Vec<usize>,
    wanted: Option<u8>,
}

/// A position still to be looked at, the cheapest and then the oldest first.
struct Waiting {
    cost: f64,
    age: usize,
    position: Position,
}

impl Ord for Waiting {
    fn cmp(&self, other: &Waiting) -> Ordering {
        other.cost.total_cmp(&self.cost).then(other.age.cmp(&self.age))
    }
}

impl PartialOrd for Waiting {
    fn partial_cmp(&self, other: &Waiting) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Waiting {
    fn eq(&self, other: &Waiting) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Waiting {}

/// The likeliest piece on a square.
pub fn likeliest(likely: &Likely) -> u8 {
    let best =
        (1..likely.len()).fold(0, |best, it| if likely[it] > likely[best] { it } else { best });
    best as u8
}

pub fn settle(likely: &[Likely; 64]) -> Settled {
    let read: Position = std::array::from_fn(|square| likeliest(&likely[square]));
    let worth = |square: usize, piece: u8| likely[square][usize::from(piece)].max(1e-12).ln();
    let mut waiting = BinaryHeap::from([Waiting { cost: 0.0, age: 0, position: read }]);
    let mut seen = HashSet::from([read]);
    let mut best = (usize::MAX, f64::INFINITY, read);
    for _ in 0..MOST_LOOKED_AT {
        let Some(Waiting { cost, position, .. }) = waiting.pop() else { break };
        let broken = broken(&position, likely);
        if (broken.len(), cost) < (best.0, best.1) {
            best = (broken.len(), cost, position);
        }
        // What no change can mend is left, and this is the cheapest way there.
        let Some(rule) = broken
            .iter()
            .filter(|rule| !rule.squares.is_empty())
            .min_by_key(|rule| rule.squares.len())
        else {
            best.2 = position;
            break;
        };
        let changes = (0..64).filter(|square| position[*square] != read[*square]).count();
        if changes >= MOST_CHANGES {
            continue;
        }
        for &square in &rule.squares {
            let here = position[square];
            let others = match rule.wanted {
                Some(wanted) => vec![wanted],
                None => others(&likely[square], here),
            };
            for piece in others {
                let mut changed = position;
                changed[square] = piece;
                if piece == here || is_unseen_king(&likely[square], piece) || !seen.insert(changed)
                {
                    continue;
                }
                let cost = cost + worth(square, here) - worth(square, piece);
                waiting.push(Waiting { cost, age: seen.len(), position: changed });
            }
        }
    }
    let position = best.2;
    let broken = broken(&position, likely);
    Settled {
        position,
        changed: (0..64).filter(|square| position[*square] != read[*square]).collect(),
        is_legal: broken.is_empty(),
        lacks_only_a_king: !broken.is_empty() && broken.iter().all(|rule| rule.wanted.is_some()),
    }
}

fn is_unseen_king(likely: &Likely, piece: u8) -> bool {
    SIDES.iter().any(|side| side[5] == piece) && likely[usize::from(piece)] < SEEN_KING
}

/// What else may stand on a square, the likeliest first. That it is empty is
/// always tried: a speck is no piece, however much it looks like one.
fn others(likely: &Likely, here: u8) -> Vec<u8> {
    let mut others: Vec<u8> = (0..likely.len() as u8).filter(|piece| *piece != here).collect();
    let share = |piece: &u8| likely[usize::from(*piece)];
    others.sort_by(|a, b| share(b).total_cmp(&share(a)).then(b.cmp(a)));
    let is_left_out = others[OTHERS..].contains(&EMPTY);
    others.truncate(OTHERS);
    others.extend(is_left_out.then_some(EMPTY));
    others
}

fn broken(position: &Position, likely: &[Likely; 64]) -> Vec<Broken> {
    let held = |wanted: &dyn Fn(u8) -> bool| -> Vec<usize> {
        (0..64).filter(|square| wanted(position[*square])).collect()
    };
    let mut broken = Vec::new();
    let mut add = |squares: Vec<usize>, wanted: Option<u8>| broken.push(Broken { squares, wanted });
    let kings = SIDES.map(|[.., king]| held(&|piece| piece == king));
    for (kings, [.., king]) in kings.iter().zip(SIDES) {
        match kings.len() {
            0 => {
                let seen = (0..64).filter(|square| !is_unseen_king(&likely[*square], king));
                add(seen.collect(), Some(king));
            }
            1 => {}
            _ => add(kings.clone(), None),
        }
    }
    let pawns = SIDES.map(|[pawn, ..]| held(&|piece| piece == pawn));
    let mut at_the_ends: Vec<usize> = pawns.concat();
    at_the_ends.retain(|square| matches!(square / 8, 0 | 7));
    if !at_the_ends.is_empty() {
        at_the_ends.sort_unstable();
        add(at_the_ends, None);
    }
    for pawns in pawns.iter().filter(|pawns| pawns.len() > 8) {
        add(pawns.clone(), None);
    }
    for (side, pawns) in SIDES.iter().zip(&pawns) {
        let men = held(&|piece| side.contains(&piece));
        // Each piece beyond those there are at first was a pawn.
        if men.len() > 16 || pawns.len() + promoted(position, side) > 8 {
            add(men, None);
        }
    }
    let [white, black] = kings;
    let touches = |a: usize, b: usize| (a / 8).abs_diff(b / 8) <= 1 && (a % 8).abs_diff(b % 8) <= 1;
    let mut touching: Vec<usize> = Vec::new();
    for &a in &white {
        touching.extend(black.iter().filter(|b| touches(a, **b)).flat_map(|b| [a, *b]));
    }
    if !touching.is_empty() {
        touching.sort_unstable();
        touching.dedup();
        add(touching, None);
    }
    broken
}

/// How many pieces of a side can only have been pawns. Of its bishops, each
/// beyond the first on squares of one colour is one.
fn promoted(position: &Position, [_, knight, bishop, rook, queen, _]: &[u8; 6]) -> usize {
    let count = |piece: u8| position.iter().filter(|it| **it == piece).count();
    let bishops = (0..64).filter(|square| position[*square] == *bishop);
    let (light, dark): (Vec<usize>, Vec<usize>) =
        bishops.partition(|square| (square / 8 + square % 8) % 2 == 0);
    [(count(*knight), 2), (light.len(), 1), (dark.len(), 1), (count(*rook), 2), (count(*queen), 1)]
        .into_iter()
        .map(|(count, first): (usize, usize)| count.saturating_sub(first))
        .sum()
}

/// How much higher Black's pawns stand than White's, in ranks. `None` unless
/// both have some.
pub fn pawns_apart(position: &Position) -> Option<f64> {
    let height = |pawn: u8| {
        let ranks = (0..64).filter(|square| position[*square] == pawn).map(|square| 7 - square / 8);
        let ranks: Vec<usize> = ranks.collect();
        (!ranks.is_empty()).then(|| ranks.iter().sum::<usize>() as f64 / ranks.len() as f64)
    };
    Some(height(SIDES[1][0])? - height(SIDES[0][0])?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vision::templates::{CLASSES, class_of};

    /// Each square surely as in the placement.
    fn sure(placement: &str) -> [Likely; 64] {
        let squares = placement.split('/').flat_map(str::chars).flat_map(|letter| {
            let run = letter.to_digit(10).map_or(1, |run| run as usize);
            std::iter::repeat_n((!letter.is_ascii_digit()).then_some(letter), run)
        });
        let mut likely = [[0.001; 13]; 64];
        for (likely, piece) in likely.iter_mut().zip(squares) {
            likely[class_of(piece).unwrap()] = 0.988;
        }
        likely
    }

    fn doubt(likely: &mut [Likely; 64], square: usize, shares: &[(char, f64)]) {
        likely[square] = [0.0; 13];
        for (piece, share) in shares {
            likely[square][class_of(Some(*piece)).unwrap()] = *share;
        }
    }

    fn piece(settled: &Settled, square: usize) -> Option<char> {
        CLASSES[usize::from(settled.position[square])]
    }

    #[test]
    fn a_legal_reading_is_left_alone() {
        let settled = settle(&sure("r1bq1rk1/pp2ppbp/3p1np1/8/3NP3/2N1BP2/PPPQ2PP/R3KB1R"));
        assert!(settled.is_legal && settled.changed.is_empty() && !settled.lacks_only_a_king);
        let apart = pawns_apart(&settled.position).unwrap();
        assert!((2.0..5.0).contains(&apart), "{apart}");
    }

    #[test]
    fn a_king_taken_for_a_queen_is_found_again() {
        let mut likely = sure("4k3/8/8/8/8/8/8/3QQ3");
        doubt(&mut likely, 59, &[('Q', 0.7), ('K', 0.2), ('B', 0.1)]);
        doubt(&mut likely, 60, &[('Q', 0.5), ('K', 0.45), ('B', 0.05)]);
        let settled = settle(&likely);
        assert_eq!((piece(&settled, 59), piece(&settled, 60)), (Some('Q'), Some('K')));
        assert_eq!(settled.changed, [60]);
        assert!(settled.is_legal);
    }

    #[test]
    fn a_king_nobody_sees_is_not_made_up() {
        let mut likely = sure("4k3/8/8/8/8/8/8/8");
        likely.iter_mut().for_each(|likely| likely[class_of(Some('K')).unwrap()] = 0.0);
        let settled = settle(&likely);
        assert!(!settled.is_legal && settled.lacks_only_a_king && settled.changed.is_empty());
    }

    #[test]
    fn every_rule_is_mended_where_it_costs_least() {
        // A pawn on the last rank, a ninth one, kings side by side, and a third
        // bishop on light squares beside eight pawns.
        for (placement, square, other) in [
            ("P3k3/8/8/8/8/8/8/4K3", 0, 'B'),
            ("4k3/8/8/P7/8/8/PPPPPPPP/4K3", 24, 'N'),
            ("4k3/8/8/8/8/8/3k4/4K3", 51, 'r'),
            ("4k3/8/8/8/8/B7/PPPPPPPP/2B1K3", 40, 'n'),
        ] {
            let mut likely = sure(placement);
            let read = likeliest(&likely[square]);
            doubt(&mut likely, square, &[(CLASSES[usize::from(read)].unwrap(), 0.6), (other, 0.4)]);
            let settled = settle(&likely);
            assert!(settled.is_legal, "{placement}");
            assert_eq!(
                (settled.changed.as_slice(), piece(&settled, square)),
                (&[square][..], Some(other))
            );
        }
    }

    #[test]
    fn what_is_beyond_mending_is_said_to_be() {
        let settled = settle(&sure("KKKKKKKK/KKKKKKKK/8/8/8/8/8/4k3"));
        assert!(!settled.is_legal && !settled.lacks_only_a_king);
        assert!(settled.changed.len() <= MOST_CHANGES);
    }
}
