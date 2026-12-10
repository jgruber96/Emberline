//! The tone adjustments: exposure, contrast, local contrast and sharpening
//! (brief section 4.2).
//!
//! They work on the picture **in linear light, on the machine grid**: after
//! the one resample, on the very pixels that become laser lines. That is
//! what "sharpening sized to the output resolution" means here. Every size
//! is given in millimetres on the engraved piece and turned into pixels by
//! the grid's pitch, so the same settings give the same look at any line
//! interval, and a preview on a coarser grid shows what that grid can show
//! of it.
//!
//! # In what order
//!
//! 1. **Exposure** multiplies the light, as a camera's exposure does. What
//!    it lifts past white is white.
//! 2. **Local contrast** strengthens each point's difference from its
//!    surroundings, as a ratio: a point twice as bright as what is round it
//!    becomes more than twice as bright. Being a ratio, it does the same in
//!    the shadows as in the highlights.
//! 3. **Contrast** bends the whole tone scale about middle grey, steeper in
//!    the middle and gentler towards black and white, which stay where they
//!    are.
//! 4. **Sharpening** comes last, so that nothing after it blunts it: each
//!    point is moved away from a small blurred copy of the picture
//!    (unsharp masking), in linear light, which is where the blur of a laser
//!    dot does its work and so where it is undone.
//!
//! The material's tone curve is not here: it belongs to the step from
//! picture to burn, in [`crate::burn`].
//!
//! Where a picture is cut out or has blank parts, only what is covered
//! counts as surroundings: a cut-out is sharpened against itself, not
//! against whatever lay behind it.

use serde::{Deserialize, Serialize};

use ember_core::error::{Problems, Result};

use crate::blur::LocalMean;
use crate::resample::Sampled;
use crate::threads;

/// Middle grey, the tone that contrast leaves where it is: 18 per cent of
/// the light of white, the photographer's grey card.
pub const MIDDLE_GREY: f64 = 0.18;

/// The radius sharpening uses when none is given, unless a line of the grid
/// is wider: a tenth of a millimetre, about the width of the laser's spot
/// and of what the eye can make out on the piece.
pub const SHARPEN_RADIUS_MM: f64 = 0.1;

/// The radius local contrast uses unless another is given.
pub const LOCAL_CONTRAST_RADIUS_MM: f64 = 3.0;

/// A blur narrower than this many pixels changes nothing worth the work.
const LEAST_BLUR: f64 = 0.25;

/// A little light added to both sides of a ratio, so that the deepest
/// shadows, where a ratio means nothing, are left alone.
const FLOOR: f32 = 1.0 / 1024.0;

/// The tone adjustments of a photo. See the [module documentation](self).
/// The default changes nothing.
///
/// ```
/// use ember_photo::Tone;
///
/// let tone = Tone { exposure_stops: 0.5, sharpen: 1.0, ..Tone::default() };
/// tone.validate()?;
/// assert!(!tone.is_neutral());
/// assert!(Tone::default().is_neutral());
/// # Ok::<(), ember_core::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Tone {
    /// Exposure, in stops: each stop up doubles the light, each stop down
    /// halves it. From -8 to 8.
    pub exposure_stops: f64,
    /// Contrast: 0 leaves the picture alone, 1 doubles the steepness of the
    /// tone scale at middle grey, -1 halves it. From -2 to 2.
    pub contrast: f64,
    /// Local contrast: 0 leaves the picture alone; 1 squares each point's
    /// ratio to its surroundings; a negative amount evens the picture out.
    /// From -1 to 2.
    pub local_contrast: f64,
    /// How far "surroundings" reach for local contrast, in millimetres on
    /// the piece: the standard deviation of the blur each point is compared
    /// with. Up to 50.
    pub local_contrast_radius_mm: f64,
    /// Sharpening: 0 for none, 1 to double each point's difference from the
    /// blurred picture. From 0 to 5.
    pub sharpen: f64,
    /// The radius of the sharpening, in millimetres on the piece: the
    /// standard deviation of the blur it is measured against. `None` picks
    /// it from the grid ([`Tone::sharpen_radius`]). Up to 5.
    pub sharpen_radius_mm: Option<f64>,
}

impl Default for Tone {
    fn default() -> Self {
        Self {
            exposure_stops: 0.0,
            contrast: 0.0,
            local_contrast: 0.0,
            local_contrast_radius_mm: LOCAL_CONTRAST_RADIUS_MM,
            sharpen: 0.0,
            sharpen_radius_mm: None,
        }
    }
}

impl Tone {
    /// Whether the adjustments change nothing.
    pub fn is_neutral(&self) -> bool {
        self.exposure_stops == 0.0
            && self.contrast == 0.0
            && self.local_contrast == 0.0
            && self.sharpen == 0.0
    }

    /// The radius sharpening works at on a grid of `pitch_mm`, in
    /// millimetres: the one given, or else a tenth of a millimetre
    /// ([`SHARPEN_RADIUS_MM`]), or one line of the grid where lines are
    /// coarser than that. A blur narrower than a line could sharpen nothing.
    pub fn sharpen_radius(&self, pitch_mm: f64) -> f64 {
        self.sharpen_radius_mm
            .unwrap_or_else(|| pitch_mm.max(SHARPEN_RADIUS_MM))
    }

    /// Checks that every adjustment is within its range, listing every
    /// problem found.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        self.collect(&mut problems);
        problems.finish("tone adjustments")
    }

    pub(crate) fn collect(&self, problems: &mut Problems) {
        let mut within = |name: &str, value: f64, low: f64, high: f64| {
            problems.require(
                value.is_finite() && (low..=high).contains(&value),
                name,
                format!("must be from {low} to {high}"),
            );
        };
        within("exposure_stops", self.exposure_stops, -8.0, 8.0);
        within("contrast", self.contrast, -2.0, 2.0);
        within("local_contrast", self.local_contrast, -1.0, 2.0);
        within("sharpen", self.sharpen, 0.0, 5.0);
        let mut radius = |name: &str, value: f64, most: f64| {
            problems.require(
                value.is_finite() && value > 0.0 && value <= most,
                name,
                format!("must be greater than 0 and at most {most}"),
            );
        };
        radius(
            "local_contrast_radius_mm",
            self.local_contrast_radius_mm,
            50.0,
        );
        if let Some(value) = self.sharpen_radius_mm {
            radius("sharpen_radius_mm", value, 5.0);
        }
    }

    /// Applies the adjustments to a picture on a grid, in place.
    ///
    /// Fails, changing nothing, if an adjustment is out of range.
    pub fn apply(&self, sampled: &mut Sampled) -> Result<()> {
        self.apply_on(sampled, threads::available())
    }

    /// [`Tone::apply`] on a stated number of threads. The result is the
    /// same for any number.
    pub(crate) fn apply_on(&self, sampled: &mut Sampled, threads: usize) -> Result<()> {
        self.validate()?;
        let pitch = sampled.pitch_mm();
        if self.exposure_stops != 0.0 {
            let gain = libm::exp2(self.exposure_stops) as f32;
            each_pixel(sampled, threads, |value| (value * gain).min(1.0));
        }
        if self.local_contrast != 0.0 {
            let amount = self.local_contrast;
            against_surroundings(
                sampled,
                self.local_contrast_radius_mm / pitch,
                threads,
                |value, mean| local_contrast(value, mean, amount),
            );
        }
        if self.contrast != 0.0 {
            let curve = Contrast::new(self.contrast);
            each_pixel(sampled, threads, |value| curve.at(value));
        }
        if self.sharpen != 0.0 {
            let amount = self.sharpen as f32;
            against_surroundings(
                sampled,
                self.sharpen_radius(pitch) / pitch,
                threads,
                |value, mean| (value + amount * (value - mean)).clamp(0.0, 1.0),
            );
        }
        Ok(())
    }
}

/// Changes every pixel's luminance by `change`.
fn each_pixel(sampled: &mut Sampled, threads: usize, change: impl Fn(f32) -> f32 + Sync) {
    let width = sampled.size().width as usize;
    let (luminance, _) = sampled.planes_mut();
    threads::each_band(luminance.as_mut_slice(), width, threads, |_, band| {
        for value in band {
            *value = change(*value);
        }
    });
}

/// Changes every pixel's luminance by `change`, which is given the pixel and
/// the local average round it under a bell of standard deviation `sigma`
/// pixels. A bell too narrow to blur anything changes nothing.
fn against_surroundings(
    sampled: &mut Sampled,
    sigma: f64,
    threads: usize,
    change: impl Fn(f32, f32) -> f32 + Sync,
) {
    if sigma.is_nan() || sigma < LEAST_BLUR {
        return;
    }
    let width = sampled.size().width as usize;
    let (luminance, coverage) = sampled.planes_mut();
    // The average is taken of the picture as it is now; the picture is then
    // changed in place, which the average, already taken, does not see.
    let surroundings = LocalMean::new(luminance, coverage, sigma, threads);
    threads::each_band(
        luminance.as_mut_slice(),
        width,
        threads,
        |first_row, band| {
            let mut mean = vec![0.0f32; width];
            let mut scratch = Vec::new();
            for (offset, row) in band.chunks_exact_mut(width).enumerate() {
                surroundings.row(first_row + offset, &mut mean, &mut scratch);
                for (value, &mean) in row.iter_mut().zip(&mean) {
                    *value = change(*value, mean);
                }
            }
        },
    );
}

/// A pixel of luminance `value` whose surroundings average `mean`, with its
/// ratio to them raised to the power `1 + amount`.
fn local_contrast(value: f32, mean: f32, amount: f64) -> f32 {
    let ratio = f64::from(value + FLOOR) / f64::from(mean.max(0.0) + FLOOR);
    (f64::from(value) * libm::pow(ratio, amount)).clamp(0.0, 1.0) as f32
}

/// The contrast curve: an S through black, middle grey and white.
///
/// On the scale of odds, light against dark (`l / (1 - l)`), it is a plain
/// power: the odds of every tone are raised to the same power and scaled so
/// that middle grey keeps its place. Near black that is the photographer's
/// gamma; near white it is the same thing mirrored, a shoulder. The power is
/// the steepness of the curve at middle grey.
struct Contrast {
    power: f64,
    scale: f64,
}

impl Contrast {
    /// The curve for a contrast setting: 0 is no change, each step up
    /// doubles the steepness at middle grey.
    fn new(contrast: f64) -> Self {
        let power = libm::exp2(contrast);
        Self {
            power,
            scale: libm::pow(MIDDLE_GREY / (1.0 - MIDDLE_GREY), power - 1.0),
        }
    }

    fn at(&self, value: f32) -> f32 {
        if value <= 0.0 {
            0.0
        } else if value >= 1.0 {
            1.0
        } else {
            let value = f64::from(value);
            let against = (1.0 - value) / value;
            (1.0 / (1.0 + self.scale * libm::pow(against, self.power))) as f32
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::raster::{LinearImage, Raster};
    use ember_fixtures::ramps;

    fn sampled(width: u32, height: u32, pitch: f64, value: impl FnMut(u32, u32) -> f32) -> Sampled {
        Sampled::new(Raster::from_fn(width, height, value).unwrap(), None, pitch).unwrap()
    }

    /// The fixtures' synthetic photo, in linear light, on a grid.
    fn photo(width: u32, height: u32, pitch: f64) -> Sampled {
        let photo = ramps::synthetic_photo(width, height, 21).unwrap();
        let luminance = ember_core::raster::Picture::Gray8(photo).luminance();
        Sampled::new(luminance, None, pitch).unwrap()
    }

    fn mean(plane: &LinearImage) -> f64 {
        plane.as_slice().iter().map(|&v| f64::from(v)).sum::<f64>() / plane.as_slice().len() as f64
    }

    fn applied(tone: Tone, mut picture: Sampled) -> Sampled {
        tone.apply(&mut picture).unwrap();
        picture
    }

    #[test]
    fn the_default_changes_nothing() {
        let picture = photo(80, 60, 0.08);
        assert!(Tone::default().is_neutral());
        assert_eq!(applied(Tone::default(), picture.clone()), picture);
        // Radii alone do nothing either.
        let radii = Tone {
            local_contrast_radius_mm: 7.0,
            sharpen_radius_mm: Some(0.3),
            ..Tone::default()
        };
        assert!(radii.is_neutral());
        assert_eq!(applied(radii, picture.clone()), picture);
    }

    #[test]
    fn a_stop_of_exposure_doubles_the_light() {
        let values = [0.0f32, 0.01, 0.2, 0.5, 0.6, 1.0];
        let picture = sampled(6, 1, 0.1, |x, _| values[x as usize]);
        let up = applied(
            Tone {
                exposure_stops: 1.0,
                ..Tone::default()
            },
            picture.clone(),
        );
        // Exactly twice, and what passes white is white.
        assert_eq!(up.luminance().as_slice(), &[0.0, 0.02, 0.4, 1.0, 1.0, 1.0]);
        let down = applied(
            Tone {
                exposure_stops: -2.0,
                ..Tone::default()
            },
            picture,
        );
        assert_eq!(
            down.luminance().as_slice(),
            &[0.0, 0.0025, 0.05, 0.125, 0.15, 0.25]
        );
    }

    #[test]
    fn contrast_turns_about_middle_grey_and_keeps_black_and_white() {
        for setting in [-2.0, -1.0, -0.3, 0.5, 1.0, 2.0] {
            let curve = Contrast::new(setting);
            assert_eq!(curve.at(0.0), 0.0);
            assert_eq!(curve.at(1.0), 1.0);
            let grey = MIDDLE_GREY as f32;
            assert!((curve.at(grey) - grey).abs() < 1e-7, "{setting}");
            // The steepness at middle grey is two to the setting.
            let step = 1e-3f32;
            let slope =
                f64::from(curve.at(grey + step) - curve.at(grey - step)) / f64::from(2.0 * step);
            let expected = libm::exp2(setting);
            assert!(
                (slope / expected - 1.0).abs() < 0.01,
                "{setting}: slope {slope}, expected {expected}"
            );
            // It never turns back.
            let mut previous = 0.0;
            for step in 0..=2000 {
                let value = curve.at(step as f32 / 2000.0);
                assert!(value >= previous, "{setting} at step {step}");
                assert!((0.0..=1.0).contains(&value));
                previous = value;
            }
        }
        // More contrast darkens what is below middle grey and brightens
        // what is above it; less does the opposite.
        let more = Contrast::new(1.0);
        assert!(more.at(0.05) < 0.05 && more.at(0.6) > 0.6);
        let less = Contrast::new(-1.0);
        assert!(less.at(0.05) > 0.05 && less.at(0.6) < 0.6);
    }

    #[test]
    fn as_much_contrast_taken_away_undoes_contrast_added() {
        let picture = photo(64, 48, 0.08);
        let more = Tone {
            contrast: 0.8,
            ..Tone::default()
        };
        let less = Tone {
            contrast: -0.8,
            ..Tone::default()
        };
        let back = applied(less, applied(more, picture.clone()));
        let worst = back
            .luminance()
            .as_slice()
            .iter()
            .zip(picture.luminance().as_slice())
            .map(|(&a, &b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(worst < 1e-5, "off by {worst}");
    }

    #[test]
    fn a_flat_picture_has_nothing_to_sharpen_or_set_off() {
        let flat = sampled(50, 40, 0.08, |_, _| 0.3);
        let tone = Tone {
            local_contrast: 1.0,
            sharpen: 3.0,
            ..Tone::default()
        };
        let out = applied(tone, flat);
        for &value in out.luminance().as_slice() {
            assert!((value - 0.3).abs() < 1e-5, "{value}");
        }
    }

    /// A soft edge from dark to light, in every row, half-way across.
    fn soft_edge(width: u32, pitch: f64, softness_mm: f64) -> Sampled {
        sampled(width, 9, pitch, |x, _| {
            let distance = ((f64::from(x) + 0.5) - f64::from(width) / 2.0) * pitch;
            (0.2 + 0.6 / (1.0 + libm::exp(-distance / softness_mm))) as f32
        })
    }

    /// The steepest step between neighbours in the middle row.
    fn steepest(picture: &Sampled) -> f32 {
        picture
            .luminance()
            .row(4)
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .fold(0.0, f32::max)
    }

    #[test]
    fn sharpening_steepens_an_edge_and_keeps_the_light() {
        let edge = soft_edge(200, 0.08, 0.06);
        let tone = Tone {
            sharpen: 1.5,
            ..Tone::default()
        };
        let sharp = applied(tone, edge.clone());
        assert!(steepest(&sharp) > 1.3 * steepest(&edge));
        // It goes a little past the tone on either side of the edge, by the
        // same amount in linear light: a halo.
        let row = sharp.luminance().row(4);
        let (low, high) = row.iter().fold((1.0f32, 0.0f32), |(low, high), &v| {
            (low.min(v), high.max(v))
        });
        assert!(low < 0.2 && high > 0.8, "{low} to {high}");
        assert!(((0.2 - low) - (high - 0.8)).abs() < 2e-3, "{low} to {high}");
        // Far from the edge nothing has changed.
        assert!((row[5] - edge.luminance().row(4)[5]).abs() < 1e-6);
        // What is added on one side is taken on the other.
        assert!((mean(sharp.luminance()) - mean(edge.luminance())).abs() < 1e-4);

        // More sharpening, steeper still.
        let more = applied(
            Tone {
                sharpen: 3.0,
                ..Tone::default()
            },
            edge.clone(),
        );
        assert!(steepest(&more) > steepest(&sharp));
    }

    /// How far from the edge, in millimetres, the halo of a sharpened edge
    /// peaks.
    fn halo_distance_mm(picture: &Sampled) -> f64 {
        let row = picture.luminance().row(4);
        let peak = row
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(index, _)| index)
            .unwrap();
        ((peak as f64 + 0.5) - row.len() as f64 / 2.0) * picture.pitch_mm()
    }

    #[test]
    fn sharpening_is_sized_on_the_piece_not_in_pixels() {
        // The same edge on a grid of 125 lines per cm and on one of 250:
        // with the radius given in millimetres, the halo is as wide on the
        // piece either way, though it is twice as many pixels on the finer
        // grid.
        let tone = Tone {
            sharpen: 2.0,
            sharpen_radius_mm: Some(0.3),
            ..Tone::default()
        };
        let coarse = applied(tone, soft_edge(200, 0.08, 0.1));
        let fine = applied(tone, soft_edge(400, 0.04, 0.1));
        let (coarse, fine) = (halo_distance_mm(&coarse), halo_distance_mm(&fine));
        assert!(coarse > 0.2, "{coarse}");
        assert!(
            (coarse - fine).abs() <= 0.08,
            "{coarse} mm against {fine} mm"
        );

        // Left to itself, the radius is a tenth of a millimetre, or one
        // line where lines are coarser.
        let auto = Tone::default();
        assert_eq!(auto.sharpen_radius(0.08), 0.1);
        assert_eq!(auto.sharpen_radius(1.0 / 30.0), 0.1);
        assert_eq!(auto.sharpen_radius(0.25), 0.25);
        assert_eq!(tone.sharpen_radius(0.25), 0.3);
    }

    #[test]
    fn a_blur_narrower_than_a_quarter_pixel_is_not_attempted() {
        // On a coarse preview grid a fine radius has nothing to work on.
        let edge = soft_edge(60, 2.0, 3.0);
        let tone = Tone {
            sharpen: 4.0,
            sharpen_radius_mm: Some(0.1),
            ..Tone::default()
        };
        assert_eq!(applied(tone, edge.clone()), edge);
    }

    #[test]
    fn local_contrast_sets_each_point_off_from_its_surroundings() {
        // A fine texture on a slow drift of tone.
        let picture = sampled(300, 200, 0.1, |x, y| {
            let drift = 0.25 + 0.3 * (f64::from(x) / 300.0);
            let texture = if (x / 6 + y / 6) % 2 == 0 { 1.15 } else { 0.87 };
            (drift * texture) as f32
        });
        let tone = Tone {
            local_contrast: 1.0,
            local_contrast_radius_mm: 3.0,
            ..Tone::default()
        };
        let out = applied(tone, picture.clone());
        // In the middle, the two tones of the texture are further apart, as
        // a ratio: about the square of what they were.
        let (bright, dark) = (out.luminance()[(150, 100)], out.luminance()[(156, 100)]);
        let (was_bright, was_dark) = (
            picture.luminance()[(150, 100)],
            picture.luminance()[(156, 100)],
        );
        let before = f64::from(was_bright.max(was_dark) / was_bright.min(was_dark));
        let after = f64::from(bright.max(dark) / bright.min(dark));
        assert!(
            (after / (before * before) - 1.0).abs() < 0.05,
            "the ratio {before} became {after}"
        );
        // The slow drift is still there, about as it was.
        let column_mean = |plane: &LinearImage, x0: u32| {
            let mut sum = 0.0;
            for y in 40..160 {
                for x in x0..x0 + 24 {
                    sum += f64::from(plane[(x, y)]);
                }
            }
            sum / (120.0 * 24.0)
        };
        for x0 in [60, 138, 216] {
            let (before, after) = (
                column_mean(picture.luminance(), x0),
                column_mean(out.luminance(), x0),
            );
            assert!(
                (after / before - 1.0).abs() < 0.05,
                "at {x0}: {before} became {after}"
            );
        }

        // A negative amount evens it out.
        let softer = applied(
            Tone {
                local_contrast: -0.5,
                ..tone
            },
            picture.clone(),
        );
        let (bright, dark) = (
            softer.luminance()[(150, 100)],
            softer.luminance()[(156, 100)],
        );
        assert!(f64::from(bright.max(dark) / bright.min(dark)) < before);
    }

    #[test]
    fn local_contrast_does_the_same_in_shadow_and_in_light() {
        // The same texture at a tenth of the light: the ratios come out the
        // same.
        let texture = |x: u32, y: u32| {
            if (x / 5 + y / 5).is_multiple_of(2) {
                1.2f32
            } else {
                0.8
            }
        };
        let bright = sampled(160, 120, 0.1, |x, y| 0.5 * texture(x, y));
        let dim = sampled(160, 120, 0.1, |x, y| 0.05 * texture(x, y));
        let tone = Tone {
            local_contrast: 0.7,
            local_contrast_radius_mm: 2.0,
            ..Tone::default()
        };
        let (bright, dim) = (applied(tone, bright), applied(tone, dim));
        for (x, y) in [(80, 60), (85, 60), (33, 77)] {
            let ratio = f64::from(bright.luminance()[(x, y)]) / f64::from(dim.luminance()[(x, y)]);
            assert!((ratio / 10.0 - 1.0).abs() < 0.02, "({x}, {y}): {ratio}");
        }
    }

    #[test]
    fn a_cut_out_is_adjusted_against_itself_alone() {
        // The same subject twice, cut out the same way, with black stored
        // behind it in one picture and white in the other. What was behind
        // it must make no difference to how it is sharpened or set off.
        let inside = |x: u32, y: u32| (20..100).contains(&x) && (15..65).contains(&y);
        let subject = |x: u32, y: u32| 0.3 + 0.2 * ((x / 4 + y / 4) % 2) as f32;
        let coverage: LinearImage =
            Raster::from_fn(120, 80, |x, y| f32::from(u8::from(inside(x, y)))).unwrap();
        let picture = |behind: f32| {
            let luminance =
                Raster::from_fn(
                    120,
                    80,
                    |x, y| {
                        if inside(x, y) { subject(x, y) } else { behind }
                    },
                );
            Sampled::new(luminance.unwrap(), Some(coverage.clone()), 0.1).unwrap()
        };
        let tone = Tone {
            local_contrast: 0.8,
            local_contrast_radius_mm: 1.5,
            sharpen: 2.0,
            sharpen_radius_mm: Some(0.2),
            ..Tone::default()
        };
        let (on_black, on_white) = (applied(tone, picture(0.0)), applied(tone, picture(1.0)));
        for y in 0..80 {
            for x in 0..120 {
                if inside(x, y) {
                    assert_eq!(
                        on_black.luminance()[(x, y)],
                        on_white.luminance()[(x, y)],
                        "({x}, {y})"
                    );
                }
            }
        }
        // And it was adjusted: the texture is stronger than it was.
        assert!(on_black.luminance()[(60, 40)] != subject(60, 40));
    }

    #[test]
    fn the_adjustments_are_the_same_on_any_number_of_threads() {
        let picture = photo(420, 330, 0.08);
        let tone = Tone {
            exposure_stops: 0.3,
            contrast: 0.5,
            local_contrast: 0.6,
            local_contrast_radius_mm: 2.5,
            sharpen: 1.2,
            sharpen_radius_mm: None,
        };
        let mut one = picture.clone();
        tone.apply_on(&mut one, 1).unwrap();
        for threads in [2, 5, 32] {
            let mut many = picture.clone();
            tone.apply_on(&mut many, threads).unwrap();
            assert_eq!(one, many, "{threads} threads");
        }
        assert_ne!(one, picture);
    }

    #[test]
    fn every_value_stays_a_tone() {
        // Pushed as far as the settings go, nothing leaves 0 to 1.
        let picture = photo(120, 90, 0.08);
        let tone = Tone {
            exposure_stops: 3.0,
            contrast: 2.0,
            local_contrast: 2.0,
            local_contrast_radius_mm: 1.0,
            sharpen: 5.0,
            sharpen_radius_mm: Some(0.4),
        };
        let out = applied(tone, picture);
        assert!(
            out.luminance()
                .as_slice()
                .iter()
                .all(|v| (0.0..=1.0).contains(v))
        );
    }

    #[test]
    fn settings_out_of_range_are_refused_together_and_change_nothing() {
        let tone = Tone {
            exposure_stops: 9.0,
            contrast: f64::NAN,
            local_contrast: -1.5,
            local_contrast_radius_mm: 0.0,
            sharpen: -0.1,
            sharpen_radius_mm: Some(6.0),
        };
        let error = tone.validate().unwrap_err();
        let fields: Vec<&str> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(
            fields,
            [
                "exposure_stops",
                "contrast",
                "local_contrast",
                "sharpen",
                "local_contrast_radius_mm",
                "sharpen_radius_mm"
            ]
        );
        assert!(
            error
                .to_string()
                .contains("exposure_stops: must be from -8 to 8"),
            "{error}"
        );
        let picture = photo(20, 20, 0.08);
        let mut touched = picture.clone();
        assert!(tone.apply(&mut touched).is_err());
        assert_eq!(touched, picture);
        // The ends of each range are allowed.
        let ends = Tone {
            exposure_stops: -8.0,
            contrast: 2.0,
            local_contrast: -1.0,
            local_contrast_radius_mm: 50.0,
            sharpen: 5.0,
            sharpen_radius_mm: Some(5.0),
        };
        ends.validate().unwrap();
    }

    #[test]
    fn json_shape_is_stable() {
        let text = serde_json::to_string(&Tone::default()).unwrap();
        assert_eq!(
            text,
            r#"{"exposure_stops":0.0,"contrast":0.0,"local_contrast":0.0,"local_contrast_radius_mm":3.0,"sharpen":0.0,"sharpen_radius_mm":null}"#
        );
        assert_eq!(
            serde_json::from_str::<Tone>(&text).unwrap(),
            Tone::default()
        );
        // Anything left out has its default; an unknown key is refused.
        let some: Tone =
            serde_json::from_str(r#"{"sharpen":1.5,"sharpen_radius_mm":0.2}"#).unwrap();
        assert_eq!(
            some,
            Tone {
                sharpen: 1.5,
                sharpen_radius_mm: Some(0.2),
                ..Tone::default()
            }
        );
        assert!(serde_json::from_str::<Tone>(r#"{"sharpness":1.5}"#).is_err());
    }
}
