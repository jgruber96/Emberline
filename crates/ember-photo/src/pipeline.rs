//! The whole photo pipeline in one call: from the picture to the raster the
//! laser engraves.
//!
//! ```text
//! picture ── Source ──▶ the one resample ──▶ tone ──▶ burn ──▶ dither, or power
//!            (linear     (frame, warp,       (on the   (inversion,
//!             light)      machine grid)       grid)     tone curve)
//! ```
//!
//! Two things decide what is made. The [`Settings`] are the photo's own:
//! how it is framed, adjusted and dithered. The [`Target`] is what the job
//! says: the line interval, whether the layer is dithered or power
//! modulated, how the material burns and its tone curve. The warp comes from
//! geometry, and is the identity for a flat job.
//!
//! The stages can also be run one at a time ([`crate::resample`],
//! [`crate::tone`], [`crate::burn`], [`crate::dither`]), which is what an
//! interface does to redo only what a changed setting touches.

use serde::{Deserialize, Serialize};

use ember_core::error::{Error, Problems, Result};
use ember_core::geometry::PixelSize;
use ember_core::job::{Job, JobLayer, Operation};
use ember_core::json::Document;
use ember_core::material::BurnResult;
use ember_core::raster::{BurnRaster, Picture};
use ember_core::tone::ToneCurve;
use ember_core::units::LineInterval;
use ember_core::warp::Warp;

use crate::burn::{self, Inversion};
use crate::dither::{self, Dither};
use crate::frame::Frame;
use crate::resample;
use crate::source::Source;
use crate::tone::Tone;

/// The settings of a photo: everything about turning it into dots that is
/// the photo's own and not the job's. The default frames the whole picture,
/// adjusts nothing, inverts as the material needs and dithers with
/// Jarvis-Judice-Ninke.
///
/// It is a document: `emberline.photo-settings`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Settings {
    /// Which part of the picture is engraved, turned which way, and how it
    /// sits on the design page.
    pub frame: Frame,
    /// Exposure, contrast, local contrast and sharpening.
    pub tone: Tone,
    /// Whether the photo is inverted: as the material needs, or as the
    /// owner says.
    pub inversion: Inversion,
    /// How tone is turned into dots, where the layer is dithered.
    pub dither: Dither,
}

impl Settings {
    /// Checks the settings for a picture of `source` pixels, listing every
    /// problem found.
    pub fn validate(&self, source: PixelSize) -> Result<()> {
        let mut problems = Problems::new();
        problems.scope("frame", |p| self.frame.collect(source, p));
        problems.scope("tone", |p| self.tone.collect(p));
        problems.scope("dither", |p| self.dither.collect(p));
        problems.finish("photo settings")
    }
}

impl Document for Settings {
    const FORMAT: &'static str = "emberline.photo-settings";
    const VERSION: u32 = 1;
}

/// What the job says of the raster to be made.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// The line interval: the pitch of the raster. One of those Emberline
    /// offers.
    pub interval: LineInterval,
    /// [`Operation::DitherEngrave`] for dots, or
    /// [`Operation::GrayscaleEngrave`] for power by pixel.
    pub operation: Operation,
    /// Whether a burn comes out lighter or darker than the material.
    pub burn_result: BurnResult,
    /// The material's measured tone curve, from the logbook; `None` to ask
    /// for exactly the mark that is wanted.
    pub tone_curve: Option<ToneCurve>,
}

impl Target {
    /// The target of the one raster layer of `job`. Fails if the job has no
    /// raster layer, or more than one; then [`Target::from_layer`] takes the
    /// layer that is meant.
    pub fn from_job(job: &Job) -> Result<Self> {
        let mut rasters = job
            .layers
            .iter()
            .filter(|layer| layer.operation.is_raster());
        match (rasters.next(), rasters.next()) {
            (Some(layer), None) => Self::from_layer(job, layer),
            (None, _) => Err(Error::invalid(
                "job",
                "layers",
                "has no raster layer for a photo: one must be a dithered or a grayscale engrave",
            )),
            (Some(_), Some(_)) => Err(Error::invalid(
                "job",
                "layers",
                "has more than one raster layer; say which the photo is for",
            )),
        }
    }

    /// The target of one layer of `job`. Fails if the layer is not a raster
    /// layer or has no line interval.
    pub fn from_layer(job: &Job, layer: &JobLayer) -> Result<Self> {
        if !layer.operation.is_raster() {
            return Err(Error::invalid(
                "job",
                "layers",
                format!(
                    "{:?} is a {} layer, which takes no photo",
                    layer.name, layer.operation
                ),
            ));
        }
        let interval = layer.line_interval_mm.ok_or_else(|| {
            Error::invalid(
                "job",
                "layers",
                format!("{:?} has no line interval", layer.name),
            )
        })?;
        Ok(Self {
            interval,
            operation: layer.operation,
            burn_result: job.material.burn_result,
            tone_curve: layer.tone_curve.clone(),
        })
    }
}

/// Makes the raster for the laser from a picture: framed, put on the
/// machine grid through `warp`, adjusted, turned into burn for the
/// material, and dithered or turned into power as `target` says.
///
/// The raster has `target.interval.grid_size(warp.output_size())` pixels
/// and a pitch of exactly `target.interval`. In it, `true` or 255 is laser
/// on.
///
/// Fails if a setting is out of range, if the interval is not one Emberline
/// offers, if the operation is not a raster one, or if a halftone screen is
/// too fine for the interval.
pub fn process<W: Warp + ?Sized>(
    source: &Source,
    settings: &Settings,
    warp: &W,
    target: &Target,
) -> Result<BurnRaster> {
    settings.validate(source.size())?;
    if !target.operation.is_raster() {
        return Err(Error::invalid(
            "target",
            "operation",
            format!("a photo is not made into a {} layer", target.operation),
        ));
    }
    let mut sampled = resample::to_machine_grid(source, &settings.frame, warp, target.interval)?;
    settings.tone.apply(&mut sampled)?;
    let burn = burn::burn(
        &sampled,
        target.burn_result,
        settings.inversion,
        target.tone_curve.as_ref(),
    );
    // The picture is no longer needed, and on a large job it is large.
    drop(sampled);
    Ok(if target.operation == Operation::GrayscaleEngrave {
        BurnRaster::grayscale(burn::power(&burn), target.interval)
    } else {
        let dots = dither::dither(&burn, target.interval.mm(), &settings.dither)?;
        BurnRaster::dithered(dots, target.interval)
    })
}

/// The picture as it will be engraved, before it is turned into burn:
/// framed, through `warp`, and adjusted, on a grid whose longer side is
/// `longest_px` pixels. It is for looking at while the settings are being
/// chosen: 8-bit grey, with what the picture does not cover left clear.
///
/// Sizes that are set in millimetres, such as the radius of the
/// sharpening, are in millimetres here too, so the preview shows as much of
/// them as its grid can.
///
/// Made from a 45-megapixel source this takes a moment;
/// [`resample::reduced`] makes a smaller source to preview from.
pub fn preview<W: Warp + ?Sized>(
    source: &Source,
    settings: &Settings,
    warp: &W,
    longest_px: u32,
) -> Result<Picture> {
    settings.validate(source.size())?;
    let (size, pitch) = resample::preview_grid(warp.output_size(), longest_px)?;
    let mut sampled = resample::to_grid(source, &settings.frame, warp, size, pitch)?;
    settings.tone.apply(&mut sampled)?;
    Ok(sampled.to_picture())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dither::Method;
    use crate::frame::Fit;
    use crate::testing::{RowScale, interval};
    use ember_core::geometry::Size;
    use ember_core::json;
    use ember_core::raster::{BurnPixels, Raster};
    use ember_core::warp::Identity;
    use ember_fixtures::ramps;

    fn photo(width: u32, height: u32) -> Picture {
        Picture::Gray8(ramps::synthetic_photo(width, height, 12).unwrap())
    }

    fn target(lines: u32, operation: Operation, burn_result: BurnResult) -> Target {
        Target {
            interval: interval(lines),
            operation,
            burn_result,
            tone_curve: None,
        }
    }

    /// The share of a dithered raster that is burned.
    fn burned(raster: &BurnRaster) -> f64 {
        let BurnPixels::Dithered(bits) = &raster.pixels else {
            panic!("a dithered raster was expected");
        };
        bits.as_slice().iter().filter(|&&on| on).count() as f64 / bits.as_slice().len() as f64
    }

    fn mean_luminance(picture: &Picture) -> f64 {
        let luminance = picture.luminance();
        luminance
            .as_slice()
            .iter()
            .map(|&v| f64::from(v))
            .sum::<f64>()
            / luminance.as_slice().len() as f64
    }

    #[test]
    fn a_photo_becomes_dots_on_the_machine_grid() {
        let picture = photo(600, 400);
        let source = Source::new(&picture);
        let design = Size::new(48.0, 32.0);
        let target = target(125, Operation::DitherEngrave, BurnResult::Dark);
        let raster = process(
            &source,
            &Settings::default(),
            &Identity::new(design),
            &target,
        )
        .unwrap();
        // 48 x 32 mm at 125 lines per cm: one pixel of the picture to a
        // line.
        assert_eq!(raster.size(), PixelSize::new(600, 400));
        assert_eq!(raster.pitch, interval(125));
        assert_eq!(raster.operation(), Operation::DitherEngrave);
        // On a material that burns dark, the dark of the picture is what is
        // burned: the share of dots is the share of darkness, in linear
        // light.
        let darkness = 1.0 - mean_luminance(&picture);
        assert!(
            (burned(&raster) - darkness).abs() < 0.003,
            "{} against {darkness}",
            burned(&raster)
        );
    }

    #[test]
    fn a_material_that_burns_light_gets_the_photo_inverted() {
        let picture = photo(300, 200);
        let source = Source::new(&picture);
        let warp = Identity::new(Size::new(24.0, 16.0));
        let on = |burn_result, inversion| {
            let settings = Settings {
                inversion,
                ..Settings::default()
            };
            let target = target(125, Operation::DitherEngrave, burn_result);
            burned(&process(&source, &settings, &warp, &target).unwrap())
        };
        let light = mean_luminance(&picture);
        // Slate burns light: the bright parts are burned.
        assert!((on(BurnResult::Light, Inversion::Auto) - light).abs() < 0.003);
        // Wood burns dark: the dark parts are.
        assert!((on(BurnResult::Dark, Inversion::Auto) - (1.0 - light)).abs() < 0.003);
        // The owner's say overrules the material, either way.
        assert_eq!(
            on(BurnResult::Light, Inversion::Off),
            on(BurnResult::Dark, Inversion::Auto)
        );
        assert_eq!(
            on(BurnResult::Dark, Inversion::On),
            on(BurnResult::Light, Inversion::Auto)
        );
    }

    #[test]
    fn grayscale_output_is_power_by_pixel() {
        // A picture on the grid, on wood: the power at each pixel is how
        // dark the picture is there, in linear light.
        let picture = photo(120, 80);
        let source = Source::new(&picture);
        let pitch = interval(100);
        let warp = Identity::new(pitch.physical_size(picture.size()));
        let target = target(100, Operation::GrayscaleEngrave, BurnResult::Dark);
        let raster = process(&source, &Settings::default(), &warp, &target).unwrap();
        assert_eq!(raster.operation(), Operation::GrayscaleEngrave);
        let BurnPixels::Grayscale(power) = &raster.pixels else {
            panic!("a power raster was expected");
        };
        let luminance = picture.luminance();
        for (&power, &light) in power.as_slice().iter().zip(luminance.as_slice()) {
            let expected = ((1.0 - f64::from(light)) * 255.0 + 0.5).floor();
            assert!(
                (f64::from(power) - expected).abs() <= 1.0,
                "{power} against {expected}"
            );
        }
        // Black is full power and white is none.
        let ends = Picture::Gray8(Raster::from_vec(2, 1, vec![0u8, 255]).unwrap());
        let warp = Identity::new(pitch.physical_size(ends.size()));
        let raster = process(&Source::new(&ends), &Settings::default(), &warp, &target).unwrap();
        assert_eq!(raster.burn_at(0, 0), Some(1.0));
        assert_eq!(raster.burn_at(1, 0), Some(0.0));
    }

    #[test]
    fn art_that_is_already_dots_on_the_grid_passes_through_dot_for_dot() {
        // A picture of pure black and white pixels, one to a line: with a
        // plain threshold, every black pixel is a burned dot and no other.
        let art = Raster::from_fn(
            97,
            61,
            |x, y| if (x * 7 + y * 13) % 5 < 2 { 0u8 } else { 255 },
        );
        let art = art.unwrap();
        let picture = Picture::Gray8(art.clone());
        let pitch = interval(125);
        let warp = Identity::new(pitch.physical_size(picture.size()));
        let settings = Settings {
            dither: Dither::new(Method::Threshold),
            ..Settings::default()
        };
        let target = target(125, Operation::DitherEngrave, BurnResult::Dark);
        let raster = process(&Source::new(&picture), &settings, &warp, &target).unwrap();
        let BurnPixels::Dithered(bits) = &raster.pixels else {
            panic!("a dithered raster was expected");
        };
        for (&on, &value) in bits.as_slice().iter().zip(art.as_slice()) {
            assert_eq!(on, value == 0);
        }
    }

    #[test]
    fn the_tone_curve_and_the_adjustments_change_what_is_burned() {
        let picture = photo(300, 200);
        let source = Source::new(&picture);
        let warp = Identity::new(Size::new(24.0, 16.0));
        let plain = target(125, Operation::DitherEngrave, BurnResult::Dark);
        let before = burned(&process(&source, &Settings::default(), &warp, &plain).unwrap());

        // A material on which half-tones come out too strong is asked for
        // less.
        let compensated = Target {
            tone_curve: Some(burn::dot_gain_curve(0.2).unwrap()),
            ..plain.clone()
        };
        let after = burned(&process(&source, &Settings::default(), &warp, &compensated).unwrap());
        assert!(after < before - 0.05, "{after} against {before}");

        // A stop more exposure brightens the picture, so less is burned.
        let brighter = Settings {
            tone: Tone {
                exposure_stops: 1.0,
                ..Tone::default()
            },
            ..Settings::default()
        };
        let after = burned(&process(&source, &brighter, &warp, &plain).unwrap());
        assert!(after < before - 0.05, "{after} against {before}");
    }

    #[test]
    fn a_warp_is_applied_in_the_same_step_and_its_blanks_are_not_burned() {
        // A black picture for a tapered tumbler: where the narrow rows
        // leave the output page blank, nothing is burned; everywhere else
        // everything is.
        let picture = Picture::Gray8(Raster::new(400, 250, 0u8).unwrap());
        let warp = RowScale {
            design: Size::new(80.0, 50.0),
            top: 1.0,
            bottom: 1.25,
        };
        let settings = Settings {
            dither: Dither::new(Method::FloydSteinberg),
            ..Settings::default()
        };
        let target = target(100, Operation::DitherEngrave, BurnResult::Dark);
        let raster = process(&Source::new(&picture), &settings, &warp, &target).unwrap();
        assert_eq!(raster.size(), PixelSize::new(1000, 500));
        let BurnPixels::Dithered(bits) = &raster.pixels else {
            panic!("a dithered raster was expected");
        };
        // The top row is drawn 800 pixels wide in the middle of 1000.
        assert_eq!(bits.row(0).iter().filter(|&&on| on).count(), 800);
        assert!(!bits[(99, 0)] && bits[(100, 0)] && bits[(899, 0)] && !bits[(900, 0)]);
        // The bottom row fills the page.
        assert!(bits.row(499).iter().all(|&on| on));
    }

    #[test]
    fn a_target_comes_from_the_jobs_raster_layer() {
        let mut job = Job::example();
        let target = Target::from_job(&job).unwrap();
        assert_eq!(target.interval, interval(125));
        assert_eq!(target.operation, Operation::DitherEngrave);
        assert_eq!(target.burn_result, BurnResult::Dark);
        assert_eq!(target.tone_curve, None);

        // The layer's tone curve and operation are the target's.
        let curve = burn::dot_gain_curve(0.1).unwrap();
        job.layers[0].tone_curve = Some(curve.clone());
        job.layers[0].operation = Operation::GrayscaleEngrave;
        let target = Target::from_job(&job).unwrap();
        assert_eq!(target.tone_curve, Some(curve));
        assert_eq!(target.operation, Operation::GrayscaleEngrave);

        // Two raster layers: which one has to be said.
        let mut second = job.layers[0].clone();
        second.name = "Second".to_owned();
        job.layers.push(second);
        let error = Target::from_job(&job).unwrap_err();
        assert!(
            error.to_string().contains("more than one raster layer"),
            "{error}"
        );
        assert_eq!(
            Target::from_layer(&job, &job.layers[1]).unwrap().interval,
            interval(125)
        );

        // No raster layer, or a layer with nothing to go by.
        job.layers.truncate(1);
        job.layers[0].operation = Operation::Score;
        let error = Target::from_job(&job).unwrap_err();
        assert!(error.to_string().contains("has no raster layer"), "{error}");
        assert!(Target::from_layer(&job, &job.layers[0]).is_err());
        job.layers[0].operation = Operation::DitherEngrave;
        job.layers[0].line_interval_mm = None;
        let error = Target::from_job(&job).unwrap_err();
        assert!(
            error.to_string().contains("has no line interval"),
            "{error}"
        );
    }

    #[test]
    fn what_cannot_be_made_is_refused_with_the_reason() {
        let picture = photo(60, 40);
        let source = Source::new(&picture);
        let warp = Identity::new(Size::new(24.0, 16.0));
        let good = target(125, Operation::DitherEngrave, BurnResult::Dark);

        // An interval Emberline does not offer.
        let odd = Target {
            interval: LineInterval::from_mm(0.06).unwrap(),
            ..good.clone()
        };
        let error = process(&source, &Settings::default(), &warp, &odd).unwrap_err();
        assert!(
            error.to_string().contains("offers only whole numbers"),
            "{error}"
        );

        // A layer that is not a raster.
        let vector = Target {
            operation: Operation::Score,
            ..good.clone()
        };
        let error = process(&source, &Settings::default(), &warp, &vector).unwrap_err();
        assert!(
            error.to_string().contains("not made into a score layer"),
            "{error}"
        );

        // Settings out of range, each named by where it is.
        let mut settings = Settings::default();
        settings.tone.sharpen = 9.0;
        settings.dither.bayer_size = 3;
        settings.frame.rotate_deg = f64::NAN;
        let error = process(&source, &settings, &warp, &good).unwrap_err();
        let fields: Vec<&str> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(
            fields,
            ["frame.rotate_deg", "tone.sharpen", "dither.bayer_size"]
        );
        assert!(preview(&source, &settings, &warp, 100).is_err());

        // A screen too fine for the interval is found out when it is used.
        let settings = Settings {
            dither: Dither {
                halftone_per_cm: 90.0,
                ..Dither::new(Method::HalftoneLine)
            },
            ..Settings::default()
        };
        let error = process(&source, &settings, &warp, &good).unwrap_err();
        assert!(error.to_string().contains("too fine for a grid"), "{error}");
    }

    #[test]
    fn a_preview_is_the_adjusted_picture_at_screen_size() {
        let picture = photo(600, 400);
        let source = Source::new(&picture);
        let warp = Identity::new(Size::new(150.0, 100.0));
        let shown = preview(&source, &Settings::default(), &warp, 300).unwrap();
        assert_eq!(shown.size(), PixelSize::new(300, 200));
        assert_eq!(shown.label(), "8-bit grey");
        // It is the picture: as bright, taken all in all.
        assert!((mean_luminance(&shown) - mean_luminance(&picture)).abs() < 0.01);

        // With the adjustments applied.
        let darker = Settings {
            tone: Tone {
                exposure_stops: -1.0,
                ..Tone::default()
            },
            ..Settings::default()
        };
        let dimmed = preview(&source, &darker, &warp, 300).unwrap();
        assert!((mean_luminance(&dimmed) / mean_luminance(&shown) - 0.5).abs() < 0.02);

        // What the picture does not cover is left clear.
        let contained = Settings {
            frame: Frame {
                fit: Fit::Contain,
                ..Frame::default()
            },
            ..Settings::default()
        };
        let square = Identity::new(Size::new(100.0, 100.0));
        let shown = preview(&source, &contained, &square, 90).unwrap();
        assert_eq!(shown.label(), "8-bit grey with alpha");
        let Picture::GrayAlpha8(pixels) = &shown else {
            panic!("a picture with alpha was expected");
        };
        assert_eq!(pixels[(45, 2)][1], 0);
        assert_eq!(pixels[(45, 45)][1], 255);
    }

    #[test]
    fn the_settings_are_a_document() {
        let text = json::to_json(&Settings::default()).unwrap();
        let expected = r#"{
  "format": "emberline.photo-settings",
  "version": 1,
  "data": {
    "frame": {
      "rotate_deg": 0.0,
      "crop_px": null,
      "fit": "contain"
    },
    "tone": {
      "exposure_stops": 0.0,
      "contrast": 0.0,
      "local_contrast": 0.0,
      "local_contrast_radius_mm": 3.0,
      "sharpen": 0.0,
      "sharpen_radius_mm": null
    },
    "inversion": "auto",
    "dither": {
      "method": "jarvis_judice_ninke",
      "bayer_size": 16,
      "halftone_angle_deg": 45.0,
      "halftone_per_cm": 20.0,
      "threshold": 0.5,
      "seed": 0
    }
  }
}
"#;
        assert_eq!(text, expected);
        assert_eq!(
            json::from_json::<Settings>(&text).unwrap(),
            Settings::default()
        );
        // Parts left out have their defaults; an unknown key is refused.
        let brief = r#"{"format":"emberline.photo-settings","version":1,
            "data":{"tone":{"sharpen":1.0},"dither":{"method":"stucki"}}}"#;
        let settings: Settings = json::from_json(brief).unwrap();
        assert_eq!(settings.tone.sharpen, 1.0);
        assert_eq!(settings.dither.method, Method::Stucki);
        assert_eq!(settings.frame, Frame::default());
        let wrong = r#"{"format":"emberline.photo-settings","version":1,"data":{"tones":{}}}"#;
        assert!(json::from_json::<Settings>(wrong).is_err());
    }

    /// A fingerprint of a raster's dots: FNV-1a over its pixels.
    fn fingerprint(raster: &BurnRaster) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut feed = |byte: u8| {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        };
        match &raster.pixels {
            BurnPixels::Dithered(bits) => bits.as_slice().iter().for_each(|&on| feed(u8::from(on))),
            BurnPixels::Grayscale(power) => power.as_slice().iter().for_each(|&level| feed(level)),
        }
        hash
    }

    /// The whole pipeline, with every stage doing something, gives the same
    /// raster on every platform: CI runs this on Windows and on Linux
    /// against the same fingerprints. If the pipeline is changed on purpose,
    /// the test prints the new ones to put here.
    #[test]
    fn the_raster_is_the_same_on_every_platform() {
        let picture = photo(500, 340);
        let source = Source::new(&picture);
        let warp = RowScale {
            design: Size::new(30.0, 20.0),
            top: 0.9,
            bottom: 1.1,
        };
        let settings = |method| Settings {
            frame: Frame {
                rotate_deg: 3.0,
                crop_px: None,
                fit: Fit::Cover,
            },
            tone: Tone {
                exposure_stops: 0.25,
                contrast: 0.4,
                local_contrast: 0.5,
                local_contrast_radius_mm: 2.0,
                sharpen: 1.0,
                sharpen_radius_mm: None,
            },
            inversion: Inversion::Auto,
            dither: Dither {
                seed: 5,
                ..Dither::new(method)
            },
        };
        let curve = burn::dot_gain_curve(0.12).unwrap();
        let make = |method, operation| {
            let target = Target {
                tone_curve: Some(curve.clone()),
                ..target(125, operation, BurnResult::Dark)
            };
            fingerprint(&process(&source, &settings(method), &warp, &target).unwrap())
        };
        let mut found: Vec<(String, u64)> = Method::ALL
            .into_iter()
            .map(|method| {
                (
                    method.id().to_owned(),
                    make(method, Operation::DitherEngrave),
                )
            })
            .collect();
        found.push((
            "grayscale".to_owned(),
            make(Method::default(), Operation::GrayscaleEngrave),
        ));
        let expected: [(&str, u64); 11] = FINGERPRINTS;
        let listing: String = found
            .iter()
            .map(|(name, hash)| format!("    (\"{name}\", 0x{hash:016x}),\n"))
            .collect();
        for ((name, hash), (expected_name, expected_hash)) in found.iter().zip(expected) {
            assert_eq!(name, expected_name);
            assert_eq!(
                *hash, expected_hash,
                "{name} has changed. If that was meant, the fingerprints are now:\n{listing}"
            );
        }
    }

    const FINGERPRINTS: [(&str, u64); 11] = [
        ("floyd_steinberg", 0xbceb_39f3_f2c8_d76a),
        ("jarvis_judice_ninke", 0x0523_7fad_fbe7_55e3),
        ("stucki", 0x5a69_5688_5292_3457),
        ("atkinson", 0x3247_ada6_f371_9fc4),
        ("sierra", 0x178e_4253_4730_f1cb),
        ("bayer", 0x2398_482c_4932_3c6e),
        ("blue_noise", 0xe7c9_5983_55c1_6b5d),
        ("halftone_line", 0x3569_3aa8_b8a3_669e),
        ("halftone_dot", 0x2403_b007_bf5e_0c74),
        ("threshold", 0x789a_118b_c27b_c09d),
        ("grayscale", 0xf110_2357_cb2a_53c4),
    ];
}
