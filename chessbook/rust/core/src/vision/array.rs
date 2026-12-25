//! Greyscale pictures as arrays of numbers, with numpy's arithmetic.
//!
//! Readings are decided by thresholds and by which of two sums is larger, so
//! sums are added up in numpy's own order: the last digit then agrees with the
//! figures the thresholds were measured against.

/// A greyscale picture, or a crop of one, row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct Grey {
    pub height: usize,
    pub width: usize,
    pub data: Vec<f64>,
}

/// Part of a picture, without a copy.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub height: usize,
    pub width: usize,
    stride: usize,
    data: &'a [f64],
}

impl Grey {
    pub fn new(height: usize, width: usize, data: Vec<f64>) -> Grey {
        debug_assert_eq!(height * width, data.len());
        Grey { height, width, data }
    }

    pub fn from_bytes(height: usize, width: usize, data: &[u8]) -> Grey {
        Grey::new(height, width, data.iter().map(|&level| f64::from(level)).collect())
    }

    pub fn view(&self) -> View<'_> {
        View { height: self.height, width: self.width, stride: self.width, data: &self.data }
    }

    /// The levels as bytes, clamped and then cut down to whole numbers.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.iter().map(|&level| level.clamp(0.0, 255.0) as u8).collect()
    }
}

impl<'a> View<'a> {
    /// The part between these rows and columns, cut off at the edges.
    pub fn crop(&self, top: usize, left: usize, height: usize, width: usize) -> View<'a> {
        let (top, left) = (top.min(self.height), left.min(self.width));
        let (height, width) = (height.min(self.height - top), width.min(self.width - left));
        let start = (top * self.stride + left).min(self.data.len());
        View { height, width, stride: self.stride, data: &self.data[start..] }
    }

    pub fn is_empty(&self) -> bool {
        self.height == 0 || self.width == 0
    }

    pub fn len(&self) -> usize {
        self.height * self.width
    }

    pub fn row(&self, row: usize) -> &'a [f64] {
        &self.data[row * self.stride..][..self.width]
    }

    pub fn rows(&self) -> impl Iterator<Item = &'a [f64]> + use<'a> {
        let view = *self;
        (0..if view.width == 0 { 0 } else { view.height }).map(move |row| view.row(row))
    }

    pub fn at(&self, row: usize, column: usize) -> f64 {
        self.data[row * self.stride + column]
    }

    /// The numbers one after another, which is also how they are concatenated.
    pub fn values(&self) -> impl Iterator<Item = f64> + use<'a> {
        self.rows().flatten().copied()
    }

    pub fn to_grey(self) -> Grey {
        Grey::new(self.height, self.width, self.values().collect())
    }

    /// Row by row unless the numbers lie side by side, as numpy adds them.
    pub fn sum(&self) -> f64 {
        if self.is_empty() {
            0.0
        } else if self.width == self.stride {
            sum(&self.data[..self.len()])
        } else if self.width == 1 {
            sum(&self.values().collect::<Vec<_>>())
        } else {
            self.rows().fold(0.0, |total, row| total + sum(row))
        }
    }

    pub fn mean(&self) -> f64 {
        self.sum() / self.len() as f64
    }
}

/// Pairwise summation, in the blocks numpy uses.
pub fn sum(values: &[f64]) -> f64 {
    match values.len() {
        0..8 => values.iter().sum(),
        length @ 8..=128 => {
            let (blocks, rest) = values.as_chunks::<8>();
            debug_assert_eq!(blocks.len(), length / 8);
            let mut lanes = blocks[0];
            for block in &blocks[1..] {
                for (lane, value) in lanes.iter_mut().zip(block) {
                    *lane += value;
                }
            }
            let [a, b, c, d, e, f, g, h] = lanes;
            rest.iter().fold(((a + b) + (c + d)) + ((e + f) + (g + h)), |total, x| total + x)
        }
        length => {
            let half = length / 2;
            let (first, second) = values.split_at(half - half % 8);
            sum(first) + sum(second)
        }
    }
}

pub fn mean(values: &[f64]) -> f64 {
    sum(values) / values.len() as f64
}

/// The population standard deviation.
pub fn deviation(values: &[f64]) -> f64 {
    let middle = mean(values);
    let squares: Vec<f64> = values.iter().map(|x| (x - middle) * (x - middle)).collect();
    mean(&squares).sqrt()
}

/// The sum of the products of two equally long runs. The products go through a
/// buffer so that they are added pairwise too.
pub fn dot(left: &[f64], right: &[f64]) -> f64 {
    let mut total = [0.0; 2304];
    match total.get_mut(..left.len()) {
        Some(products) => {
            for ((product, a), b) in products.iter_mut().zip(left).zip(right) {
                *product = a * b;
            }
            sum(products)
        }
        None => sum(&left.iter().zip(right).map(|(a, b)| a * b).collect::<Vec<_>>()),
    }
}

/// The median. Reorders `values`.
pub fn median(values: &mut [f64]) -> f64 {
    let half = values.len() / 2;
    if values.is_empty() {
        return f64::NAN;
    }
    let is_odd = values.len() % 2 == 1;
    let (lower, middle, _) = values.select_nth_unstable_by(half, f64::total_cmp);
    if is_odd {
        return *middle;
    }
    let below = lower.iter().copied().max_by(f64::total_cmp).unwrap_or(*middle);
    (below + *middle) / 2.0
}

/// A quantile, interpolated linearly between its neighbours. Reorders `values`.
pub fn quantile(values: &mut [f64], fraction: f64) -> f64 {
    let Some(last) = values.len().checked_sub(1) else { return f64::NAN };
    let place = last as f64 * fraction;
    let index = (place.floor() as usize).min(last);
    let (_, low, above) = values.select_nth_unstable_by(index, f64::total_cmp);
    let high = above.iter().copied().min_by(f64::total_cmp).unwrap_or(*low);
    let (step, share) = (high - *low, place - place.floor());
    if share >= 0.5 { high - step * (1.0 - share) } else { *low + step * share }
}

/// `np.arange(start, stop, step)`: the spacing is the rounded one between the
/// first two numbers.
pub fn arange(start: f64, stop: f64, step: f64) -> impl Iterator<Item = f64> + Clone {
    let count = ((stop - start) / step).ceil().max(0.0) as usize;
    let spacing = (start + step) - start;
    (0..count).map(move |index| start + index as f64 * spacing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantiles_and_medians_match_numpy() {
        let mut values = [4.0, 1.0, 3.0, 2.0];
        assert_eq!(median(&mut values), 2.5);
        assert_eq!(quantile(&mut values, 0.25), 1.75);
        assert_eq!(quantile(&mut values, 0.9), 3.7);
        assert_eq!(median(&mut [7.0]), 7.0);
        assert!(median(&mut []).is_nan());
    }

    #[test]
    fn a_crop_is_cut_off_at_the_edges() {
        let grey = Grey::new(3, 3, (0..9).map(f64::from).collect());
        let crop = grey.view().crop(1, 1, 9, 9);
        assert_eq!((crop.height, crop.width, crop.sum()), (2, 2, 4.0 + 5.0 + 7.0 + 8.0));
        assert!(grey.view().crop(5, 5, 1, 1).is_empty());
        assert_eq!(grey.view().crop(5, 5, 1, 1).values().count(), 0);
    }

    #[test]
    fn numbers_are_added_in_pairs() {
        let values = vec![0.1; 1000];
        assert!((sum(&values) - 100.0).abs() < 1e-12);
        assert_eq!(sum(&[1.0, 2.0]), 3.0);
        assert_eq!(arange(0.0, 1.0, 0.25).count(), 4);
    }
}
