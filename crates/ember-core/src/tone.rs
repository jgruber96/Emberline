//! The tone curve: how a material actually responds to what the laser is
//! asked to do.
//!
//! # The tone chain
//!
//! Three quantities, each a number from 0 to 1, link a picture to a burn. The
//! names are used with these meanings throughout the engine:
//!
//! 1. **Luminance** — how bright a point of the *picture* is (0 black,
//!    1 white).
//! 2. **Mark** — how strongly that point of the *material* should be changed
//!    (0 untouched, 1 the fullest mark the settings give).
//!    [`BurnResult::mark_for_luminance`] converts luminance to mark; it is
//!    where light-burning materials get inverted.
//! 3. **Burn** — what the laser is *asked* for: the fraction of dots fired in
//!    a dithered area, or the fraction of full power in a grayscale one.
//!
//! The chain ends at the output file, where black means laser on
//! ([`BurnRaster`]).
//!
//! **All three are in linear light**, as brief section 4.2 requires of the
//! tone pipeline. Luminance is the picture's light after the transfer curve
//! of its file has been undone ([`crate::color::srgb_to_linear`]), not the
//! 8-bit value divided by 255. Mark is
//! how far the material's reflectance has moved from untouched towards fully
//! marked. On that scale a field in which half the dots are burned, with no
//! dot gain, reflects exactly half-way between the two, which is why an ideal
//! material has the identity curve.
//!
//! A [`ToneCurve`] is the measured link between 3 and 2: asking for burn `b`
//! yields mark `response(b)`. Because a burned dot is bigger than a pixel,
//! mid-tones usually come out stronger than asked for; the photo pipeline
//! compensates by asking for `burn_for(mark)` instead. The curve is read off
//! a burned grey-ramp calibration card and kept in the logbook.
//!
//! [`BurnResult::mark_for_luminance`]: crate::material::BurnResult::mark_for_luminance
//! [`BurnRaster`]: crate::raster::BurnRaster

use serde::{Deserialize, Serialize};

use crate::error::{Problems, Result};

/// A measured response curve from burn (what is asked of the laser) to mark
/// (what shows on the material), both in 0..=1.
///
/// The curve is piecewise linear through its points. It always starts at
/// `(0, 0)` and ends at `(1, 1)`, its burn values strictly increase and its
/// mark values never decrease; that is checked on construction and on
/// deserialization. Flat stretches are allowed: a card whose first steps show
/// nothing, or whose last steps are all equally burned, reads back as one.
///
/// It serializes as a list of `[burn, mark]` pairs.
///
/// ```
/// use ember_core::tone::ToneCurve;
///
/// // A card on which the 50% patch came out as strong as a 65% one.
/// let curve = ToneCurve::from_points([(0.0, 0.0), (0.5, 0.65), (1.0, 1.0)])?;
/// assert!((curve.dot_gain() - 0.15).abs() < 1e-12);
///
/// // To get a true mid-tone, ask the laser for less.
/// let burn = curve.burn_for(0.5);
/// assert!(burn < 0.5);
/// assert!((curve.response(burn) - 0.5).abs() < 1e-12);
/// # Ok::<(), ember_core::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Vec<(f64, f64)>", into = "Vec<(f64, f64)>")]
pub struct ToneCurve {
    points: Vec<(f64, f64)>,
}

impl ToneCurve {
    /// The curve of a material that responds exactly as asked: mark equals
    /// burn.
    pub fn identity() -> Self {
        Self {
            points: vec![(0.0, 0.0), (1.0, 1.0)],
        }
    }

    /// A curve through `points`, given as `(burn, mark)` pairs in order of
    /// increasing burn.
    ///
    /// Fails unless the first point is `(0, 0)`, the last is `(1, 1)`, burn
    /// strictly increases and mark never decreases.
    pub fn from_points(points: impl IntoIterator<Item = (f64, f64)>) -> Result<Self> {
        let points: Vec<(f64, f64)> = points.into_iter().collect();
        let mut problems = Problems::new();

        let in_range = |value: f64| value.is_finite() && (0.0..=1.0).contains(&value);
        for (index, &(burn, mark)) in points.iter().enumerate() {
            problems.scope(&format!("points[{index}]"), |p| {
                p.require(in_range(burn), "burn", "must be between 0 and 1");
                p.require(in_range(mark), "mark", "must be between 0 and 1");
            });
        }
        if problems.is_empty() {
            problems.require(points.len() >= 2, "points", "must have at least two points");
            problems.require(
                points.first() == Some(&(0.0, 0.0)),
                "points",
                "must start at (0, 0)",
            );
            problems.require(
                points.last() == Some(&(1.0, 1.0)),
                "points",
                "must end at (1, 1)",
            );
            for (index, pair) in points.windows(2).enumerate() {
                let ((burn_a, mark_a), (burn_b, mark_b)) = (pair[0], pair[1]);
                problems.scope(&format!("points[{}]", index + 1), |p| {
                    p.require(
                        burn_b > burn_a,
                        "burn",
                        "must be greater than the point before",
                    );
                    p.require(
                        mark_b >= mark_a,
                        "mark",
                        "must not be less than the point before",
                    );
                });
            }
        }
        problems.finish("tone curve")?;
        Ok(Self { points })
    }

    /// The points of the curve as `(burn, mark)` pairs.
    pub fn points(&self) -> &[(f64, f64)] {
        &self.points
    }

    /// Whether this is the identity curve.
    pub fn is_identity(&self) -> bool {
        self.points.iter().all(|&(burn, mark)| burn == mark)
    }

    /// The mark that asking for `burn` yields. `burn` is clamped to 0..=1.
    pub fn response(&self, burn: f64) -> f64 {
        let burn = burn.clamp(0.0, 1.0);
        // The first point whose burn is not below the request; the point at
        // burn 1 always qualifies.
        let upper = self
            .points
            .partition_point(|&(point_burn, _)| point_burn < burn);
        let (burn_b, mark_b) = self.points[upper];
        if upper == 0 {
            return mark_b;
        }
        let (burn_a, mark_a) = self.points[upper - 1];
        mark_a + (burn - burn_a) / (burn_b - burn_a) * (mark_b - mark_a)
    }

    /// The burn to ask for so that the material shows `mark`: the smallest
    /// burn whose response reaches it. `mark` is clamped to 0..=1.
    ///
    /// On a flat stretch of the curve many burns give the same mark; the
    /// smallest is returned so no energy is spent beyond saturation.
    pub fn burn_for(&self, mark: f64) -> f64 {
        let mark = mark.clamp(0.0, 1.0);
        // The first point whose mark reaches the request; the point at mark 1
        // always qualifies.
        let upper = self
            .points
            .partition_point(|&(_, point_mark)| point_mark < mark);
        let (burn_b, mark_b) = self.points[upper];
        if upper == 0 {
            return burn_b;
        }
        let (burn_a, mark_a) = self.points[upper - 1];
        // mark_a < mark <= mark_b, so the divisor is positive.
        burn_a + (mark - mark_a) / (mark_b - mark_a) * (burn_b - burn_a)
    }

    /// Dot gain at the mid-tone: how much stronger than asked a 50% burn
    /// comes out, `response(0.5) - 0.5`. Positive when mid-tones darken, zero
    /// for the identity curve.
    ///
    /// This is the print trade's tone value increase at 50%, and it is the
    /// single "dot-gain value" the brief speaks of.
    pub fn dot_gain(&self) -> f64 {
        self.response(0.5) - 0.5
    }
}

/// The default curve is the identity.
impl Default for ToneCurve {
    fn default() -> Self {
        Self::identity()
    }
}

impl TryFrom<Vec<(f64, f64)>> for ToneCurve {
    type Error = crate::error::Error;

    fn try_from(points: Vec<(f64, f64)>) -> Result<Self> {
        Self::from_points(points)
    }
}

impl From<ToneCurve> for Vec<(f64, f64)> {
    fn from(curve: ToneCurve) -> Self {
        curve.points
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    fn sample_curves() -> Vec<ToneCurve> {
        vec![
            ToneCurve::identity(),
            ToneCurve::from_points([(0.0, 0.0), (0.5, 0.65), (1.0, 1.0)]).unwrap(),
            ToneCurve::from_points([(0.0, 0.0), (0.25, 0.1), (0.6, 0.9), (1.0, 1.0)]).unwrap(),
            // Flat at both ends: nothing shows below 10%, saturated from 80%.
            ToneCurve::from_points([(0.0, 0.0), (0.1, 0.0), (0.8, 1.0), (1.0, 1.0)]).unwrap(),
        ]
    }

    #[test]
    fn identity() {
        let curve = ToneCurve::identity();
        assert!(curve.is_identity());
        assert_eq!(curve, ToneCurve::default());
        for step in 0..=10 {
            let value = f64::from(step) / 10.0;
            assert!(close(curve.response(value), value));
            assert!(close(curve.burn_for(value), value));
        }
        assert_eq!(curve.dot_gain(), 0.0);
    }

    #[test]
    fn response_interpolates_between_points() {
        let curve = ToneCurve::from_points([(0.0, 0.0), (0.5, 0.65), (1.0, 1.0)]).unwrap();
        assert!(!curve.is_identity());
        assert!(close(curve.response(0.0), 0.0));
        assert!(close(curve.response(0.25), 0.325));
        assert!(close(curve.response(0.5), 0.65));
        assert!(close(curve.response(0.75), 0.825));
        assert!(close(curve.response(1.0), 1.0));
        assert!(close(curve.dot_gain(), 0.15));
    }

    #[test]
    fn inputs_are_clamped() {
        for curve in sample_curves() {
            assert_eq!(curve.response(-1.0), 0.0);
            assert_eq!(curve.response(2.0), 1.0);
            assert_eq!(curve.burn_for(-1.0), 0.0);
            assert!(close(curve.response(curve.burn_for(2.0)), 1.0));
        }
    }

    #[test]
    fn response_never_decreases() {
        for curve in sample_curves() {
            let mut previous = 0.0;
            for step in 0..=1000 {
                let mark = curve.response(f64::from(step) / 1000.0);
                assert!(mark >= previous, "{curve:?} decreases at step {step}");
                assert!((0.0..=1.0).contains(&mark));
                previous = mark;
            }
        }
    }

    #[test]
    fn burn_for_undoes_response() {
        for curve in sample_curves() {
            for step in 0..=1000 {
                let mark = f64::from(step) / 1000.0;
                let burn = curve.burn_for(mark);
                assert!((0.0..=1.0).contains(&burn));
                assert!(
                    close(curve.response(burn), mark),
                    "{curve:?}: burn_for({mark}) = {burn} responds as {}",
                    curve.response(burn)
                );
            }
        }
    }

    #[test]
    fn burn_for_picks_the_smallest_burn_on_a_flat_stretch() {
        let curve =
            ToneCurve::from_points([(0.0, 0.0), (0.1, 0.0), (0.8, 1.0), (1.0, 1.0)]).unwrap();
        // No mark at all: do not fire.
        assert_eq!(curve.burn_for(0.0), 0.0);
        // Full mark is reached at 80%; asking for more wastes energy.
        assert!(close(curve.burn_for(1.0), 0.8));
        assert!(close(curve.burn_for(0.5), 0.45));
        // Anywhere on the saturated stretch responds as fully marked.
        assert_eq!(curve.response(0.9), 1.0);
        assert_eq!(curve.response(0.05), 0.0);
    }

    #[test]
    fn rejects_malformed_curves() {
        let cases: [(&[(f64, f64)], &str); 9] = [
            (&[], "at least two points"),
            (&[(0.0, 0.0)], "at least two points"),
            (&[(0.1, 0.0), (1.0, 1.0)], "must start at (0, 0)"),
            (&[(0.0, 0.1), (1.0, 1.0)], "must start at (0, 0)"),
            (&[(0.0, 0.0), (1.0, 0.9)], "must end at (1, 1)"),
            (
                &[(0.0, 0.0), (0.5, 0.5), (0.5, 0.6), (1.0, 1.0)],
                "greater than the point before",
            ),
            (
                &[(0.0, 0.0), (0.5, 0.7), (0.6, 0.6), (1.0, 1.0)],
                "not be less than the point",
            ),
            (&[(0.0, 0.0), (0.5, 1.2), (1.0, 1.0)], "between 0 and 1"),
            (
                &[(0.0, 0.0), (f64::NAN, 0.5), (1.0, 1.0)],
                "between 0 and 1",
            ),
        ];
        for (points, expected) in cases {
            let error = ToneCurve::from_points(points.iter().copied()).unwrap_err();
            assert!(
                error.to_string().contains(expected),
                "{points:?} gave: {error}"
            );
        }
    }

    #[test]
    fn serializes_as_pairs_and_validates_on_the_way_in() {
        let curve = ToneCurve::from_points([(0.0, 0.0), (0.5, 0.65), (1.0, 1.0)]).unwrap();
        let text = serde_json::to_string(&curve).unwrap();
        assert_eq!(text, "[[0.0,0.0],[0.5,0.65],[1.0,1.0]]");
        assert_eq!(serde_json::from_str::<ToneCurve>(&text).unwrap(), curve);
        assert_eq!(curve.points().len(), 3);
        assert!(serde_json::from_str::<ToneCurve>("[[0.0,0.0],[1.0,0.5]]").is_err());
        assert!(serde_json::from_str::<ToneCurve>("[]").is_err());
    }
}
