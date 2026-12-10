//! Thresholding: deciding which pixels are ink.
//!
//! Three ways, as brief section 4.1 lists them:
//!
//! - [`Threshold::Auto`] finds one level for the whole picture, between its
//!   darker and its lighter part (Otsu, "A threshold selection method from
//!   gray-level histograms", 1979).
//! - [`Threshold::Level`] is a level a person chose, for the slider of a
//!   live preview.
//! - [`Threshold::Adaptive`] sets the level pixel by pixel from the tones
//!   around it, for a line drawing in uneven light (Sauvola and Pietikäinen,
//!   "Adaptive document image binarization", 2000).
//!
//! All of them work on [`Source::lightness`] and all return a
//! [`crate::field::Field`], which keeps where between two pixels the edge
//! falls. A preview is the field's bitmap, [`crate::field::Field::mask`].

use serde::{Deserialize, Serialize};

use ember_core::error::{Error, Result};
use ember_core::raster::Raster;

use crate::field::Field;
use crate::source::{Ink, Lightness, Source};

/// How ink is told from paper.
///
/// In JSON the way is named by a `method` key, and each takes exactly its
/// own keys: `{ "method": "auto" }`, `{ "method": "level", "level": 0.5 }`,
/// `{ "method": "adaptive", "radius_px": 24, "sensitivity": 0.3 }`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", try_from = "RawThreshold")]
pub enum Threshold {
    /// One level for the whole picture, found from its tones.
    #[default]
    Auto,
    /// One level for the whole picture, given: a lightness from 0 (black) to
    /// 1 (white). With dark ink, pixels darker than it are ink; with light
    /// ink, pixels lighter than it.
    Level {
        /// The lightness that divides ink from paper.
        level: f64,
    },
    /// A level for each pixel, set from the pixels around it. It follows a
    /// shadow across a page and finds faint lines beside strong ones, but it
    /// is meant for lines: an area of solid ink wider than the window comes
    /// out hollow, because nothing around its middle says it is dark.
    Adaptive {
        /// How far the window reaches from its pixel, in pixels. It should
        /// be several times the width of a line.
        radius_px: u32,
        /// How much darker than its surroundings a pixel has to be, from 0
        /// to 1: lower finds fainter lines and more of the paper's grain.
        sensitivity: f64,
    },
}

/// The names of the ways, as they are written in JSON.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MethodName {
    Auto,
    Level,
    Adaptive,
}

/// A [`Threshold`] as it is read: every key any way may have, so that a key
/// that does not belong to the way named is refused. serde's own reading of
/// a tagged enumeration lets such keys through (the core's `ObjectShape` is
/// read the same way, for the same reason).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawThreshold {
    method: MethodName,
    level: Option<f64>,
    radius_px: Option<u32>,
    sensitivity: Option<f64>,
}

impl TryFrom<RawThreshold> for Threshold {
    type Error = String;

    fn try_from(raw: RawThreshold) -> std::result::Result<Self, String> {
        match raw {
            RawThreshold {
                method: MethodName::Auto,
                level: None,
                radius_px: None,
                sensitivity: None,
            } => Ok(Threshold::Auto),
            RawThreshold {
                method: MethodName::Level,
                level: Some(level),
                radius_px: None,
                sensitivity: None,
            } => Ok(Threshold::Level { level }),
            RawThreshold {
                method: MethodName::Adaptive,
                level: None,
                radius_px: Some(radius_px),
                sensitivity: Some(sensitivity),
            } => Ok(Threshold::Adaptive {
                radius_px,
                sensitivity,
            }),
            RawThreshold { method, .. } => Err(match method {
                MethodName::Auto => "an automatic threshold takes no other keys",
                MethodName::Level => "a threshold at a level takes `level` and no other key",
                MethodName::Adaptive => {
                    "an adaptive threshold takes `radius_px` and `sensitivity` and no other key"
                }
            }
            .to_owned()),
        }
    }
}

impl Threshold {
    /// The sensitivity an adaptive threshold starts from.
    pub const DEFAULT_SENSITIVITY: f64 = 0.3;

    /// An adaptive threshold with a window suited to a picture of `width`
    /// by `height` pixels: a sixteenth of the shorter side each way, and
    /// between 8 and 128 pixels.
    pub fn adaptive_for(width: u32, height: u32) -> Self {
        Threshold::Adaptive {
            radius_px: (width.min(height) / 16).clamp(8, 128),
            sensitivity: Self::DEFAULT_SENSITIVITY,
        }
    }

    fn validate(&self) -> Result<()> {
        match *self {
            Threshold::Auto => Ok(()),
            Threshold::Level { level } => {
                if level.is_finite() && level > 0.0 && level < 1.0 {
                    Ok(())
                } else {
                    Err(Error::invalid(
                        "threshold",
                        "level",
                        format!("{level} is not between 0 (black) and 1 (white)"),
                    ))
                }
            }
            Threshold::Adaptive {
                radius_px,
                sensitivity,
            } => {
                let mut problems = ember_core::error::Problems::new();
                problems.require(radius_px >= 1, "radius_px", "must be at least 1");
                problems.require(
                    sensitivity.is_finite() && (0.0..=1.0).contains(&sensitivity),
                    "sensitivity",
                    "must be between 0 and 1",
                );
                problems.finish("threshold")
            }
        }
    }
}

/// A picture divided into ink and paper.
#[derive(Debug, Clone, PartialEq)]
pub struct Thresholded {
    /// Where the ink is, and where its edge falls.
    pub field: Field,
    /// The lightness that divides ink from paper, when one level was used
    /// for the whole picture; `None` for an adaptive threshold.
    pub level: Option<f64>,
}

/// Divides `source` into ink and paper.
pub fn threshold(source: &Source, method: Threshold) -> Result<Thresholded> {
    method.validate()?;
    let lightness = source.lightness();
    Ok(match method {
        Threshold::Auto => {
            let level = otsu(&lightness);
            Thresholded {
                field: at_level(&lightness, level, source.ink()),
                level: Some(level),
            }
        }
        Threshold::Level { level } => Thresholded {
            field: at_level(&lightness, level, source.ink()),
            level: Some(level),
        },
        Threshold::Adaptive {
            radius_px,
            sensitivity,
        } => Thresholded {
            field: adaptive(&lightness, source.ink(), radius_px, sensitivity),
            level: None,
        },
    })
}

/// The field of a picture divided at one level of lightness.
pub fn at_level(lightness: &Lightness, level: f64, ink: Ink) -> Field {
    let level = level as f32;
    Field::from_values(match ink {
        Ink::Dark => lightness.map(|&value| level - value),
        Ink::Light => lightness.map(|&value| value - level),
    })
}

/// The number of tones a histogram tells apart: the codes of an 8-bit file.
const BINS: usize = 256;

fn histogram(lightness: &Lightness) -> [f64; BINS] {
    let mut counts = [0u64; BINS];
    for &value in lightness.as_slice() {
        // The cast saturates, and takes a NaN to zero.
        let bin = (value * (BINS - 1) as f32 + 0.5) as usize;
        counts[bin.min(BINS - 1)] += 1;
    }
    counts.map(|count| count as f64)
}

/// The level that best divides a picture into a darker and a lighter part:
/// the one for which the two parts differ most from each other and least
/// within themselves (Otsu's method). It is a lightness from 0 to 1.
///
/// The level is put half-way between the two tones it separates, so that for
/// artwork in two flat tones it is their middle, which is where the edge of
/// an anti-aliased shape lies. A picture of one flat tone has nothing to
/// divide and gives 0.5.
pub fn otsu(lightness: &Lightness) -> f64 {
    otsu_levels(lightness, 1)[0]
}

/// The `count` levels that best divide a picture into `count + 1` tones,
/// from the darkest division to the lightest (Otsu's method for several
/// classes). Each is put half-way between the two tones it separates.
///
/// If the picture has too few distinct tones to divide that often, the
/// levels are spread evenly over the tones it has.
///
/// # Panics
///
/// Panics if `count` is zero.
pub fn otsu_levels(lightness: &Lightness, count: usize) -> Vec<f64> {
    assert!(count >= 1, "at least one level must be asked for");
    let counts = histogram(lightness);
    levels_of(&counts, count)
}

fn levels_of(counts: &[f64; BINS], count: usize) -> Vec<f64> {
    let occupied: Vec<usize> = (0..BINS).filter(|&bin| counts[bin] > 0.0).collect();
    let scale = (BINS - 1) as f64;
    if occupied.len() <= count {
        // Fewer tones than divisions: there is no best one. Spread the
        // levels over the range the picture has, or the whole scale.
        let (low, high) = match (occupied.first(), occupied.last()) {
            (Some(&low), Some(&high)) if low < high => (low as f64 / scale, high as f64 / scale),
            _ => (0.0, 1.0),
        };
        return (1..=count)
            .map(|index| low + (high - low) * index as f64 / (count + 1) as f64)
            .collect();
    }

    // Sums of the counts and of the tones below each bin.
    let mut weight = [0.0f64; BINS + 1];
    let mut moment = [0.0f64; BINS + 1];
    for bin in 0..BINS {
        weight[bin + 1] = weight[bin] + counts[bin];
        moment[bin + 1] = moment[bin] + counts[bin] * bin as f64;
    }
    // What a class of the bins from..to adds to the quantity being made as
    // large as possible: its weight times the square of its mean tone.
    let class = |from: usize, to: usize| {
        let w = weight[to] - weight[from];
        let m = moment[to] - moment[from];
        if w > 0.0 { Some(m * m / w) } else { None }
    };

    // best[c][to] is the most that c + 1 classes covering bins 0..to can
    // add, and cut[c][to] where the last of them begins.
    let classes = count + 1;
    let mut best = vec![vec![f64::NEG_INFINITY; BINS + 1]; classes];
    let mut cut = vec![vec![0usize; BINS + 1]; classes];
    for (to, slot) in best[0].iter_mut().enumerate().skip(1) {
        if let Some(value) = class(0, to) {
            *slot = value;
        }
    }
    for c in 1..classes {
        for to in (c + 1)..=BINS {
            for from in c..to {
                let before = best[c - 1][from];
                if before == f64::NEG_INFINITY {
                    continue;
                }
                if let Some(value) = class(from, to) {
                    // Strictly greater, so that of equal divisions the
                    // lowest is kept and the result does not depend on how
                    // the search is ordered.
                    if before + value > best[c][to] {
                        best[c][to] = before + value;
                        cut[c][to] = from;
                    }
                }
            }
        }
    }

    // Walk back from the last class to find where each begins.
    let mut cuts = vec![0usize; count];
    let mut to = BINS;
    for c in (1..classes).rev() {
        to = cut[c][to];
        cuts[c - 1] = to;
    }
    cuts.into_iter()
        .map(|cut| {
            // Half-way between the tones on either side of the division.
            let below = (0..cut).rev().find(|&bin| counts[bin] > 0.0);
            let above = (cut..BINS).find(|&bin| counts[bin] > 0.0);
            match (below, above) {
                (Some(below), Some(above)) => (below + above) as f64 / 2.0 / scale,
                // Every class holds a tone, so this is not reached.
                _ => cut as f64 / scale,
            }
        })
        .collect()
}

/// The mean of every pixel's surroundings: the window reaching `radius`
/// pixels each way, cut off at the picture's edge.
fn box_mean(plane: &Raster<f32>, radius: u32) -> Raster<f32> {
    let (width, height) = (plane.width() as usize, plane.height() as usize);
    let radius = radius as usize;

    // Along each row.
    let mut across = vec![0.0f64; width * height];
    for (row, out) in plane.rows().zip(across.chunks_exact_mut(width)) {
        let mut sum = 0.0f64;
        // The window of the first pixel.
        for &value in row.iter().take(radius.min(width - 1) + 1) {
            sum += f64::from(value);
        }
        for x in 0..width {
            let from = x.saturating_sub(radius);
            let to = (x + radius).min(width - 1);
            out[x] = sum / (to - from + 1) as f64;
            // Move the window one pixel to the right.
            if x + radius + 1 < width {
                sum += f64::from(row[x + radius + 1]);
            }
            if x >= radius {
                sum -= f64::from(row[x - radius]);
            }
        }
    }

    // Down each column, a whole row of sums at a time.
    let mut result = vec![0.0f32; width * height];
    let mut sums = vec![0.0f64; width];
    let add = |sums: &mut [f64], row: usize, sign: f64| {
        for (sum, &value) in sums.iter_mut().zip(&across[row * width..(row + 1) * width]) {
            *sum += sign * value;
        }
    };
    for row in 0..=radius.min(height - 1) {
        add(&mut sums, row, 1.0);
    }
    for y in 0..height {
        let from = y.saturating_sub(radius);
        let to = (y + radius).min(height - 1);
        let count = (to - from + 1) as f64;
        for (out, &sum) in result[y * width..(y + 1) * width].iter_mut().zip(&sums) {
            *out = (sum / count) as f32;
        }
        if y + radius + 1 < height {
            add(&mut sums, y + radius + 1, 1.0);
        }
        if y >= radius {
            add(&mut sums, y - radius, -1.0);
        }
    }
    Raster::from_vec(plane.width(), plane.height(), result)
        .expect("a mean has the size of the plane it was taken from")
}

/// The spread of tones Sauvola's formula measures against: the most a
/// window of values from 0 to 1 can have.
const FULL_SPREAD: f32 = 0.5;

/// The field of a picture divided pixel by pixel (Sauvola's method): a pixel
/// is ink when it is darker than `mean * (1 + sensitivity * (spread /
/// FULL_SPREAD - 1))` of the window around it. Where the window is flat the
/// level sits well below the paper; where it holds both ink and paper the
/// level rises towards their mean.
fn adaptive(lightness: &Lightness, ink: Ink, radius: u32, sensitivity: f64) -> Field {
    // Light ink is dark ink in the negative.
    let tone = match ink {
        Ink::Dark => lightness.clone(),
        Ink::Light => lightness.map(|&value| 1.0 - value),
    };
    let mean = box_mean(&tone, radius);
    let mean_square = box_mean(&tone.map(|&value| value * value), radius);
    let sensitivity = sensitivity as f32;
    let mut values = tone;
    let planes = mean.as_slice().iter().zip(mean_square.as_slice());
    for (value, (&mean, &mean_square)) in values.as_mut_slice().iter_mut().zip(planes) {
        let spread = (mean_square - mean * mean).max(0.0).sqrt();
        let level = mean * (1.0 + sensitivity * (spread / FULL_SPREAD - 1.0));
        *value = level - *value;
    }
    Field::from_values(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::raster::Picture;

    fn lightness_of(codes: &[u8], width: u32) -> Lightness {
        let height = codes.len() as u32 / width;
        Raster::from_vec(width, height, codes.to_vec())
            .unwrap()
            .map(|&code| f32::from(code) / 255.0)
    }

    #[test]
    fn two_flat_tones_are_divided_at_their_middle() {
        let black_and_white = lightness_of(&[0, 0, 0, 255, 255, 255, 255, 255], 4);
        assert_eq!(otsu(&black_and_white), 0.5);
        // Navy on cream: half-way between the two, wherever they are.
        let navy_on_cream = lightness_of(&[40, 40, 230, 230, 230, 230], 3);
        assert_eq!(otsu(&navy_on_cream), 135.0 / 255.0);
        // And it does not matter which of the two there is more of.
        let mostly_ink = lightness_of(&[40, 40, 40, 40, 40, 230], 3);
        assert_eq!(otsu(&mostly_ink), 135.0 / 255.0);
    }

    #[test]
    fn a_flat_picture_has_nothing_to_divide() {
        assert_eq!(otsu(&lightness_of(&[200; 6], 3)), 0.5);
        assert_eq!(
            otsu_levels(&lightness_of(&[200; 6], 3), 3),
            [0.25, 0.5, 0.75]
        );
        // Two tones cannot be divided three ways: the levels are spread
        // between them.
        let two = lightness_of(&[0, 0, 255, 255], 2);
        assert_eq!(otsu_levels(&two, 3), [0.25, 0.5, 0.75]);
    }

    #[test]
    fn two_humps_are_divided_between_them() {
        // A dark hump round 50 and a light one round 200, with a few
        // anti-aliased pixels between.
        let mut codes = Vec::new();
        for offset in 0..21u8 {
            codes.extend(std::iter::repeat_n(40 + offset, 30));
            codes.extend(std::iter::repeat_n(190 + offset, 100));
        }
        codes.extend([70, 90, 110, 130, 150, 170]);
        let width = 9;
        codes.truncate(codes.len() / width * width);
        let level = otsu(&lightness_of(&codes, width as u32)) * 255.0;
        assert!((100.0..150.0).contains(&level), "{level}");
    }

    #[test]
    fn several_tones_are_divided_between_each_pair() {
        // White, light grey, dark grey and black, in unequal amounts.
        let mut codes = vec![255u8; 40];
        codes.extend([170u8; 24]);
        codes.extend([85u8; 12]);
        codes.extend([0u8; 20]);
        let lightness = lightness_of(&codes, 8);
        let levels: Vec<f64> = otsu_levels(&lightness, 3)
            .into_iter()
            .map(|level| level * 255.0)
            .collect();
        assert_eq!(levels, [42.5, 127.5, 212.5]);
        // Two levels for four tones put the two closest tones together.
        let two = otsu_levels(&lightness, 2);
        assert_eq!(two.len(), 2);
        assert!(two[0] < two[1]);
    }

    #[test]
    fn a_level_divides_by_lightness_whichever_the_ink() {
        let picture = Picture::Gray8(Raster::from_vec(4, 1, vec![0, 100, 150, 255]).unwrap());
        let dark = threshold(
            &Source::new(&picture, Ink::Dark),
            Threshold::Level { level: 0.5 },
        )
        .unwrap();
        assert_eq!(dark.level, Some(0.5));
        assert_eq!(dark.field.mask().as_slice(), &[true, true, false, false]);
        let light = threshold(
            &Source::new(&picture, Ink::Light),
            Threshold::Level { level: 0.5 },
        )
        .unwrap();
        assert_eq!(light.field.mask().as_slice(), &[false, false, true, true]);
        // The field says how far from the level each pixel is.
        assert!((dark.field.values()[(0, 0)] - 0.5).abs() < 1e-4);
        assert!((dark.field.values()[(3, 0)] + 0.5).abs() < 1e-4);
    }

    #[test]
    fn the_automatic_level_is_reported() {
        let picture = Picture::Gray8(Raster::from_vec(4, 1, vec![10, 10, 240, 240]).unwrap());
        let result = threshold(&Source::new(&picture, Ink::Dark), Threshold::Auto).unwrap();
        assert_eq!(result.level, Some(125.0 / 255.0));
        assert_eq!(result.field.mask().as_slice(), &[true, true, false, false]);
    }

    #[test]
    fn levels_and_windows_are_checked() {
        let picture = Picture::Gray8(Raster::new(4, 4, 128u8).unwrap());
        let source = Source::new(&picture, Ink::Dark);
        for level in [0.0, 1.0, -0.2, 1.5, f64::NAN] {
            let error = threshold(&source, Threshold::Level { level }).unwrap_err();
            assert_eq!(error.problems()[0].field, "level", "{level}");
        }
        let error = threshold(
            &source,
            Threshold::Adaptive {
                radius_px: 0,
                sensitivity: 2.0,
            },
        )
        .unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["radius_px", "sensitivity"]);
    }

    #[test]
    fn the_mean_of_a_window_stops_at_the_edge() {
        let plane = Raster::from_fn(5, 4, |x, y| (x + 10 * y) as f32).unwrap();
        for radius in [1u32, 2, 7] {
            let mean = box_mean(&plane, radius);
            for y in 0..4i64 {
                for x in 0..5i64 {
                    let r = i64::from(radius);
                    let (mut sum, mut count) = (0.0f64, 0.0f64);
                    for wy in (y - r).max(0)..=(y + r).min(3) {
                        for wx in (x - r).max(0)..=(x + r).min(4) {
                            sum += f64::from(plane[(wx as u32, wy as u32)]);
                            count += 1.0;
                        }
                    }
                    let expected = (sum / count) as f32;
                    assert!(
                        (mean[(x as u32, y as u32)] - expected).abs() < 1e-4,
                        "radius {radius} at ({x}, {y})"
                    );
                }
            }
        }
    }

    /// A page with a shadow across it and a thin line down the middle, far
    /// darker at one end than the other.
    fn shadowed_page() -> Picture {
        Picture::Gray8(
            Raster::from_fn(120, 40, |x, _| {
                let paper = 230.0 - 1.2 * x as f32;
                let value =
                    if (58..62).contains(&x) || (10..13).contains(&x) || (100..103).contains(&x) {
                        paper * 0.25
                    } else {
                        paper
                    };
                value as u8
            })
            .unwrap(),
        )
    }

    #[test]
    fn an_adaptive_threshold_follows_a_shadow() {
        let source = Source::new(&shadowed_page(), Ink::Dark);
        // No one level finds all three lines and nothing else: the paper in
        // shadow is darker than the line in the light is... close to.
        let adaptive = threshold(&source, Threshold::adaptive_for(120, 40)).unwrap();
        assert_eq!(adaptive.level, None);
        let mask = adaptive.field.mask();
        for y in [5u32, 20, 35] {
            for (line, x) in [
                (true, 11u32),
                (true, 60),
                (true, 101),
                (false, 30),
                (false, 80),
            ] {
                assert_eq!(mask[(x, y)], line, "({x}, {y})");
            }
        }
        // Only the lines are ink: ten columns of forty rows.
        assert_eq!(adaptive.field.ink_pixels(), 400);
    }

    #[test]
    fn an_adaptive_threshold_works_for_light_ink_too() {
        let negative = match shadowed_page() {
            Picture::Gray8(image) => Picture::Gray8(image.map(|&value| 255 - value)),
            _ => unreachable!(),
        };
        let source = Source::new(&negative, Ink::Light);
        let field = threshold(&source, Threshold::adaptive_for(120, 40))
            .unwrap()
            .field;
        assert!(field.is_ink(60, 20) && field.is_ink(11, 20) && field.is_ink(101, 20));
        assert!(!field.is_ink(30, 20) && !field.is_ink(80, 20));
    }

    #[test]
    fn the_method_reads_as_json() {
        assert_eq!(
            serde_json::to_string(&Threshold::Auto).unwrap(),
            r#"{"method":"auto"}"#
        );
        assert_eq!(
            serde_json::from_str::<Threshold>(r#"{"method":"level","level":0.4}"#).unwrap(),
            Threshold::Level { level: 0.4 }
        );
        assert_eq!(
            serde_json::from_str::<Threshold>(
                r#"{"method":"adaptive","radius_px":20,"sensitivity":0.3}"#
            )
            .unwrap(),
            Threshold::Adaptive {
                radius_px: 20,
                sensitivity: 0.3
            }
        );
        assert!(serde_json::from_str::<Threshold>(r#"{"method":"auto","level":1}"#).is_err());
        assert_eq!(Threshold::default(), Threshold::Auto);
        assert_eq!(
            Threshold::adaptive_for(4000, 3000),
            Threshold::Adaptive {
                radius_px: 128,
                sensitivity: 0.3
            }
        );
    }
}
