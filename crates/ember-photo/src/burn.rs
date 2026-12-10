//! From the picture to what the laser is asked for.
//!
//! The tone chain of [`ember_core::tone`] has three quantities, and this is
//! where a photo passes from the first to the last:
//!
//! 1. **luminance**, the picture, becomes **mark**, how strongly the
//!    material is to be changed, through
//!    [`BurnResult::mark_for_luminance`]. That is the one place a photo is
//!    inverted for a material that burns light, and this module only chooses
//!    which burn result to hand it ([`Inversion`]).
//! 2. **mark** becomes **burn**, what the laser is asked for, through the
//!    material's measured [`ToneCurve`]: [`ToneCurve::burn_for`] gives the
//!    burn that will come out as the mark that is wanted. This is dot-gain
//!    compensation. A burned dot is larger than a pixel, so mid-tones come
//!    out stronger than asked, and the curve asks for less by as much as
//!    the calibration card showed.
//!
//! A pixel that is not covered by the picture gets no mark and so no burn,
//! on any material: the laser leaves it alone.

use serde::{Deserialize, Serialize};

use ember_core::error::{Error, Result};
use ember_core::material::BurnResult;
use ember_core::raster::{GrayImage, LinearImage, Raster};
use ember_core::tone::ToneCurve;

use crate::resample::Sampled;
use crate::threads;

/// Whether the photo is inverted before it is burned: the automatic choice
/// from the material, or the owner's own (brief section 4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Inversion {
    /// As the material needs: inverted where a burn comes out lighter than
    /// the material, so that the bright parts of the picture are the parts
    /// that are burned.
    #[default]
    Auto,
    /// Inverted, whatever the material: the bright parts are burned.
    On,
    /// Not inverted, whatever the material: the dark parts are burned.
    Off,
}

impl Inversion {
    /// Every choice.
    pub const ALL: [Inversion; 3] = [Inversion::Auto, Inversion::On, Inversion::Off];

    /// The name used in files and on the command line.
    pub const fn label(self) -> &'static str {
        match self {
            Inversion::Auto => "auto",
            Inversion::On => "on",
            Inversion::Off => "off",
        }
    }

    /// The burn result the picture is prepared for: the material's own
    /// under [`Inversion::Auto`], and otherwise the one that gives what was
    /// asked for.
    pub const fn burn_result(self, material: BurnResult) -> BurnResult {
        match self {
            Inversion::Auto => material,
            Inversion::On => BurnResult::Light,
            Inversion::Off => BurnResult::Dark,
        }
    }

    /// Whether the photo ends up inverted on a material that burns as
    /// `material` does.
    pub const fn inverts(self, material: BurnResult) -> bool {
        self.burn_result(material).inverts_photo()
    }
}

/// The burn to ask of the laser at every pixel of a picture on a grid, from
/// 0 (off) to 1 (every dot, or full power).
///
/// `material` is how the material burns; `inversion` is the owner's say over
/// it; `curve` is the material's measured tone curve, or `None` to ask for
/// exactly the mark that is wanted.
pub fn burn(
    sampled: &Sampled,
    material: BurnResult,
    inversion: Inversion,
    curve: Option<&ToneCurve>,
) -> LinearImage {
    burn_on(sampled, material, inversion, curve, threads::available())
}

/// [`burn`] on a stated number of threads. The result is the same for any
/// number.
pub(crate) fn burn_on(
    sampled: &Sampled,
    material: BurnResult,
    inversion: Inversion,
    curve: Option<&ToneCurve>,
    threads: usize,
) -> LinearImage {
    let result = inversion.burn_result(material);
    // The identity asks for the mark itself; there is nothing to look up.
    let curve = curve.filter(|curve| !curve.is_identity());
    let size = sampled.size();
    let width = size.width as usize;
    let luminance = sampled.luminance().as_slice();
    let coverage = sampled.coverage().map(LinearImage::as_slice);
    let mut burn = vec![0.0f32; luminance.len()];
    threads::each_band(&mut burn, width, threads, |first_row, band| {
        let start = first_row * width;
        for (offset, burn) in band.iter_mut().enumerate() {
            let index = start + offset;
            let mut mark = result.mark_for_luminance(f64::from(luminance[index]));
            if let Some(coverage) = coverage {
                mark *= f64::from(coverage[index]);
            }
            *burn = match curve {
                Some(curve) => curve.burn_for(mark),
                None => mark,
            } as f32;
        }
    });
    Raster::from_vec(size.width, size.height, burn)
        .expect("as many pixels as the picture it was made from")
}

/// The burn asked for at every pixel as the power of the laser, for a
/// material and settings where power gives real tone (mainly wood): 0 for
/// off, 255 for the full power set for the layer, rounded to the nearest
/// level. This is the grayscale output that stands beside dithering (brief
/// section 4.2).
///
/// ```
/// use ember_core::raster::Raster;
/// use ember_photo::burn::power;
///
/// let burn = Raster::from_vec(3, 1, vec![0.0f32, 0.5, 1.0])?;
/// assert_eq!(power(&burn).as_slice(), &[0, 128, 255]);
/// # Ok::<(), ember_core::Error>(())
/// ```
pub fn power(burn: &LinearImage) -> GrayImage {
    burn.map(|&value| {
        // Kept to 0..=255; anything that is not a number is no power.
        if value > 0.0 {
            (value.min(1.0) * 255.0 + 0.5) as u8
        } else {
            0
        }
    })
}

/// How many points a curve made from a single dot-gain figure has.
const DOT_GAIN_POINTS: u32 = 33;

/// The largest dot gain, or loss, a curve can be made from: beyond a
/// quarter the curve would turn back on itself.
pub const MAX_DOT_GAIN: f64 = 0.25;

/// The tone curve of a material of which only the dot gain is known: how
/// much stronger than asked a half-tone comes out, as
/// [`ToneCurve::dot_gain`] defines it. A material that turns a 50% burn into
/// a 65% mark has a dot gain of 0.15.
///
/// The gain is spread over the tones the way the print trade spreads it
/// when a single figure is all there is: largest in the middle, falling
/// away evenly to nothing at no burn and at full burn (`4 * gain * burn *
/// (1 - burn)`). A measured curve from the grey-ramp calibration card is
/// better and replaces it.
///
/// Fails unless the gain is from -0.25 to 0.25.
///
/// ```
/// use ember_photo::burn::dot_gain_curve;
///
/// let curve = dot_gain_curve(0.15)?;
/// assert!((curve.dot_gain() - 0.15).abs() < 1e-12);
/// // To get a true mid-tone, the laser is asked for less than half.
/// assert!(curve.burn_for(0.5) < 0.4);
/// # Ok::<(), ember_core::Error>(())
/// ```
pub fn dot_gain_curve(gain: f64) -> Result<ToneCurve> {
    if !(gain.is_finite() && gain.abs() <= MAX_DOT_GAIN) {
        return Err(Error::invalid(
            "dot gain",
            "",
            format!("must be from -{MAX_DOT_GAIN} to {MAX_DOT_GAIN}"),
        ));
    }
    if gain == 0.0 {
        return Ok(ToneCurve::identity());
    }
    let last = DOT_GAIN_POINTS - 1;
    ToneCurve::from_points((0..=last).map(|step| {
        if step == last {
            // Exactly, whatever the arithmetic below would round to.
            return (1.0, 1.0);
        }
        let burn = f64::from(step) / f64::from(last);
        let mark = burn + 4.0 * gain * burn * (1.0 - burn);
        (burn, mark.clamp(0.0, 1.0))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sampled(values: &[f32], coverage: Option<&[f32]>) -> Sampled {
        let plane = |values: &[f32]| Raster::from_vec(values.len() as u32, 1, values.to_vec());
        Sampled::new(
            plane(values).unwrap(),
            coverage.map(|coverage| plane(coverage).unwrap()),
            0.08,
        )
        .unwrap()
    }

    #[test]
    fn the_dark_parts_are_burned_on_a_material_that_burns_dark() {
        let picture = sampled(&[0.0, 0.25, 0.5, 1.0], None);
        let burned = burn(&picture, BurnResult::Dark, Inversion::Auto, None);
        assert_eq!(burned.as_slice(), &[1.0, 0.75, 0.5, 0.0]);
    }

    #[test]
    fn the_bright_parts_are_burned_on_a_material_that_burns_light() {
        let picture = sampled(&[0.0, 0.25, 0.5, 1.0], None);
        let burned = burn(&picture, BurnResult::Light, Inversion::Auto, None);
        assert_eq!(burned.as_slice(), &[0.0, 0.25, 0.5, 1.0]);
    }

    #[test]
    fn the_owner_can_overrule_the_material() {
        let picture = sampled(&[0.0, 0.25, 1.0], None);
        for material in BurnResult::ALL {
            let on = burn(&picture, material, Inversion::On, None);
            assert_eq!(on.as_slice(), &[0.0, 0.25, 1.0], "{material}");
            let off = burn(&picture, material, Inversion::Off, None);
            assert_eq!(off.as_slice(), &[1.0, 0.75, 0.0], "{material}");
            assert!(Inversion::On.inverts(material));
            assert!(!Inversion::Off.inverts(material));
            assert_eq!(Inversion::Auto.inverts(material), material.inverts_photo());
            assert_eq!(Inversion::Auto.burn_result(material), material);
        }
        assert_eq!(Inversion::default(), Inversion::Auto);
    }

    #[test]
    fn what_is_not_covered_is_never_burned() {
        // Black and white pixels: covered, half covered and blank.
        let picture = sampled(
            &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            Some(&[1.0, 0.5, 0.0, 1.0, 0.5, 0.0]),
        );
        let on_wood = burn(&picture, BurnResult::Dark, Inversion::Auto, None);
        assert_eq!(on_wood.as_slice(), &[1.0, 0.5, 0.0, 0.0, 0.0, 0.0]);
        let on_slate = burn(&picture, BurnResult::Light, Inversion::Auto, None);
        assert_eq!(on_slate.as_slice(), &[0.0, 0.0, 0.0, 1.0, 0.5, 0.0]);
    }

    #[test]
    fn the_tone_curve_asks_for_the_burn_that_gives_the_mark() {
        // A card on which the 50% patch came out as strong as a 65% one,
        // and nothing showed below 10%.
        let curve =
            ToneCurve::from_points([(0.0, 0.0), (0.1, 0.0), (0.5, 0.65), (1.0, 1.0)]).unwrap();
        let values: Vec<f32> = (0..=20).map(|step| step as f32 / 20.0).collect();
        let picture = sampled(&values, None);
        let burned = burn(&picture, BurnResult::Light, Inversion::Auto, Some(&curve));
        for (&value, &burn) in values.iter().zip(burned.as_slice()) {
            assert_eq!(
                burn,
                curve.burn_for(f64::from(value)) as f32,
                "mark {value}"
            );
            // And burned so, the material shows the mark that was wanted.
            assert!((curve.response(f64::from(burn)) - f64::from(value)).abs() < 1e-6);
        }
        // No mark is no burn, even where the curve has a dead start.
        assert_eq!(burned.as_slice()[0], 0.0);
        // The faintest mark needs more than the dead start.
        assert!(burned.as_slice()[1] > 0.1);

        // The identity curve, or none, asks for the mark itself.
        let plain = burn(&picture, BurnResult::Light, Inversion::Auto, None);
        let identity = ToneCurve::identity();
        assert_eq!(
            burn(
                &picture,
                BurnResult::Light,
                Inversion::Auto,
                Some(&identity)
            ),
            plain
        );
        assert_eq!(plain.as_slice(), values.as_slice());
    }

    #[test]
    fn a_curve_from_a_dot_gain_has_that_dot_gain() {
        for gain in [0.05, 0.15, 0.25, -0.1, -0.25] {
            let curve = dot_gain_curve(gain).unwrap();
            assert!((curve.dot_gain() - gain).abs() < 1e-12, "{gain}");
            assert_eq!(curve.response(0.0), 0.0);
            assert_eq!(curve.response(1.0), 1.0);
            // The gain is largest in the middle and the same either side.
            let quarter = curve.response(0.25) - 0.25;
            let three_quarters = curve.response(0.75) - 0.75;
            assert!((quarter - 0.75 * gain).abs() < 1e-12, "{gain}: {quarter}");
            assert!((quarter - three_quarters).abs() < 1e-12);
            // Compensated, a mid-tone is asked for less (or, for a loss,
            // more), and comes out a mid-tone.
            let asked = curve.burn_for(0.5);
            assert_eq!(asked < 0.5, gain > 0.0, "{gain}");
            assert!((curve.response(asked) - 0.5).abs() < 1e-12);
        }
        assert!(dot_gain_curve(0.0).unwrap().is_identity());
        for bad in [0.26, -0.3, f64::NAN, f64::INFINITY] {
            let error = dot_gain_curve(bad).unwrap_err();
            assert!(
                error.to_string().contains("must be from -0.25 to 0.25"),
                "{error}"
            );
        }
    }

    #[test]
    fn the_burn_is_the_same_on_any_number_of_threads() {
        let luminance = Raster::from_fn(400, 300, |x, y| ((x * 3 + y * 7) % 97) as f32 / 96.0);
        let coverage = Raster::from_fn(400, 300, |x, y| ((x + y) % 4) as f32 / 3.0);
        let picture = Sampled::new(luminance.unwrap(), Some(coverage.unwrap()), 0.08).unwrap();
        let curve = dot_gain_curve(0.2).unwrap();
        let one = burn_on(&picture, BurnResult::Dark, Inversion::Auto, Some(&curve), 1);
        let many = burn_on(&picture, BurnResult::Dark, Inversion::Auto, Some(&curve), 7);
        assert_eq!(one, many);
        assert!(one.as_slice().iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn inversion_is_written_in_lower_case() {
        for inversion in Inversion::ALL {
            let text = format!("\"{}\"", inversion.label());
            assert_eq!(serde_json::to_string(&inversion).unwrap(), text);
            assert_eq!(serde_json::from_str::<Inversion>(&text).unwrap(), inversion);
        }
        assert!(serde_json::from_str::<Inversion>("\"maybe\"").is_err());
    }
}
