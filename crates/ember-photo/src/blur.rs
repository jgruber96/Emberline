//! The local average that sharpening and local contrast are measured
//! against: what the picture looks like round each point, out of focus.
//!
//! It is a bell-shaped (Gaussian) average, in linear light, and it is
//! *normalized*: each pixel counts by its coverage, and nothing outside the
//! picture counts at all. So the average at the rim of a cut-out is an
//! average of the cut-out, not of whatever lay behind it, and the average at
//! the border of the picture is an average of the picture, not of an
//! imagined darkness beyond it.
//!
//! A narrow bell is worked out in full. A wide one (more than eight pixels
//! of standard deviation, which is what local contrast uses) is worked out
//! on a picture reduced by a whole number first and brought back up
//! smoothly; the bell on the reduced picture is narrowed to make up for the
//! blur that reducing and enlarging add, so the result is the wide bell to
//! within a hundredth, at a small part of the work.

use ember_core::raster::{LinearImage, Raster};

use crate::threads;

/// The standard deviation, in pixels, from which a bell is worked out on a
/// reduced picture.
const WIDE: f64 = 8.0;

/// The standard deviation the bell is given on the reduced picture, in its
/// own pixels, as near as a whole reduction allows.
const REDUCED_TO: f64 = 4.0;

/// The weights of a bell of standard deviation `sigma` pixels, from its
/// centre outwards, cut off at three deviations and adding up to one over
/// both sides.
fn bell(sigma: f64) -> Vec<f32> {
    // At least one pixel either side; `sigma` is positive.
    let reach = (3.0 * sigma).ceil().max(1.0) as usize;
    let half: Vec<f64> = (0..=reach)
        .map(|k| {
            let distance = k as f64 / sigma;
            libm::exp(-0.5 * distance * distance)
        })
        .collect();
    let sum = half[0] + 2.0 * half[1..].iter().sum::<f64>();
    half.iter().map(|weight| (weight / sum) as f32).collect()
}

/// For each position along a line of `len` pixels, how much of the bell
/// falls on the line: the sum of the weights that do not fall off either
/// end.
fn on_the_line(len: usize, half: &[f32]) -> Vec<f32> {
    (0..len)
        .map(|position| {
            let mut sum = f64::from(half[0]);
            for (k, &weight) in half.iter().enumerate().skip(1) {
                if position >= k {
                    sum += f64::from(weight);
                }
                if position + k < len {
                    sum += f64::from(weight);
                }
            }
            sum as f32
        })
        .collect()
}

/// Adds `weight` times `from` to `to`, pixel by pixel.
fn add_scaled(to: &mut [f32], weight: f32, from: &[f32]) {
    for (to, &from) in to.iter_mut().zip(from) {
        *to += weight * from;
    }
}

/// The bell laid along every row of `plane`: each pixel becomes the weighted
/// sum of its row, with nothing counted beyond the ends. If `scale` is
/// given, each pixel is first multiplied by the pixel of `scale` at its
/// place.
fn along_rows(
    plane: &[f32],
    scale: Option<&[f32]>,
    width: usize,
    half: &[f32],
    threads: usize,
) -> Vec<f32> {
    let reach = half.len() - 1;
    let mut out = vec![0.0f32; plane.len()];
    threads::each_band(&mut out, width, threads, |first_row, band| {
        // The row with `reach` pixels of nothing at either end, so that the
        // sum needs no thought for the ends.
        let mut padded = vec![0.0f32; width + 2 * reach];
        for (offset, row) in band.chunks_exact_mut(width).enumerate() {
            let start = (first_row + offset) * width;
            let source = &plane[start..start + width];
            match scale {
                None => padded[reach..reach + width].copy_from_slice(source),
                Some(scale) => {
                    for ((to, &value), &by) in padded[reach..reach + width]
                        .iter_mut()
                        .zip(source)
                        .zip(&scale[start..start + width])
                    {
                        *to = value * by;
                    }
                }
            }
            // `row` starts at nothing. Each step adds the row shifted by
            // one more pixel, weighted.
            for shift in 0..=2 * reach {
                let weight = half[shift.abs_diff(reach)];
                add_scaled(row, weight, &padded[shift..shift + width]);
            }
        }
    });
    out
}

/// What each pixel counts for in an average.
#[derive(Debug)]
enum Count {
    /// Every pixel counts whole. Then how much of the bell falls on the
    /// picture is known from the position alone: across and down.
    Whole { across: Vec<f32>, down: Vec<f32> },
    /// Each pixel counts by its coverage; this is the coverage with the bell
    /// laid along every row.
    Coverage(Vec<f32>),
}

/// The local average of a picture, ready to be asked for row by row.
#[derive(Debug)]
pub(crate) struct LocalMean {
    width: usize,
    height: usize,
    form: Form,
}

#[derive(Debug)]
enum Form {
    /// The bell in full: the picture (times its coverage) with the bell laid
    /// along every row; the rows are then weighed on asking.
    Full {
        rows: Vec<f32>,
        count: Count,
        half: Vec<f32>,
    },
    /// The average of the picture reduced `factor` to one, to be brought
    /// back up between its pixels.
    Reduced {
        small: LinearImage,
        factor: usize,
        /// For each column of the full picture: the reduced column before
        /// it, the one after it, and how far it lies between them.
        columns: Vec<(usize, usize, f32)>,
    },
}

impl LocalMean {
    /// The local average of `plane` under a bell of standard deviation
    /// `sigma` pixels (greater than zero), each pixel counting by its
    /// `coverage`, or whole if there is none.
    pub(crate) fn new(
        plane: &LinearImage,
        coverage: Option<&LinearImage>,
        sigma: f64,
        threads: usize,
    ) -> Self {
        let (width, height) = (plane.width() as usize, plane.height() as usize);
        // By how much the picture is reduced first: 1 for a narrow bell.
        let factor = if sigma >= WIDE {
            (sigma / REDUCED_TO).floor() as usize
        } else {
            1
        };
        let form = if factor <= 1 {
            Self::full(plane, coverage, sigma, threads)
        } else {
            Self::reduced(plane, coverage, sigma, factor, threads)
        };
        Self {
            width,
            height,
            form,
        }
    }

    fn full(
        plane: &LinearImage,
        coverage: Option<&LinearImage>,
        sigma: f64,
        threads: usize,
    ) -> Form {
        let (width, height) = (plane.width() as usize, plane.height() as usize);
        let half = bell(sigma);
        let covered = coverage.map(LinearImage::as_slice);
        let rows = along_rows(plane.as_slice(), covered, width, &half, threads);
        let count = match covered {
            None => Count::Whole {
                across: on_the_line(width, &half),
                down: on_the_line(height, &half),
            },
            Some(covered) => Count::Coverage(along_rows(covered, None, width, &half, threads)),
        };
        Form::Full { rows, count, half }
    }

    fn reduced(
        plane: &LinearImage,
        coverage: Option<&LinearImage>,
        sigma: f64,
        factor: usize,
        threads: usize,
    ) -> Form {
        let (width, height) = (plane.width() as usize, plane.height() as usize);
        let (small_width, small_height) = (width.div_ceil(factor), height.div_ceil(factor));
        // Each reduced pixel: the mean of its block, each pixel counting by
        // its coverage, and how much of a whole block was there to count.
        // A block at the right or bottom edge may be cut short; it then
        // counts for less, like a block that is partly blank.
        let mut means = vec![0.0f32; small_width * small_height];
        let mut counts = vec![0.0f32; small_width * small_height];
        let values = plane.as_slice();
        let covered = coverage.map(LinearImage::as_slice);
        let whole_block = (factor * factor) as f64;
        threads::each_band_of_two(
            &mut means,
            Some(&mut counts[..]),
            small_width,
            threads,
            |first_row, means, counts| {
                let counts = counts.expect("the counts are given beside the means");
                let mut sums = vec![0.0f64; small_width];
                let mut kept = vec![0.0f64; small_width];
                for (offset, (means, counts)) in means
                    .chunks_exact_mut(small_width)
                    .zip(counts.chunks_exact_mut(small_width))
                    .enumerate()
                {
                    sums.fill(0.0);
                    kept.fill(0.0);
                    let top = (first_row + offset) * factor;
                    for y in top..(top + factor).min(height) {
                        let row = &values[y * width..(y + 1) * width];
                        match covered {
                            None => {
                                for (x, &value) in row.iter().enumerate() {
                                    sums[x / factor] += f64::from(value);
                                    kept[x / factor] += 1.0;
                                }
                            }
                            Some(covered) => {
                                let covered = &covered[y * width..(y + 1) * width];
                                for (x, (&value, &by)) in row.iter().zip(covered).enumerate() {
                                    sums[x / factor] += f64::from(value) * f64::from(by);
                                    kept[x / factor] += f64::from(by);
                                }
                            }
                        }
                    }
                    for (((mean, count), &sum), &kept) in means
                        .iter_mut()
                        .zip(counts.iter_mut())
                        .zip(&sums)
                        .zip(&kept)
                    {
                        *mean = if kept > 0.0 { (sum / kept) as f32 } else { 0.0 };
                        *count = (kept / whole_block) as f32;
                    }
                }
            },
        );
        let raster = |pixels: Vec<f32>| {
            Raster::from_vec(small_width as u32, small_height as u32, pixels)
                .expect("the reduced picture has the pixels it was given")
        };
        let (means, counts) = (raster(means), raster(counts));

        // Reducing by blocks and enlarging between pixels each blur a
        // little: together, as much as a bell of half a reduced pixel. The
        // bell on the reduced picture is narrowed by that much.
        let reduced_sigma = sigma / factor as f64;
        let narrowed = (reduced_sigma * reduced_sigma - 0.25).max(0.25).sqrt();
        let average = Self {
            width: small_width,
            height: small_height,
            form: Self::full(&means, Some(&counts), narrowed, threads),
        };
        let mut small = vec![0.0f32; small_width * small_height];
        threads::each_band(&mut small, small_width, threads, |first_row, band| {
            let mut scratch = Vec::new();
            for (offset, row) in band.chunks_exact_mut(small_width).enumerate() {
                average.row(first_row + offset, row, &mut scratch);
            }
        });

        // Where each full column lies among the reduced ones, whose centres
        // are at `(index + 0.5) * factor`.
        let last = small_width - 1;
        let columns = (0..width).map(|x| between(x, factor, last)).collect();
        Form::Reduced {
            small: raster(small),
            factor,
            columns,
        }
    }

    /// The local average along row `y` of the picture, written to `mean`,
    /// which is as long as a row. Where nothing counts for anything, in the
    /// middle of a blank part, it is 0. `scratch` is working space, kept by
    /// the caller between rows.
    pub(crate) fn row(&self, y: usize, mean: &mut [f32], scratch: &mut Vec<f32>) {
        debug_assert!(y < self.height && mean.len() == self.width);
        let width = self.width;
        match &self.form {
            Form::Full { rows, count, half } => {
                let reach = half.len() - 1;
                let from = y.saturating_sub(reach);
                let to = (y + reach).min(self.height - 1);
                mean.fill(0.0);
                for row in from..=to {
                    let weight = half[row.abs_diff(y)];
                    add_scaled(mean, weight, &rows[row * width..(row + 1) * width]);
                }
                match count {
                    Count::Whole { across, down } => {
                        let down = down[y];
                        for (mean, &across) in mean.iter_mut().zip(across) {
                            *mean /= across * down;
                        }
                    }
                    Count::Coverage(counted) => {
                        scratch.clear();
                        scratch.resize(width, 0.0);
                        for row in from..=to {
                            let weight = half[row.abs_diff(y)];
                            add_scaled(scratch, weight, &counted[row * width..(row + 1) * width]);
                        }
                        for (mean, &count) in mean.iter_mut().zip(scratch.iter()) {
                            *mean = if count > 0.0 { *mean / count } else { 0.0 };
                        }
                    }
                }
            }
            Form::Reduced {
                small,
                factor,
                columns,
            } => {
                let (above, below, down) = between(y, *factor, small.height() as usize - 1);
                let (upper, lower) = (small.row(above as u32), small.row(below as u32));
                for (mean, &(left, right, across)) in mean.iter_mut().zip(columns) {
                    let top = upper[left] + (upper[right] - upper[left]) * across;
                    let bottom = lower[left] + (lower[right] - lower[left]) * across;
                    *mean = top + (bottom - top) * down;
                }
            }
        }
    }
}

/// Where pixel `index` of a picture lies among the pixels of the picture
/// reduced `factor` to one, whose last index is `last`: the reduced pixel
/// before it, the one after it, and how far between the two it lies.
fn between(index: usize, factor: usize, last: usize) -> (usize, usize, f32) {
    let position = ((index as f64 + 0.5) / factor as f64 - 0.5).clamp(0.0, last as f64);
    let before = position.floor();
    // A whole number from 0 to `last`.
    let first = before as usize;
    (first, (first + 1).min(last), (position - before) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(width: u32, height: u32, value: impl FnMut(u32, u32) -> f32) -> LinearImage {
        Raster::from_fn(width, height, value).unwrap()
    }

    /// Every row of the local average, as an image.
    fn whole(mean: &LocalMean) -> LinearImage {
        let mut pixels = vec![0.0f32; mean.width * mean.height];
        let mut scratch = Vec::new();
        for (y, row) in pixels.chunks_exact_mut(mean.width).enumerate() {
            mean.row(y, row, &mut scratch);
        }
        Raster::from_vec(mean.width as u32, mean.height as u32, pixels).unwrap()
    }

    #[test]
    fn the_bell_adds_up_to_one_and_falls_away_from_its_centre() {
        for sigma in [0.3, 0.5, 1.0, 2.5, 7.9] {
            let half = bell(sigma);
            assert_eq!(half.len(), (3.0 * sigma).ceil().max(1.0) as usize + 1);
            let sum =
                f64::from(half[0]) + 2.0 * half[1..].iter().map(|&w| f64::from(w)).sum::<f64>();
            assert!((sum - 1.0).abs() < 1e-6, "sigma {sigma}: {sum}");
            assert!(half.windows(2).all(|pair| pair[1] < pair[0]));
        }
        // Its spread is the one asked for, less the little that is cut off.
        let half = bell(2.0);
        let variance: f64 = 2.0
            * half
                .iter()
                .enumerate()
                .map(|(k, &w)| (k * k) as f64 * f64::from(w))
                .sum::<f64>();
        assert!((variance.sqrt() - 2.0).abs() < 0.06, "{}", variance.sqrt());
    }

    #[test]
    fn a_flat_picture_is_its_own_average_right_to_the_border() {
        let flat = plane(40, 30, |_, _| 0.37);
        for sigma in [0.5, 2.0, 5.0, 9.0, 23.0] {
            let mean = whole(&LocalMean::new(&flat, None, sigma, 3));
            for &value in mean.as_slice() {
                assert!((value - 0.37).abs() < 2e-6, "sigma {sigma}: {value}");
            }
        }
    }

    #[test]
    fn the_average_of_a_point_is_the_bell() {
        let mut image = plane(41, 41, |_, _| 0.0);
        image[(20, 20)] = 1.0;
        let sigma = 2.0;
        let mean = whole(&LocalMean::new(&image, None, sigma, 1));
        let half = bell(sigma);
        for (dx, dy) in [(0usize, 0usize), (1, 0), (0, 3), (2, 2), (6, 6)] {
            let expected = half[dx] * half[dy];
            let got = mean[(20 + dx as u32, 20 + dy as u32)];
            assert!(
                (got - expected).abs() < 1e-7,
                "({dx}, {dy}): {got} against {expected}"
            );
        }
        // Beyond three deviations there is nothing.
        assert_eq!(mean[(27, 20)], 0.0);
        // And the light is all still there.
        let total: f64 = mean.as_slice().iter().map(|&v| f64::from(v)).sum();
        assert!((total - 1.0).abs() < 1e-5, "{total}");
    }

    #[test]
    fn only_what_is_covered_counts() {
        // Left half grey and covered; right half white and not. The average
        // of the grey half is grey right up to the cut.
        let image = plane(40, 20, |x, _| if x < 20 { 0.25 } else { 1.0 });
        let coverage = plane(40, 20, |x, _| if x < 20 { 1.0 } else { 0.0 });
        for sigma in [1.0, 3.0, 12.0] {
            let mean = whole(&LocalMean::new(&image, Some(&coverage), sigma, 2));
            for y in 0..20 {
                for x in 0..20 {
                    let value = mean[(x, y)];
                    assert!(
                        (value - 0.25).abs() < 2e-6,
                        "sigma {sigma}, ({x}, {y}): {value}"
                    );
                }
            }
        }
        // Far from anything covered there is nothing to average.
        let lonely = plane(60, 5, |_, _| 0.5);
        let coverage = plane(60, 5, |x, _| if x < 3 { 1.0 } else { 0.0 });
        let mean = whole(&LocalMean::new(&lonely, Some(&coverage), 1.0, 1));
        assert_eq!(mean[(40, 2)], 0.0);
        assert!((mean[(1, 2)] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_wide_bell_on_a_reduced_picture_is_the_wide_bell() {
        // A soft blob, averaged with a wide bell two ways: in full, and on
        // the reduced picture. The two must agree closely.
        let blob = plane(240, 200, |x, y| {
            let (dx, dy) = (f64::from(x) - 110.0, f64::from(y) - 90.0);
            (0.2 + 0.7 / (1.0 + (dx * dx + dy * dy) / 900.0)) as f32
        });
        for sigma in [8.0, 12.0, 20.5, 37.0] {
            let reduced = LocalMean::new(&blob, None, sigma, 4);
            assert!(matches!(reduced.form, Form::Reduced { .. }));
            let full = LocalMean {
                width: 240,
                height: 200,
                form: LocalMean::full(&blob, None, sigma, 4),
            };
            let (reduced, full) = (whole(&reduced), whole(&full));
            let worst = reduced
                .as_slice()
                .iter()
                .zip(full.as_slice())
                .map(|(&a, &b)| (a - b).abs())
                .fold(0.0f32, f32::max);
            assert!(worst < 0.01, "sigma {sigma}: off by {worst}");
        }
        // A narrow bell is worked out in full.
        assert!(matches!(
            LocalMean::new(&blob, None, 7.9, 1).form,
            Form::Full { .. }
        ));
    }

    #[test]
    fn a_picture_that_does_not_divide_evenly_is_averaged_to_its_edge() {
        // 53 x 31 reduced three to one leaves blocks cut short at the right
        // and at the bottom.
        let flat = plane(53, 31, |_, _| 0.61);
        let mean = whole(&LocalMean::new(&flat, None, 13.0, 2));
        for &value in mean.as_slice() {
            assert!((value - 0.61).abs() < 2e-6, "{value}");
        }
        // With coverage too.
        let coverage = plane(53, 31, |x, y| if (x + y) % 2 == 0 { 1.0 } else { 0.5 });
        let mean = whole(&LocalMean::new(&flat, Some(&coverage), 13.0, 2));
        for &value in mean.as_slice() {
            assert!((value - 0.61).abs() < 2e-6, "{value}");
        }
    }

    #[test]
    fn the_average_is_the_same_on_any_number_of_threads() {
        let image = plane(300, 260, |x, y| ((x * 7 + y * 13) % 101) as f32 / 100.0);
        let coverage = plane(300, 260, |x, y| ((x + 2 * y) % 5) as f32 / 4.0);
        for sigma in [1.5, 30.0] {
            for covered in [None, Some(&coverage)] {
                let one = whole(&LocalMean::new(&image, covered, sigma, 1));
                let many = whole(&LocalMean::new(&image, covered, sigma, 6));
                assert_eq!(one, many, "sigma {sigma}");
            }
        }
    }

    #[test]
    fn a_pixel_is_placed_between_the_reduced_ones() {
        // Reduced four to one, the reduced centres are at 2, 6, 10...
        assert_eq!(between(2, 4, 9), (0, 1, 0.125));
        assert_eq!(between(0, 4, 9), (0, 1, 0.0));
        assert_eq!(between(5, 4, 9), (0, 1, 0.875));
        assert_eq!(between(6, 4, 9), (1, 2, 0.125));
        // Past the last centre there is only the last one.
        assert_eq!(between(39, 4, 9), (9, 9, 0.0));
    }
}
