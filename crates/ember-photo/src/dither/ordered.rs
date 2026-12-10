//! Ordered dithering with Bayer's matrix (Bayer, "An optimum method for
//! two-level rendition of continuous-tone pictures", 1973).
//!
//! The matrix is a square of thresholds, repeated over the picture, arranged
//! so that at every tone the burned pixels are as far apart from each other
//! as they can be. It is built by doubling: each matrix is four copies of
//! the one half its size, each copy stepped on by a quarter of a step. The
//! result is a regular cross-hatch, the same at any seed.

/// The sides a matrix may have, in pixels.
pub const SIZES: [u32; 4] = [2, 4, 8, 16];

/// The order in which the four quarters of a matrix are stepped on.
const QUARTERS: [[u32; 2]; 2] = [[0, 2], [3, 1]];

/// Bayer's matrix of side `size`, a power of two: the numbers from 0 to
/// `size * size - 1`, row by row, in the order in which pixels are burned
/// as the tone deepens.
pub fn matrix(size: u32) -> Vec<u32> {
    debug_assert!(size.is_power_of_two());
    let mut matrix = vec![0u32];
    let mut side = 1u32;
    while side < size {
        let doubled = side * 2;
        matrix = (0..doubled * doubled)
            .map(|index| {
                let (x, y) = (index % doubled, index / doubled);
                let inner = matrix[((y % side) * side + x % side) as usize];
                4 * inner + QUARTERS[(y / side) as usize][(x / side) as usize]
            })
            .collect();
        side = doubled;
    }
    matrix
}

/// The thresholds of the matrix of side `size`, row by row: a pixel is
/// burned where the burn asked for is above its threshold. They lie evenly
/// between 0 and 1 and never on either, so that no burn gives no dots and
/// full burn gives all of them.
pub(crate) fn thresholds(size: u32) -> Vec<f32> {
    let steps = (size * size) as f32;
    matrix(size)
        .into_iter()
        .map(|order| (order as f32 + 0.5) / steps)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_small_matrices_are_bayers() {
        assert_eq!(matrix(1), [0]);
        assert_eq!(matrix(2), [0, 2, 3, 1]);
        assert_eq!(
            matrix(4),
            [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5]
        );
    }

    #[test]
    fn every_matrix_holds_each_number_once() {
        for size in SIZES {
            let mut seen = matrix(size);
            seen.sort_unstable();
            let expected: Vec<u32> = (0..size * size).collect();
            assert_eq!(seen, expected, "side {size}");
        }
    }

    #[test]
    fn at_every_tone_the_burned_pixels_are_spread_evenly() {
        // Take the pixels burned at any tone. Every 2 x 2 block of the
        // repeated matrix then holds as many of them as any other, give or
        // take one: that is what the doubling is for.
        for size in [4u32, 8, 16] {
            let matrix = matrix(size);
            for burned in 1..size * size {
                let (mut least, mut most) = (u32::MAX, 0);
                for by in (0..size).step_by(2) {
                    for bx in (0..size).step_by(2) {
                        let count = (0..4)
                            .filter(|corner| {
                                let (x, y) = (bx + corner % 2, by + corner / 2);
                                matrix[(y * size + x) as usize] < burned
                            })
                            .count() as u32;
                        least = least.min(count);
                        most = most.max(count);
                    }
                }
                assert!(
                    most - least <= 1,
                    "side {size}, {burned} burned: {least} to {most}"
                );
            }
        }
    }

    #[test]
    fn the_thresholds_lie_evenly_between_nothing_and_everything() {
        for size in SIZES {
            let mut thresholds = thresholds(size);
            thresholds.sort_by(f32::total_cmp);
            let steps = (size * size) as f32;
            assert_eq!(thresholds[0], 0.5 / steps);
            assert_eq!(*thresholds.last().unwrap(), 1.0 - 0.5 / steps);
            for pair in thresholds.windows(2) {
                assert!((pair[1] - pair[0] - 1.0 / steps).abs() < 1e-6);
            }
        }
    }
}
