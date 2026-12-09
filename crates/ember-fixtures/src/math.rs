//! Sine and cosine that give the same bits on every platform.
//!
//! The standard library's trigonometric functions call the platform's maths
//! library, and their last bits differ between Windows, Linux and macOS. A
//! fixture drawn with them would not be reproducible, so rotations here use
//! this version, which is built from addition, multiplication and rounding
//! only.

use std::f64::consts::{FRAC_PI_2, PI};

/// The double nearest to pi/2.
const HALF_PI_HIGH: f64 = FRAC_PI_2;
/// What `HALF_PI_HIGH` leaves out of the true pi/2.
const HALF_PI_LOW: f64 = 6.123_233_995_736_766e-17;

/// The sine and cosine of an angle in radians, as `(sin, cos)`.
///
/// Accurate to about one part in 10^15 for angles of ordinary size (a few
/// turns either way), which is all a fixture needs.
pub fn sin_cos(radians: f64) -> (f64, f64) {
    // Take out whole quarter turns, leaving a remainder within an eighth of a
    // turn of zero, where a short power series is accurate.
    let quarter_turns = (radians / HALF_PI_HIGH).round();
    let r = (radians - quarter_turns * HALF_PI_HIGH) - quarter_turns * HALF_PI_LOW;
    let r2 = r * r;

    // Taylor series in Horner form; the first term left out is below 1e-19.
    let sin = r
        * (1.0
            + r2 * (-1.0 / 6.0
                + r2 * (1.0 / 120.0
                    + r2 * (-1.0 / 5_040.0
                        + r2 * (1.0 / 362_880.0
                            + r2 * (-1.0 / 39_916_800.0
                                + r2 * (1.0 / 6_227_020_800.0
                                    + r2 * (-1.0 / 1_307_674_368_000.0
                                        + r2 * (1.0 / 355_687_428_096_000.0)))))))));
    let cos = 1.0
        + r2 * (-1.0 / 2.0
            + r2 * (1.0 / 24.0
                + r2 * (-1.0 / 720.0
                    + r2 * (1.0 / 40_320.0
                        + r2 * (-1.0 / 3_628_800.0
                            + r2 * (1.0 / 479_001_600.0
                                + r2 * (-1.0 / 87_178_291_200.0
                                    + r2 * (1.0 / 20_922_789_888_000.0))))))));

    match (quarter_turns as i64).rem_euclid(4) {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    }
}

/// The sine and cosine of an angle in degrees, as `(sin, cos)`.
pub fn sin_cos_degrees(degrees: f64) -> (f64, f64) {
    sin_cos(degrees * (PI / 180.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_is_exact() {
        assert_eq!(sin_cos(0.0), (0.0, 1.0));
    }

    // The one place the platform's own sine and cosine may be called: to
    // compare with, within a tolerance.
    #[test]
    #[allow(clippy::disallowed_methods)]
    fn agrees_with_the_standard_library() {
        // The comparison has a tolerance because the standard functions are
        // the ones that vary by platform.
        let mut worst: f64 = 0.0;
        for step in -4000..=4000 {
            let angle = f64::from(step) * 0.003;
            let (sin, cos) = sin_cos(angle);
            worst = worst
                .max((sin - angle.sin()).abs())
                .max((cos - angle.cos()).abs());
        }
        assert!(worst < 2e-15, "worst error {worst}");
    }

    #[test]
    fn sine_and_cosine_stay_on_the_unit_circle() {
        for step in -720..=720 {
            let (sin, cos) = sin_cos_degrees(f64::from(step));
            assert!(
                (sin * sin + cos * cos - 1.0).abs() < 1e-15,
                "{step} degrees"
            );
        }
    }

    #[test]
    fn familiar_angles() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-15;
        let (sin, cos) = sin_cos_degrees(30.0);
        assert!(close(sin, 0.5) && close(cos, 3.0_f64.sqrt() / 2.0));
        let (sin, cos) = sin_cos_degrees(90.0);
        assert!(close(sin, 1.0) && close(cos, 0.0));
        let (sin, cos) = sin_cos_degrees(180.0);
        assert!(close(sin, 0.0) && close(cos, -1.0));
        let (sin, cos) = sin_cos_degrees(-45.0);
        assert!(close(sin, -(0.5_f64.sqrt())) && close(cos, 0.5_f64.sqrt()));
        let (sin, cos) = sin_cos_degrees(270.0);
        assert!(close(sin, -1.0) && close(cos, 0.0));
    }

    #[test]
    fn odd_and_even() {
        for step in 0..=360 {
            let angle = f64::from(step);
            let (sin, cos) = sin_cos_degrees(angle);
            let (negative_sin, negative_cos) = sin_cos_degrees(-angle);
            assert_eq!(sin, -negative_sin, "{angle} degrees");
            assert_eq!(cos, negative_cos, "{angle} degrees");
        }
    }
}
