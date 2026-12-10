//! Reading a ramp back from photos that are made here: the card is burned
//! by the preview on a material whose tone curve is known, and photographed
//! by a camera that is known too.

use ember_core::geometry::PixelSize;
use ember_core::raster::{Raster, RgbImage};
use ember_fixtures::paper::Homography;
use ember_fixtures::rng::Rng;

use super::*;
use crate::card::Artwork;
use crate::card::ramp::{Ramp, RampSpec, ramp};
use crate::preview::{self, BurnOptions, Spot, View};

fn interval(lines: u32) -> LineInterval {
    LineInterval::offered(lines).unwrap()
}

/// A material that darkens mid-tones, shows nothing below 8% and is fully
/// marked from 90%.
fn material_curve() -> ToneCurve {
    ToneCurve::from_points([
        (0.0, 0.0),
        (0.08, 0.0),
        (0.3, 0.45),
        (0.5, 0.7),
        (0.9, 1.0),
        (1.0, 1.0),
    ])
    .unwrap()
}

const WOOD: Appearance = Appearance {
    untouched: [221, 194, 155],
    marked: [58, 37, 23],
};

const SLATE: Appearance = Appearance {
    untouched: [59, 63, 68],
    marked: [194, 196, 194],
};

/// The card as it comes off a material with `curve`: a picture of it at
/// `px_per_mm`.
fn burned(card: &Ramp, curve: &ToneCurve, look: Appearance, px_per_mm: f64) -> RgbImage {
    let Artwork::Burn(raster) = &card.card.sheets[0].artwork else {
        panic!("a ramp is a raster");
    };
    let options = BurnOptions {
        spot: Spot::new(0.08, 0.08).unwrap(),
        appearance: look,
        tone: Some(curve),
    };
    let view = View::at_scale(raster.physical_size(), px_per_mm).unwrap();
    preview::render_burn(raster, &options, &view).unwrap().image
}

/// How a photo is taken of the burned card.
struct Camera {
    size: PixelSize,
    /// Where the card's corners land, or `None` for a photo cropped to it.
    corners: Option<[Point; 4]>,
    /// The light at the left and at the right of the photo.
    light: (f64, f64),
    noise: f64,
    /// What is seen around the card, in linear light.
    desk: f64,
}

fn photograph(card: &RgbImage, camera: &Camera) -> Picture {
    let (width, height) = (f64::from(card.width()), f64::from(card.height()));
    let (photo_width, photo_height) = (f64::from(camera.size.width), f64::from(camera.size.height));
    let corners = camera.corners.unwrap_or([
        Point::new(0.0, 0.0),
        Point::new(photo_width, 0.0),
        Point::new(photo_width, photo_height),
        Point::new(0.0, photo_height),
    ]);
    let to_card = Homography::rectangle_to_quad(width, height, corners)
        .unwrap()
        .inverse();
    let mut rng = Rng::new(11);
    let image = Raster::from_fn(camera.size.width, camera.size.height, |x, y| {
        let at = to_card.apply(Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5));
        let on_card = at.x >= 0.0 && at.y >= 0.0 && at.x < width && at.y < height;
        let linear: [f64; 3] = if on_card {
            let pixel = card[(at.x as u32, at.y as u32)];
            pixel.map(color::srgb_to_linear)
        } else {
            [camera.desk; 3]
        };
        let light =
            camera.light.0 + (camera.light.1 - camera.light.0) * (f64::from(x) / photo_width);
        linear.map(|value| color::linear_to_srgb(value * light + camera.noise * rng.normal()))
    })
    .unwrap();
    Picture::Rgb8(image)
}

/// How far the curve read is from the true one, at worst. Between two
/// patches the reading can only draw a straight line, so where the true
/// curve bends between patches it is off by up to 0.025 however good the
/// photo.
fn worst_error(reading: &Reading, curve: &ToneCurve) -> f64 {
    (0..=100)
        .map(|step| {
            let burn = f64::from(step) / 100.0;
            (reading.tone_curve.response(burn) - curve.response(burn)).abs()
        })
        .fold(0.0, f64::max)
}

#[test]
fn a_photo_cropped_to_the_card_gives_back_the_curve() {
    let curve = material_curve();
    for operation in [Operation::DitherEngrave, Operation::GrayscaleEngrave] {
        let card = ramp(&RampSpec::new(operation, interval(125))).unwrap();
        let picture = burned(&card, &curve, WOOD, 12.0);
        let camera = Camera {
            size: picture.size(),
            corners: None,
            light: (1.0, 1.0),
            noise: 0.0,
            desk: 0.0,
        };
        let reading = read_ramp(&photograph(&picture, &camera), &card.ticket, None).unwrap();
        assert!(
            worst_error(&reading, &curve) < 0.035,
            "{operation}: off by {}",
            worst_error(&reading, &curve)
        );
        assert!(
            (reading.dot_gain() - 0.2).abs() < 0.02,
            "{}",
            reading.dot_gain()
        );
        assert!(reading.warnings.is_empty(), "{:?}", reading.warnings);
        assert!(!reading.turned);
        assert_eq!(reading.operation, operation);
        assert_eq!(reading.line_interval_mm, interval(125));
        assert_eq!(reading.steps.len(), 21);
        // The dead stretch below 8% reads as nothing.
        assert_eq!(reading.tone_curve.response(0.05), 0.0);
        // The colours of the material come back too.
        let look = reading.appearance.unwrap();
        for channel in 0..3 {
            assert!(
                look.untouched[channel].abs_diff(WOOD.untouched[channel]) <= 2,
                "{look:?}"
            );
            assert!(
                look.marked[channel].abs_diff(WOOD.marked[channel]) <= 2,
                "{look:?}"
            );
        }
    }
}

#[test]
fn a_photo_at_an_angle_in_uneven_light_gives_back_the_curve() {
    let curve = material_curve();
    for (look, lines) in [(WOOD, 125), (SLATE, 200)] {
        let card = ramp(&RampSpec::new(Operation::DitherEngrave, interval(lines))).unwrap();
        let picture = burned(&card, &curve, look, 12.0);
        // The card slanted and off-centre in a phone's frame, the light
        // falling off by a third from left to right, with sensor noise.
        let corners = [
            Point::new(180.0, 140.0),
            Point::new(1010.0, 95.0),
            Point::new(1080.0, 760.0),
            Point::new(120.0, 700.0),
        ];
        let camera = Camera {
            size: PixelSize::new(1200, 900),
            corners: Some(corners),
            light: (1.0, 0.66),
            noise: 0.004,
            desk: 0.3,
        };
        let photo = photograph(&picture, &camera);
        let reading = read_ramp(&photo, &card.ticket, Some(corners)).unwrap();
        assert!(
            worst_error(&reading, &curve) < 0.04,
            "{lines}: off by {}",
            worst_error(&reading, &curve)
        );
        assert!(
            (reading.dot_gain() - 0.2).abs() < 0.03,
            "{}",
            reading.dot_gain()
        );
        assert!(reading.warnings.is_empty(), "{:?}", reading.warnings);
        // Burning light or dark makes no difference to the reading; the
        // colours say which it was.
        assert_eq!(reading.appearance.unwrap().burns(), look.burns());
    }
}

#[test]
fn a_card_upside_down_is_read_the_other_way_up() {
    let curve = material_curve();
    let card = ramp(&RampSpec::new(Operation::DitherEngrave, interval(125))).unwrap();
    let picture = burned(&card, &curve, WOOD, 12.0);
    let (width, height) = (f64::from(picture.width()), f64::from(picture.height()));
    // The photo holds the card turned half round: its top-left corner is
    // at the photo's bottom right.
    let turned = [
        Point::new(width, height),
        Point::new(0.0, height),
        Point::new(0.0, 0.0),
        Point::new(width, 0.0),
    ];
    let camera = Camera {
        size: picture.size(),
        corners: Some(turned),
        light: (1.0, 1.0),
        noise: 0.0,
        desk: 0.0,
    };
    let photo = photograph(&picture, &camera);
    // Read as if it were the right way up.
    let reading = read_ramp(&photo, &card.ticket, None).unwrap();
    assert!(reading.turned);
    assert!(
        reading.warnings[0].contains("upside down"),
        "{:?}",
        reading.warnings
    );
    assert!(
        worst_error(&reading, &curve) < 0.04,
        "{}",
        worst_error(&reading, &curve)
    );
}

#[test]
fn what_cannot_be_read_is_refused_and_what_is_doubtful_is_said() {
    let card = ramp(&RampSpec::new(Operation::DitherEngrave, interval(125))).unwrap();
    // A blank photo: nothing to tell mark from material.
    let blank = Picture::Rgb8(Raster::new(600, 450, [120, 120, 120]).unwrap());
    let error = read_ramp(&blank, &card.ticket, None).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("look the same as the bare material"),
        "{error}"
    );
    // Corners that are not a four-sided shape, or that put the card off
    // the photo.
    let line = [
        Point::new(0.0, 0.0),
        Point::new(100.0, 100.0),
        Point::new(200.0, 200.0),
        Point::new(300.0, 300.0),
    ];
    let error = read_ramp(&blank, &card.ticket, Some(line)).unwrap_err();
    assert_eq!(error.problems()[0].field, "corners");
    let crossed = [
        Point::new(0.0, 0.0),
        Point::new(600.0, 450.0),
        Point::new(600.0, 0.0),
        Point::new(0.0, 450.0),
    ];
    assert!(read_ramp(&blank, &card.ticket, Some(crossed)).is_err());
    let outside = [
        Point::new(-400.0, 0.0),
        Point::new(600.0, 0.0),
        Point::new(600.0, 450.0),
        Point::new(-400.0, 450.0),
    ];
    let error = read_ramp(&blank, &card.ticket, Some(outside)).unwrap_err();
    assert!(error.to_string().contains("outside the photo"), "{error}");

    // A photo so bright that the bare material is pure white: read, with a
    // warning.
    let curve = material_curve();
    let white = Appearance {
        untouched: [255, 255, 255],
        marked: [0, 0, 0],
    };
    let picture = burned(&card, &curve, white, 10.0);
    let camera = Camera {
        size: picture.size(),
        corners: None,
        light: (1.0, 1.0),
        noise: 0.0,
        desk: 0.0,
    };
    let reading = read_ramp(&photograph(&picture, &camera), &card.ticket, None).unwrap();
    assert!(
        reading
            .warnings
            .iter()
            .any(|warning| warning.contains("run out of range")),
        "{:?}",
        reading.warnings
    );
}

#[test]
fn marks_are_made_to_rise_from_nothing_to_everything() {
    assert_eq!(rising(&[0.0, 0.5, 1.0]), [0.0, 0.5, 1.0]);
    // A run that falls is replaced by its mean.
    let marks = rising(&[0.0, 0.4, 0.2, 0.6, 1.0]);
    assert_eq!(marks[0], 0.0);
    assert!((marks[1] - 0.3).abs() < 1e-12 && (marks[2] - 0.3).abs() < 1e-12);
    assert_eq!(&marks[3..], &[0.6, 1.0]);
    // Noise about the ends is cut off; the ends are exact.
    let marks = rising(&[0.03, -0.02, 0.01, 0.5, 1.04, 0.98]);
    assert_eq!(marks[0], 0.0);
    assert_eq!(marks[5], 1.0);
    assert!(marks.windows(2).all(|pair| pair[1] >= pair[0]), "{marks:?}");
    assert!(marks.iter().all(|mark| (0.0..=1.0).contains(mark)));
    // Whatever is measured, a curve can be made of the result.
    let mut rng = Rng::new(5);
    for _ in 0..200 {
        let measured: Vec<f64> = (0..21).map(|_| rng.range(-0.5, 1.5)).collect();
        let marks = rising(&measured);
        let burns = (0..21).map(|step| f64::from(step) / 20.0);
        ToneCurve::from_points(burns.zip(marks)).unwrap();
    }
    assert_eq!(rising(&[f64::NAN, f64::NAN, f64::NAN]), [0.0, 0.0, 1.0]);
}

#[test]
fn two_patches_counted_by_eye_make_a_curve() {
    let burns: Vec<f64> = (0..=10).map(|step| f64::from(step) / 10.0).collect();
    // Every patch shows and every one can be told from the next: the
    // material responds as asked.
    assert!(from_taps(&burns, 1, 9).unwrap().is_identity());
    // Nothing shows before patch 3, and from patch 8 on all look alike:
    // patch 7 is the last that differs from the one after it.
    let curve = from_taps(&burns, 3, 7).unwrap();
    assert_eq!(
        curve.points(),
        [(0.0, 0.0), (0.2, 0.0), (0.8, 1.0), (1.0, 1.0)]
    );
    assert!((curve.dot_gain() - 0.0).abs() < 1e-12);
    // Saturating early is dot gain.
    let curve = from_taps(&burns, 1, 5).unwrap();
    assert_eq!(curve.points(), [(0.0, 0.0), (0.6, 1.0), (1.0, 1.0)]);
    assert!((curve.dot_gain() - (0.5 / 0.6 - 0.5)).abs() < 1e-12);
    // Only one patch between nothing and everything.
    let curve = from_taps(&burns, 5, 4).unwrap();
    assert_eq!(
        curve.points(),
        [(0.0, 0.0), (0.4, 0.0), (0.5, 1.0), (1.0, 1.0)]
    );
    for (first, last, field) in [
        (0, 5, "first"),
        (11, 5, "first"),
        (3, 10, "last"),
        (5, 3, "last"),
    ] {
        let error = from_taps(&burns, first, last).unwrap_err();
        assert_eq!(error.problems()[0].field, field, "{first}, {last}");
    }
    assert!(from_taps(&[0.0, 0.5], 1, 0).is_err());
    assert!(from_taps(&[0.0, 0.6, 0.5, 1.0], 1, 1).is_err());
    assert!(from_taps(&[0.0, 1.0], 1, 0).unwrap().is_identity());
}

#[test]
fn a_reading_by_eye_belongs_to_the_card() {
    let spec = RampSpec {
        steps: 11,
        ..RampSpec::new(Operation::GrayscaleEngrave, interval(100))
    };
    let card = ramp(&spec).unwrap();
    let reading = read_taps(&card.ticket, 3, 7).unwrap();
    assert_eq!(reading.operation, Operation::GrayscaleEngrave);
    assert_eq!(reading.line_interval_mm, interval(100));
    assert_eq!(
        reading.tone_curve.points(),
        [(0.0, 0.0), (0.2, 0.0), (0.8, 1.0), (1.0, 1.0)]
    );
    assert_eq!(reading.appearance, None);
    assert!(reading.steps.is_empty() && reading.warnings.is_empty() && !reading.turned);
    // The taps are checked against the card's own patches.
    let error = read_taps(&card.ticket, 3, 10).unwrap_err();
    assert_eq!(error.problems()[0].field, "last");
    // And a ticket that does not describe a card is refused first.
    let mut broken = card.ticket.clone();
    broken.steps.truncate(1);
    assert!(read_taps(&broken, 1, 0).is_err());
}

#[test]
fn a_reading_is_a_document() {
    let curve = material_curve();
    let card = ramp(&RampSpec::new(Operation::DitherEngrave, interval(125))).unwrap();
    let picture = burned(&card, &curve, WOOD, 8.0);
    let reading = read_ramp(&Picture::Rgb8(picture), &card.ticket, None).unwrap();
    let text = ember_core::json::to_json(&reading).unwrap();
    assert!(text.contains("\"format\": \"emberline.ramp-reading\""));
    assert!(text.contains("\"tone_curve\""));
    let back: Reading = ember_core::json::from_json(&text).unwrap();
    assert_eq!(back, reading);
}
