//! The blue-noise mask: a square of thresholds, repeated over the picture,
//! in which the burned pixels at every tone are scattered evenly with no
//! pattern and no preferred direction.
//!
//! It is made by the void-and-cluster method (Ulichney, "The
//! void-and-cluster method for dither array generation", 1993), written
//! here from the paper:
//!
//! 1. Scatter ones at random over a tenth of an empty square (this is where
//!    the seed comes in).
//! 2. Even them out: move the one in the *tightest cluster* to the *largest
//!    void*, again and again, until the one just taken out is the very place
//!    the void is. How crowded a place is, is measured by laying a small
//!    bell over every one and adding up; the square wraps round at its
//!    edges, so that it can be repeated without a seam.
//! 3. Number the ones in the order they come out, tightest cluster first,
//!    counting down: these are the pixels burned in the lightest tones.
//! 4. Put the ones back, and go on adding one at a time in the largest void,
//!    counting up, until the square is full.
//!
//! The number a pixel got is its place in the order in which pixels are
//! burned as the tone deepens, which makes it a threshold. Because every
//! pixel was put where it was least crowded, the dots at any tone keep
//! their distance from each other, and the eye sees an even grain.
//!
//! Making a mask takes a moment, so each is made once and kept.

use std::sync::{Arc, Mutex, PoisonError};

/// The side of the mask, in pixels. It is repeated over the picture every
/// this many pixels each way: at 125 lines per cm, every 20 millimetres.
pub const SIDE: usize = 256;

/// The standard deviation of the bell that measures crowding, in pixels:
/// the value Ulichney recommends.
const SIGMA: f64 = 1.5;

/// How far the bell is carried either side of its centre, in pixels.
const REACH: usize = 7;

/// The side of the blocks the square is cut into for searching. The bell,
/// fifteen pixels across, never touches more than two blocks each way.
const BLOCK: usize = 16;

/// How many masks are kept at once.
const KEPT: usize = 4;

/// A small repeatable generator of random numbers: SplitMix64 (Steele, Lea
/// and Flood, "Fast splittable pseudorandom number generators", 2014).
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number from 0 up to, but not including, `below`.
    fn below(&mut self, below: usize) -> usize {
        // The high bits are the best ones; the multiplication maps them
        // onto the range.
        ((u128::from(self.next()) * below as u128) >> 64) as usize
    }
}

/// The square while a mask is being made: which pixels are ones, and how
/// crowded every pixel is.
struct Field {
    side: usize,
    ones: Vec<bool>,
    /// At every pixel, the sum of the bells laid over the ones.
    crowding: Vec<f64>,
    /// The bell, `2 * REACH + 1` across, row by row.
    bell: Vec<f64>,
    /// For each block, the most crowded one in it and the least crowded
    /// zero in it, each with its crowding; `None` where the block has no
    /// one, or no zero.
    tightest: Vec<Option<(f64, usize)>>,
    emptiest: Vec<Option<(f64, usize)>>,
}

impl Field {
    fn new(side: usize) -> Self {
        debug_assert!(side.is_multiple_of(BLOCK) && side >= 2 * BLOCK);
        let across = 2 * REACH + 1;
        let bell = (0..across * across)
            .map(|index| {
                let dx = (index % across) as f64 - REACH as f64;
                let dy = (index / across) as f64 - REACH as f64;
                libm::exp(-(dx * dx + dy * dy) / (2.0 * SIGMA * SIGMA))
            })
            .collect();
        let blocks = (side / BLOCK) * (side / BLOCK);
        let mut field = Self {
            side,
            ones: vec![false; side * side],
            crowding: vec![0.0; side * side],
            bell,
            tightest: vec![None; blocks],
            emptiest: vec![None; blocks],
        };
        for block in 0..blocks {
            field.search(block);
        }
        field
    }

    /// Makes the pixel at `index` a one, or a zero, and brings the crowding
    /// and the searches up to date.
    fn set(&mut self, index: usize, one: bool) {
        debug_assert!(self.ones[index] != one);
        self.ones[index] = one;
        let side = self.side;
        let (x, y) = (index % side, index / side);
        let sign = if one { 1.0 } else { -1.0 };
        let across = 2 * REACH + 1;
        for (row, weights) in self.bell.chunks_exact(across).enumerate() {
            // Round the edge: the square has none.
            let line = (y + side + row - REACH) % side * side;
            for (column, &weight) in weights.iter().enumerate() {
                let at = line + (x + side + column - REACH) % side;
                self.crowding[at] += sign * weight;
            }
        }
        // The blocks the bell fell on: those of its two ends, each way.
        let per_side = side / BLOCK;
        let ends = |centre: usize| {
            let first = (centre + side - REACH) % side / BLOCK;
            let last = (centre + REACH) % side / BLOCK;
            [first, last]
        };
        let (columns, rows) = (ends(x), ends(y));
        for (index, &row) in rows.iter().enumerate() {
            if index == 1 && row == rows[0] {
                continue;
            }
            for (index, &column) in columns.iter().enumerate() {
                if index == 1 && column == columns[0] {
                    continue;
                }
                self.search(row * per_side + column);
            }
        }
    }

    /// Looks through one block for its most crowded one and its least
    /// crowded zero. Of two equally crowded, the first met is kept.
    fn search(&mut self, block: usize) {
        let per_side = self.side / BLOCK;
        let (left, top) = (block % per_side * BLOCK, block / per_side * BLOCK);
        let (mut tightest, mut emptiest) = (None::<(f64, usize)>, None::<(f64, usize)>);
        for y in top..top + BLOCK {
            for index in y * self.side + left..y * self.side + left + BLOCK {
                let crowding = self.crowding[index];
                if self.ones[index] {
                    if tightest.is_none_or(|(most, _)| crowding > most) {
                        tightest = Some((crowding, index));
                    }
                } else if emptiest.is_none_or(|(least, _)| crowding < least) {
                    emptiest = Some((crowding, index));
                }
            }
        }
        self.tightest[block] = tightest;
        self.emptiest[block] = emptiest;
    }

    /// The one in the tightest cluster: the most crowded one.
    fn tightest_cluster(&self) -> Option<usize> {
        let mut found = None::<(f64, usize)>;
        for &(crowding, index) in self.tightest.iter().flatten() {
            if found.is_none_or(|(most, _)| crowding > most) {
                found = Some((crowding, index));
            }
        }
        found.map(|(_, index)| index)
    }

    /// The zero in the largest void: the least crowded zero.
    fn largest_void(&self) -> Option<usize> {
        let mut found = None::<(f64, usize)>;
        for &(crowding, index) in self.emptiest.iter().flatten() {
            if found.is_none_or(|(least, _)| crowding < least) {
                found = Some((crowding, index));
            }
        }
        found.map(|(_, index)| index)
    }
}

/// The order in which the pixels of a mask of side `side` are burned as the
/// tone deepens: for each pixel, row by row, a number from 0 to
/// `side * side - 1`, each used once.
fn order(side: usize, seed: u64) -> Vec<u32> {
    let pixels = side * side;
    let mut field = Field::new(side);

    // 1. A tenth of the square, scattered.
    let mut random = Random(seed);
    let scattered = pixels / 10;
    let mut placed = 0;
    while placed < scattered {
        let index = random.below(pixels);
        if !field.ones[index] {
            field.set(index, true);
            placed += 1;
        }
    }

    // 2. Evened out. It settles in far fewer moves than there are pixels;
    // the bound is only there so that it must end.
    for _ in 0..pixels {
        let (Some(cluster), Some(_)) = (field.tightest_cluster(), field.largest_void()) else {
            break;
        };
        field.set(cluster, false);
        let void = field
            .largest_void()
            .expect("the place just emptied is a zero");
        field.set(void, true);
        if void == cluster {
            break;
        }
    }
    let evened: Vec<usize> = (0..pixels).filter(|&index| field.ones[index]).collect();

    // 3. The ones, numbered as they come out, counting down.
    let mut order = vec![0u32; pixels];
    for rank in (0..scattered).rev() {
        let cluster = field
            .tightest_cluster()
            .expect("there is a one left for every number");
        field.set(cluster, false);
        order[cluster] = rank as u32;
    }

    // 4. Put back, and the rest filled in, counting up. Past half full it
    // is the zeros that are few, and the place to fill is where they
    // crowd; that is the same place as where the ones are thinnest.
    for &index in &evened {
        field.set(index, true);
    }
    for rank in scattered..pixels {
        let void = field
            .largest_void()
            .expect("there is a zero left for every number");
        field.set(void, true);
        order[void] = rank as u32;
    }
    order
}

/// The thresholds of a mask of side `side`: a pixel is burned where the
/// burn asked for is above its threshold. They lie evenly between 0 and 1
/// and never on either.
fn thresholds(side: usize, seed: u64) -> Vec<f32> {
    let pixels = (side * side) as f64;
    order(side, seed)
        .into_iter()
        .map(|rank| ((f64::from(rank) + 0.5) / pixels) as f32)
        .collect()
}

/// The mask for `seed`: [`SIDE`] by [`SIDE`] thresholds, row by row. The
/// same seed always gives the same mask. It is made the first time it is
/// asked for and kept.
pub fn mask(seed: u64) -> Arc<Vec<f32>> {
    static MASKS: Mutex<Vec<(u64, Arc<Vec<f32>>)>> = Mutex::new(Vec::new());
    // A mask is only ever added whole, so a list left by a panic is sound.
    let mut masks = MASKS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(position) = masks.iter().position(|(kept, _)| *kept == seed) {
        // The one just used goes to the back, to be kept longest.
        let found = masks.remove(position);
        let mask = Arc::clone(&found.1);
        masks.push(found);
        return mask;
    }
    let mask = Arc::new(thresholds(SIDE, seed));
    if masks.len() >= KEPT {
        masks.remove(0);
    }
    masks.push((seed, Arc::clone(&mask)));
    mask
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A smaller mask, quick to make, for tests that do not need the full
    /// one.
    pub(crate) fn small_mask(side: usize, seed: u64) -> Vec<f32> {
        thresholds(side, seed)
    }

    #[test]
    fn every_place_in_the_order_is_used_once() {
        for (side, seed) in [(32, 0), (64, 7), (48, 123)] {
            let mut order = order(side, seed);
            order.sort_unstable();
            let expected: Vec<u32> = (0..(side * side) as u32).collect();
            assert_eq!(order, expected, "side {side}, seed {seed}");
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_mask_and_another_seed_another() {
        assert_eq!(order(32, 5), order(32, 5));
        assert_ne!(order(32, 5), order(32, 6));
        // The mask that is kept is the mask that would be made.
        let first = mask(99);
        assert!(Arc::ptr_eq(&first, &mask(99)));
        assert_eq!(first.len(), SIDE * SIDE);
    }

    #[test]
    fn the_thresholds_lie_evenly_between_nothing_and_everything() {
        let mut thresholds = small_mask(32, 1);
        thresholds.sort_by(f32::total_cmp);
        assert_eq!(thresholds[0], 0.5 / 1024.0);
        assert_eq!(*thresholds.last().unwrap(), 1.0 - 0.5 / 1024.0);
        for pair in thresholds.windows(2) {
            assert!((pair[1] - pair[0] - 1.0 / 1024.0).abs() < 1e-6);
        }
    }

    /// The least distance from any burned pixel to its nearest burned
    /// neighbour, in a mask repeated without end, at a tone where `count`
    /// of its pixels are burned; and the distance they would keep if they
    /// stood in a perfect square lattice.
    fn keeping_apart(thresholds: &[f32], side: usize, count: usize) -> (f64, f64) {
        let limit = (count as f32) / (side * side) as f32;
        let burned: Vec<(i64, i64)> = (0..side * side)
            .filter(|&index| thresholds[index] < limit)
            .map(|index| ((index % side) as i64, (index / side) as i64))
            .collect();
        assert_eq!(burned.len(), count);
        let side = side as i64;
        let mut least = f64::INFINITY;
        for (a, &(ax, ay)) in burned.iter().enumerate() {
            for &(bx, by) in &burned[a + 1..] {
                // The nearer way round the edge.
                let dx = (ax - bx).rem_euclid(side).min((bx - ax).rem_euclid(side));
                let dy = (ay - by).rem_euclid(side).min((by - ay).rem_euclid(side));
                least = least.min(((dx * dx + dy * dy) as f64).sqrt());
            }
        }
        (least, (side as f64) / (count as f64).sqrt())
    }

    #[test]
    fn at_light_tones_the_dots_keep_their_distance() {
        // The mark of blue noise: no two dots close together, where pixels
        // burned at random would often touch. Each dot stays at least
        // half as far from its nearest neighbour as it would in a perfect
        // lattice, round the edges of the mask too.
        let side = 64;
        let thresholds = small_mask(side, 3);
        for count in [16, 40, 100, 200, 400] {
            let (least, lattice) = keeping_apart(&thresholds, side, count);
            assert!(
                least >= 0.5 * lattice,
                "{count} dots: {least:.2} apart at the least, a lattice would keep {lattice:.2}"
            );
        }
        // Pixels burned at random do not: among 400 of 4096, some touch.
        let mut random = Random(1);
        let mut shuffled: Vec<f32> = (0..side * side)
            .map(|index| (index as f32 + 0.5) / (side * side) as f32)
            .collect();
        for index in (1..shuffled.len()).rev() {
            shuffled.swap(index, random.below(index + 1));
        }
        let (least, _) = keeping_apart(&shuffled, side, 400);
        assert!(least < 1.5, "{least}");
    }

    #[test]
    fn every_part_of_the_mask_is_burned_as_much_as_any_other() {
        // At any tone, each quarter of the mask holds its share of the
        // dots.
        let side = 64;
        let thresholds = small_mask(side, 11);
        for tone in [0.05f32, 0.2, 0.5, 0.8] {
            let mut quarters = [0usize; 4];
            for (index, &threshold) in thresholds.iter().enumerate() {
                if threshold < tone {
                    let (x, y) = (index % side, index / side);
                    quarters[usize::from(x >= side / 2) + 2 * usize::from(y >= side / 2)] += 1;
                }
            }
            let expected = f64::from(tone) * (side * side) as f64 / 4.0;
            for count in quarters {
                assert!(
                    (count as f64 - expected).abs() <= 0.06 * expected + 3.0,
                    "tone {tone}: {quarters:?}, expected {expected} in each"
                );
            }
        }
    }

    #[test]
    fn the_generator_is_splitmix64() {
        // The published first outputs for a seed of zero.
        let mut random = Random(0);
        assert_eq!(random.next(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(random.next(), 0x6E78_9E6A_A1B9_65F4);
        for below in [1usize, 2, 10, 4096] {
            for _ in 0..200 {
                assert!(random.below(below) < below);
            }
        }
    }
}
