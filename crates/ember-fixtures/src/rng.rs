//! A small deterministic random number generator.
//!
//! Fixtures must come out bit-for-bit the same on every platform and in every
//! build, so the generator is written here, uses integer arithmetic only, and
//! is pinned by a test. It is SplitMix64 (Steele, Lea and Flood, "Fast
//! splittable pseudorandom number generators", 2014).

/// A seeded random number generator. The same seed always gives the same
/// sequence.
#[derive(Debug, Clone)]
pub struct Rng {
    state: u64,
}

impl Rng {
    /// A generator starting from `seed`.
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number spread evenly over `0.0..1.0`.
    pub fn uniform(&mut self) -> f64 {
        // The top 53 bits fill a double's mantissa exactly.
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A number spread evenly over `low..high`.
    pub fn range(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.uniform()
    }

    /// A number from a bell curve with mean 0 and standard deviation 1.
    ///
    /// It is the sum of twelve uniform numbers less six, which has exactly
    /// that mean and deviation and needs no logarithm or cosine, so it is the
    /// same on every platform. Its tails stop at plus and minus six.
    pub fn normal(&mut self) -> f64 {
        let mut sum = 0.0;
        for _ in 0..12 {
            sum += self.uniform();
        }
        sum - 6.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The published test vector for SplitMix64 seeded with zero. If this
    /// fails, every noisy fixture has changed.
    #[test]
    fn matches_the_reference_sequence() {
        let mut rng = Rng::new(0);
        assert_eq!(rng.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(rng.next_u64(), 0x6E78_9E6A_A1B9_65F4);
        assert_eq!(rng.next_u64(), 0x06C4_5D18_8009_454F);
    }

    #[test]
    fn the_same_seed_gives_the_same_sequence() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        let mut c = Rng::new(43);
        let from_a: Vec<u64> = (0..16).map(|_| a.next_u64()).collect();
        let from_b: Vec<u64> = (0..16).map(|_| b.next_u64()).collect();
        let from_c: Vec<u64> = (0..16).map(|_| c.next_u64()).collect();
        assert_eq!(from_a, from_b);
        assert_ne!(from_a, from_c);
    }

    #[test]
    fn uniform_stays_in_range_and_is_evenly_spread() {
        let mut rng = Rng::new(7);
        let count = 100_000;
        let mut sum = 0.0;
        let mut buckets = [0u32; 10];
        for _ in 0..count {
            let value = rng.uniform();
            assert!((0.0..1.0).contains(&value));
            sum += value;
            buckets[(value * 10.0) as usize] += 1;
        }
        assert!((sum / f64::from(count) - 0.5).abs() < 0.005);
        for bucket in buckets {
            assert!((9_500..=10_500).contains(&bucket), "{buckets:?}");
        }
    }

    #[test]
    fn range_is_scaled_and_shifted() {
        let mut rng = Rng::new(9);
        for _ in 0..1000 {
            let value = rng.range(-3.0, 5.0);
            assert!((-3.0..5.0).contains(&value));
        }
    }

    #[test]
    fn normal_has_zero_mean_and_unit_deviation() {
        let mut rng = Rng::new(11);
        let count = 200_000;
        let (mut sum, mut sum_squares) = (0.0, 0.0);
        let mut within_one = 0u32;
        for _ in 0..count {
            let value = rng.normal();
            assert!((-6.0..=6.0).contains(&value));
            sum += value;
            sum_squares += value * value;
            if value.abs() < 1.0 {
                within_one += 1;
            }
        }
        let mean = sum / f64::from(count);
        let deviation = (sum_squares / f64::from(count) - mean * mean).sqrt();
        assert!(mean.abs() < 0.01, "mean {mean}");
        assert!((deviation - 1.0).abs() < 0.01, "deviation {deviation}");
        // About 68% of a bell curve lies within one deviation.
        let share = f64::from(within_one) / f64::from(count);
        assert!(
            (share - 0.683).abs() < 0.01,
            "share within one deviation {share}"
        );
    }
}
