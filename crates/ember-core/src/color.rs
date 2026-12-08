//! The sRGB transfer curve: between the values stored in an image file and
//! linear light.
//!
//! The tone chain ([`crate::tone`]) is in linear light, and image files are
//! not: their 8-bit values follow the sRGB curve of IEC 61966-2-1. Every
//! crate that reads a picture or shows one has to cross between the two, and
//! they must all cross the same way, or the preview would disagree with the
//! pipeline it previews.
//!
//! They must also cross identically on every platform. The curve has a power
//! of 2.4 in it, and the standard library's `powf` differs in its last bits
//! between Windows, macOS and Linux, which is enough to move a dither dot. So
//! the power is computed here from multiplication and division alone, once,
//! into tables.

use std::sync::OnceLock;

/// `x` to the power 2.4, for `x` from 0 to 1, using only arithmetic whose
/// result is the same on every platform.
///
/// 2.4 is 2 + 2/5, so this is the square of `x` times the square of its
/// fifth root. The root is found by Newton's method from above, which only
/// ever decreases towards it; a fixed number of steps is more than enough to
/// settle and keeps the result independent of how convergence is tested.
fn pow_2_4(x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut root = 1.0_f64;
    for _ in 0..64 {
        let fourth = root * root * root * root;
        root = (4.0 * root + x / fourth) / 5.0;
    }
    (x * x) * (root * root)
}

/// The sRGB decoding function: an encoded value from 0 to 1 to linear light.
fn decode(encoded: f64) -> f64 {
    if encoded <= 0.040_45 {
        encoded / 12.92
    } else {
        pow_2_4((encoded + 0.055) / 1.055)
    }
}

/// Linear light for each of the 256 codes.
fn decode_table() -> &'static [f64; 256] {
    static TABLE: OnceLock<[f64; 256]> = OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|code| decode(code as f64 / 255.0)))
}

/// The linear value at which the nearest code changes from `c` to `c + 1`,
/// for each `c` from 0 to 254: the decoding of the half-way code.
fn threshold_table() -> &'static [f64; 255] {
    static TABLE: OnceLock<[f64; 255]> = OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|code| decode((code as f64 + 0.5) / 255.0)))
}

/// The linear-light value, from 0 to 1, of an 8-bit sRGB code.
///
/// ```
/// use ember_core::color::srgb_to_linear;
///
/// assert_eq!(srgb_to_linear(0), 0.0);
/// assert_eq!(srgb_to_linear(255), 1.0);
/// // Mid-grey in a file is only about a fifth of the light of white.
/// assert!((srgb_to_linear(128) - 0.2158).abs() < 1e-4);
/// ```
pub fn srgb_to_linear(code: u8) -> f64 {
    decode_table()[usize::from(code)]
}

/// The 8-bit sRGB code nearest to a linear-light value. Values outside 0 to
/// 1 are clamped, and a NaN gives 0.
///
/// It is the exact inverse of [`srgb_to_linear`]: every code survives the
/// round trip.
pub fn linear_to_srgb(linear: f64) -> u8 {
    // The number of thresholds at or below the value is the code. A NaN is
    // below every threshold.
    let code = threshold_table().partition_point(|&threshold| threshold <= linear);
    // There are 255 thresholds, so the count is at most 255.
    code as u8
}

/// The relative luminance, in linear light from 0 to 1, of an 8-bit sRGB
/// pixel: 0.2126 red, 0.7152 green and 0.0722 blue, the weights of the sRGB
/// primaries (ITU-R BT.709).
///
/// A grey pixel, with all three channels equal, gives exactly
/// [`srgb_to_linear`] of that value, so a picture saved as RGB and the same
/// picture saved as grey are the same picture.
pub fn luminance(rgb: [u8; 3]) -> f64 {
    let [r, g, b] = rgb;
    if r == g && g == b {
        return srgb_to_linear(r);
    }
    0.2126 * srgb_to_linear(r) + 0.7152 * srgb_to_linear(g) + 0.0722 * srgb_to_linear(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The curve as the standard writes it, with the platform's `powf`. Only
    /// tests may use it, and only with a tolerance.
    fn reference(code: u8) -> f64 {
        let encoded = f64::from(code) / 255.0;
        if encoded <= 0.040_45 {
            encoded / 12.92
        } else {
            ((encoded + 0.055) / 1.055).powf(2.4)
        }
    }

    #[test]
    fn the_ends_are_exact() {
        assert_eq!(srgb_to_linear(0), 0.0);
        assert_eq!(srgb_to_linear(255), 1.0);
        assert_eq!(linear_to_srgb(0.0), 0);
        assert_eq!(linear_to_srgb(1.0), 255);
    }

    #[test]
    fn agrees_with_the_standard_curve() {
        let mut worst: f64 = 0.0;
        for code in 0..=255u8 {
            worst = worst.max((srgb_to_linear(code) - reference(code)).abs());
        }
        assert!(worst < 1e-15, "worst difference {worst:e}");
    }

    #[test]
    fn the_power_is_accurate_across_its_range() {
        for step in 0..=1000 {
            let x = f64::from(step) / 1000.0;
            let expected = x.powf(2.4);
            assert!(
                (pow_2_4(x) - expected).abs() <= 4.0 * f64::EPSILON * expected.max(1e-300),
                "{x}: {} vs {expected}",
                pow_2_4(x)
            );
        }
        assert_eq!(pow_2_4(0.0), 0.0);
        assert_eq!(pow_2_4(-1.0), 0.0);
        assert_eq!(pow_2_4(1.0), 1.0);
    }

    #[test]
    fn familiar_values() {
        // Mid-grey in a file is 21.6% of the light; half the light is code 188.
        assert!((srgb_to_linear(128) - 0.215_860_5).abs() < 1e-7);
        assert!((srgb_to_linear(188) - 0.5029).abs() < 1e-4);
        assert_eq!(linear_to_srgb(0.5), 188);
        assert_eq!(linear_to_srgb(0.215_860_5), 128);
        // The straight part of the curve, near black.
        assert!((srgb_to_linear(5) - 5.0 / 255.0 / 12.92).abs() < 1e-18);
    }

    #[test]
    fn decoding_rises_with_every_code() {
        for code in 1..=255u8 {
            assert!(
                srgb_to_linear(code) > srgb_to_linear(code - 1),
                "code {code} is not brighter than the one before"
            );
        }
    }

    #[test]
    fn every_code_survives_the_round_trip() {
        for code in 0..=255u8 {
            assert_eq!(linear_to_srgb(srgb_to_linear(code)), code);
        }
    }

    #[test]
    fn encoding_rounds_to_the_nearest_code() {
        for code in 0..255u8 {
            let (low, high) = (srgb_to_linear(code), srgb_to_linear(code + 1));
            // Just above one code and just below the next.
            assert_eq!(linear_to_srgb(low + (high - low) * 0.01), code);
            assert_eq!(linear_to_srgb(high - (high - low) * 0.01), code + 1);
        }
    }

    #[test]
    fn encoding_clamps() {
        assert_eq!(linear_to_srgb(-0.5), 0);
        assert_eq!(linear_to_srgb(1.5), 255);
        assert_eq!(linear_to_srgb(f64::INFINITY), 255);
        assert_eq!(linear_to_srgb(f64::NEG_INFINITY), 0);
        assert_eq!(linear_to_srgb(f64::NAN), 0);
    }

    #[test]
    fn luminance_weighs_the_channels() {
        assert_eq!(luminance([0, 0, 0]), 0.0);
        assert_eq!(luminance([255, 255, 255]), 1.0);
        assert!((luminance([255, 0, 0]) - 0.2126).abs() < 1e-15);
        assert!((luminance([0, 255, 0]) - 0.7152).abs() < 1e-15);
        assert!((luminance([0, 0, 255]) - 0.0722).abs() < 1e-15);
        // Green carries most of the light.
        assert!(luminance([0, 200, 0]) > luminance([200, 0, 200]));
    }

    #[test]
    fn a_grey_pixel_is_exactly_its_grey() {
        for code in 0..=255u8 {
            assert_eq!(luminance([code, code, code]), srgb_to_linear(code));
        }
    }
}
