//! The network that names what stands on a square: three rounds of 3x3
//! convolution, each halved by its maxima, and two full layers.
//!
//! It is ChessVisionOFF's `cnn-gray-64-linear`, which its author trained on
//! diagrams cut out of printed books. The arithmetic is plain: one thread and
//! no library, as a board is sixty-four small pictures and a book is read one
//! picture a thread.

use std::sync::OnceLock;

use crate::vision::templates::CLASSES;

/// Side of the picture of a square.
pub const SIDE: usize = 64;

/// How likely each of [`CLASSES`] is, for one square.
pub type Likely = [f64; CLASSES.len()];

/// The planes that go into the first round and come out of each.
const PLANES: [usize; 4] = [1, 32, 64, 128];

/// What goes into the full layers and comes out of each.
const FULL: [usize; 3] = [PLANES[3] * (SIDE / 8).pow(2), 256, CLASSES.len()];

/// How many numbers there are: of each round nine by output and input, of each
/// full layer one, and one more by output.
const COUNT: usize = (PLANES[0] * 9 + 1) * PLANES[1]
    + (PLANES[1] * 9 + 1) * PLANES[2]
    + (PLANES[2] * 9 + 1) * PLANES[3]
    + (FULL[0] + 1) * FULL[1]
    + (FULL[1] + 1) * FULL[2];

/// The numbers and nothing else, sixteen bits each, in the order they are taken
/// in below. `chessbook/tools/pack_network.py` makes the file.
static NUMBERS: &[u8; 2 * COUNT] = include_bytes!("network.f16");

pub struct Network {
    convolutions: [Convolution; 3],
    hidden: Full,
    last: Full,
}

/// A 3x3 convolution with its normalisation worked in.
struct Convolution {
    inputs: usize,
    /// Nine weights for each output and input.
    weights: Vec<[f32; 9]>,
    biases: Vec<f32>,
}

/// A full layer, its weights by input, so that an input of zero costs nothing.
struct Full {
    weights: Vec<f32>,
    biases: Vec<f32>,
}

impl Network {
    /// The one the program brings, unpacked when it is first needed.
    pub fn built_in() -> &'static Network {
        static NETWORK: OnceLock<Network> = OnceLock::new();
        NETWORK.get_or_init(|| {
            let mut numbers =
                NUMBERS.as_chunks().0.iter().map(|bytes| half(u16::from_le_bytes(*bytes)));
            let mut take = |count: usize| numbers.by_ref().take(count).collect::<Vec<f32>>();
            let convolutions = std::array::from_fn(|round| {
                let (inputs, outputs) = (PLANES[round], PLANES[round + 1]);
                let weights = take(outputs * inputs * 9).as_chunks().0.to_vec();
                Convolution { inputs, weights, biases: take(outputs) }
            });
            let [hidden, last] = std::array::from_fn(|layer| {
                let (inputs, outputs) = (FULL[layer], FULL[layer + 1]);
                Full { weights: take(inputs * outputs), biases: take(outputs) }
            });
            Network { convolutions, hidden, last }
        })
    }

    /// What stands on a square, from its picture, where white is 1.
    pub fn name(&self, picture: &[f32]) -> Likely {
        debug_assert_eq!(picture.len(), SIDE * SIDE);
        let (mut planes, mut side) = (picture.to_vec(), SIDE);
        for convolution in &self.convolutions {
            planes = halved(&convolution.apply(&planes, side), side);
            side /= 2;
        }
        let mut hidden = self.hidden.apply(&planes);
        hidden.iter_mut().for_each(|value| *value = value.max(0.0));
        likely(&self.last.apply(&hidden))
    }
}

/// Turns scores into shares of one.
fn likely(scores: &[f32]) -> Likely {
    let highest = scores.iter().copied().fold(f32::MIN, f32::max);
    let shares: Likely = std::array::from_fn(|class| f64::from(scores[class] - highest).exp());
    let total: f64 = shares.iter().sum();
    shares.map(|share| share / total)
}

/// A number of sixteen bits: a sign, five bits of exponent, ten of fraction.
fn half(bits: u16) -> f32 {
    let sign = if bits >> 15 == 1 { -1.0 } else { 1.0 };
    let (exponent, fraction) = (i32::from(bits >> 10 & 31), f32::from(bits & 1023) / 1024.0);
    sign * match exponent {
        0 => fraction * 2_f32.powi(-14),
        31 => f32::INFINITY,
        _ => (1.0 + fraction) * 2_f32.powi(exponent - 15),
    }
}

impl Convolution {
    /// The planes it makes of `planes`, square ones one after another. What is
    /// below zero is cut off.
    fn apply(&self, planes: &[f32], side: usize) -> Vec<f32> {
        let (area, wide) = (side * side, side + 2);
        // A rim of zeros, so that every pixel has its eight neighbours.
        let mut rimmed = vec![0.0; self.inputs * wide * wide];
        for (plane, rimmed) in planes.chunks_exact(area).zip(rimmed.chunks_exact_mut(wide * wide)) {
            for (row, line) in plane.chunks_exact(side).enumerate() {
                let start = (row + 1) * wide + 1;
                rimmed[start..start + side].copy_from_slice(line);
            }
        }
        let mut out = Vec::with_capacity(self.biases.len() * area);
        for (kernels, bias) in self.weights.chunks_exact(self.inputs).zip(&self.biases) {
            let start = out.len();
            out.resize(start + area, *bias);
            let sums = &mut out[start..];
            let pairs = kernels.iter().zip(rimmed.chunks_exact(wide * wide));
            for (kernel, plane) in pairs.filter(|(kernel, _)| **kernel != [0.0; 9]) {
                for (row, sums) in sums.chunks_exact_mut(side).enumerate() {
                    let line = |down: usize| &plane[(row + down) * wide..][..wide];
                    add(sums, kernel, [line(0), line(1), line(2)]);
                }
            }
            sums.iter_mut().for_each(|sum| *sum = sum.max(0.0));
        }
        out
    }
}

/// Adds to a row what a kernel makes of the three rows around it. In blocks, as
/// the machine then adds up several pixels at once; and on its own, as it does
/// not when this is worked into the loops around it.
#[inline(never)]
fn add(sums: &mut [f32], kernel: &[f32; 9], lines: [&[f32]; 3]) {
    const BLOCK: usize = 8;
    for (place, sums) in sums.as_chunks_mut::<BLOCK>().0.iter_mut().enumerate() {
        let mut totals = *sums;
        for (line, weights) in lines.iter().zip(kernel.as_chunks::<3>().0) {
            let levels = &line[place * BLOCK..][..BLOCK + 2];
            for (x, total) in totals.iter_mut().enumerate() {
                *total += weights[0] * levels[x]
                    + weights[1] * levels[x + 1]
                    + weights[2] * levels[x + 2];
            }
        }
        *sums = totals;
    }
}

/// The largest of every four pixels.
fn halved(planes: &[f32], side: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(planes.len() / 4);
    for rows in planes.chunks_exact(2 * side) {
        let (upper, lower) = rows.split_at(side);
        let pairs = upper.as_chunks::<2>().0.iter().zip(lower.as_chunks::<2>().0);
        out.extend(pairs.map(|([a, b], [c, d])| a.max(*b).max(c.max(*d))));
    }
    out
}

impl Full {
    fn apply(&self, inputs: &[f32]) -> Vec<f32> {
        let mut sums = self.biases.clone();
        for (input, weights) in inputs.iter().zip(self.weights.chunks_exact(sums.len())) {
            if *input != 0.0 {
                for (sum, weight) in sums.iter_mut().zip(weights) {
                    *sum += input * weight;
                }
            }
        }
        sums
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vision::classic::square;

    #[test]
    fn a_convolution_weighs_the_neighbours_and_cuts_off_below_zero() {
        let kernel = [0.0, 1.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, -1.0];
        let convolution = Convolution { inputs: 1, weights: vec![kernel], biases: vec![-1.0] };
        // The pixel above, twice itself, less the one below to the right.
        let planes: Vec<f32> = (0..64).map(|pixel| (pixel % 10) as f32).collect();
        let made = convolution.apply(&planes, 8);
        assert_eq!((made[0], made[9], made[63]), (0.0, 18.0 + 1.0 - 8.0 - 1.0, 6.0 + 5.0 - 1.0));
        assert_eq!(made[2], 4.0 - 1.0 - 1.0);
        assert_eq!(halved(&[1.0, 2.0, 3.0, 4.0], 2), [4.0]);
    }

    #[test]
    fn a_full_layer_is_read_by_input() {
        let full = Full { weights: vec![1.0, 4.0, 2.0, 5.0, 3.0, 6.0], biases: vec![0.5, 0.0] };
        assert_eq!(full.apply(&[1.0, 0.0, 2.0]), [7.5, 16.0]);
    }

    #[test]
    fn numbers_of_sixteen_bits_are_read() {
        for (bits, number) in [(0x3C00, 1.0), (0xC100, -2.5), (0x0001, 2_f32.powi(-24)), (0, 0.0)] {
            assert_eq!(half(bits), number);
        }
        assert!(half(0x7C00).is_infinite());
        assert!(NUMBERS.as_chunks().0.iter().all(|it| half(u16::from_le_bytes(*it)).is_finite()));
    }

    #[test]
    fn shares_add_up_to_one_however_large_the_scores() {
        let mut scores = [0.0_f32; 13];
        (scores[2], scores[5]) = (900.0, 900.0);
        let shares = likely(&scores);
        assert!((shares[2] - 0.5).abs() < 1e-9 && shares[0] < 1e-9);
        assert!((shares.iter().sum::<f64>() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn every_piece_is_known_on_either_shade() {
        for (class, piece) in CLASSES.into_iter().enumerate() {
            for is_light in [true, false] {
                let picture: Vec<f32> = square(piece, is_light)
                    .into_iter()
                    .map(|level| f32::from(level) / 255.0)
                    .collect();
                let likely = Network::built_in().name(&picture);
                assert!(likely[class] > 0.99, "{piece:?} on light {is_light}: {likely:?}");
            }
        }
    }
}
