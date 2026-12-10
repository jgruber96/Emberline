//! The round trip of brief section 7, for outline tracing: trace a fixture,
//! draw the traced artwork with the fixtures' own rasterizer, and compare it
//! with what the fixture was drawn from.
//!
//! Three things are held to account for every fixture:
//!
//! - **Overlap.** The ink the two pictures share, as a share of the ink
//!   either has.
//! - **Node count.** The traced artwork may have at most twice the lines
//!   and curves of the artwork the fixture was drawn from.
//! - **Corners.** Every corner of the true artwork is found, sharp, within
//!   a stated distance, and nothing else is given a corner.

use ember_core::raster::{GrayImage, Picture};
use ember_core::vector::{Point, Segment, VectorArt};
use ember_fixtures::Pixels;
use ember_fixtures::catalog::{self, PIXELS_PER_MM};
use ember_fixtures::jpeg;
use ember_fixtures::render::{RasterizeOptions, rasterize};
use ember_trace::fit::joint_turns;
use ember_trace::outline::{HARD_TOLERANCE_PX, Outline, OutlineOptions, trace_outline};
use ember_trace::source::{Ink, Source};

/// A turn of more than this, in radians, is a corner: about 17 degrees.
const CORNER_TURN: f64 = 0.3;

fn picture_of(pixels: &Pixels) -> Picture {
    match pixels {
        Pixels::Gray(image) => Picture::Gray8(image.clone()),
        Pixels::Rgb(image) => Picture::Rgb8(image.clone()),
    }
}

/// The ink two pieces of artwork share, as a share of the ink either has.
fn overlap(traced: &VectorArt, truth: &VectorArt) -> f64 {
    let options = RasterizeOptions {
        pixels_per_mm: PIXELS_PER_MM,
        // Filled artwork has no strokes.
        stroke_width_mm: 0.1,
    };
    let drawn = rasterize(traced, options).unwrap();
    let wanted = rasterize(truth, options).unwrap();
    assert_eq!(drawn.size(), wanted.size());
    let (mut both, mut either) = (0.0, 0.0);
    for (a, b) in drawn.as_slice().iter().zip(wanted.as_slice()) {
        both += a.min(*b);
        either += a.max(*b);
    }
    both / either
}

/// The corners of the true artwork: the vertices of its polygons.
fn true_corners(truth: &VectorArt) -> Vec<Point> {
    let mut corners = Vec::new();
    for contour in truth
        .layers
        .iter()
        .flat_map(|l| &l.paths)
        .flat_map(|p| &p.contours)
    {
        let straight = contour
            .segments
            .iter()
            .all(|segment| matches!(segment, Segment::Line { .. }));
        if straight {
            corners.extend(contour.points());
        }
    }
    corners
}

/// The corners of traced artwork: the joints where its path turns sharply.
fn traced_corners(traced: &VectorArt) -> Vec<Point> {
    let mut corners = Vec::new();
    for contour in traced
        .layers
        .iter()
        .flat_map(|l| &l.paths)
        .flat_map(|p| &p.contours)
    {
        for (at, angle) in joint_turns(contour) {
            if angle.abs() > CORNER_TURN {
                corners.push(at);
            }
        }
    }
    corners
}

/// The furthest any true corner is from the nearest traced one.
fn corner_error(traced: &[Point], truth: &[Point]) -> f64 {
    truth
        .iter()
        .map(|corner| {
            traced
                .iter()
                .map(|found| found.distance(*corner))
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

fn trace(picture: &Picture, truth: &VectorArt) -> Outline {
    let source = Source::new(picture, Ink::Dark);
    let outline = trace_outline(&source, &OutlineOptions::new(truth.size_mm)).unwrap();
    // What comes out is always artwork the exporter will take.
    ember_export::svg::write(&outline.art).unwrap();
    outline
}

/// What a traced fixture is held to.
struct Bar {
    overlap: f64,
    corner_mm: f64,
}

fn check(id: &str, outline: &Outline, truth: &VectorArt, bar: &Bar) {
    let found = overlap(&outline.art, truth);
    assert!(
        found >= bar.overlap,
        "{id}: the overlap is {found:.5}, below {}",
        bar.overlap
    );
    let budget = 2 * truth.segment_count();
    assert!(
        outline.report.segments <= budget,
        "{id}: {} lines and curves, where the artwork it was drawn from has {} and the budget \
         is {budget}",
        outline.report.segments,
        truth.segment_count()
    );
    let (traced, wanted) = (traced_corners(&outline.art), true_corners(truth));
    assert_eq!(
        traced.len(),
        wanted.len(),
        "{id}: {} corners where there are {}",
        traced.len(),
        wanted.len()
    );
    let error = corner_error(&traced, &wanted);
    assert!(
        error <= bar.corner_mm,
        "{id}: a corner is {error:.4} mm from where it belongs, more than {}",
        bar.corner_mm
    );
    // The same shapes, with the same holes.
    let shapes: usize = truth.layers.iter().map(|layer| layer.paths.len()).sum();
    let contours: usize = truth
        .layers
        .iter()
        .flat_map(|layer| &layer.paths)
        .map(|path| path.contours.len())
        .sum();
    assert_eq!(outline.report.shapes, shapes, "{id}: shapes");
    assert_eq!(outline.report.holes, contours - shapes, "{id}: holes");
}

/// The fixtures of clean filled artwork. `shapes/thin-lines` is not among
/// them: its bars and gaps go down to half a pixel, which no trace can
/// recover, and it has a test of its own.
const CLEAN: [&str; 10] = [
    "shapes/disc",
    "shapes/ring",
    "shapes/square",
    "shapes/rotated-square",
    "shapes/triangle",
    "shapes/star",
    "shapes/rounded-rectangle",
    "shapes/blob",
    "shapes/badge",
    "shapes/checkerboard",
];

#[test]
fn clean_shapes_come_back_as_they_were_drawn() {
    // A pixel is a tenth of a millimetre: corners are held to a third of a
    // pixel, and the overlap to 99.7 per cent.
    let bar = Bar {
        overlap: 0.997,
        corner_mm: 0.03,
    };
    for id in CLEAN {
        let fixture = catalog::build(id).unwrap();
        let truth = fixture.truth.art.as_ref().unwrap();
        let outline = trace(&picture_of(&fixture.pixels), truth);
        check(id, &outline, truth, &bar);
    }
}

#[test]
fn a_noisy_colour_logo_comes_back_clean() {
    let fixture = catalog::build("shapes/logo-on-colour").unwrap();
    let truth = fixture.truth.art.as_ref().unwrap();
    let outline = trace(&picture_of(&fixture.pixels), truth);
    let bar = Bar {
        overlap: 0.995,
        corner_mm: 0.03,
    };
    check("shapes/logo-on-colour", &outline, truth, &bar);
    // Navy on cream: the level is found between them, not at mid-grey.
    let level = outline.report.level.unwrap();
    assert!((0.3..0.7).contains(&level), "{level}");
}

#[test]
fn clip_art_saved_as_a_jpeg_comes_back_clean() {
    let bar = Bar {
        overlap: 0.99,
        corner_mm: 0.06,
    };
    for (id, quality) in [
        ("shapes/badge", 60),
        ("shapes/star", 40),
        ("shapes/logo-on-colour", 75),
    ] {
        let fixture = catalog::build(id).unwrap();
        let truth = fixture.truth.art.as_ref().unwrap();
        let options = jpeg::Options {
            quality,
            ..jpeg::Options::default()
        };
        let file = jpeg::encode(&fixture.pixels, &options).unwrap();
        let picture = ember_import::decode(&file).unwrap().picture;
        let outline = trace(&picture, truth);
        check(
            &format!("{id} as a JPEG of quality {quality}"),
            &outline,
            truth,
            &bar,
        );
    }
}

/// A fixture with every pixel made black or white: clip art with hard
/// edges, which is known to the pixel and no better.
fn hard_edged(image: &GrayImage) -> Picture {
    Picture::Gray8(image.map(|&value| if value < 128 { 0 } else { 255 }))
}

#[test]
fn a_hard_edged_bitmap_comes_back_smooth() {
    // Half a pixel is all that is known of such an edge, and it shows in
    // every measure. The point of a 36-degree tip moves three pixels for
    // each pixel its sides move, so a corner is held to a little over one.
    let bar = Bar {
        overlap: 0.985,
        corner_mm: 0.12,
    };
    for id in [
        "shapes/disc",
        "shapes/ring",
        "shapes/star",
        "shapes/rounded-rectangle",
        "shapes/badge",
    ] {
        let fixture = catalog::build(id).unwrap();
        let truth = fixture.truth.art.as_ref().unwrap();
        let outline = trace(&hard_edged(fixture.pixels.as_gray().unwrap()), truth);
        assert_eq!(outline.report.tolerance_px, HARD_TOLERANCE_PX, "{id}");
        check(&format!("{id}, hard-edged"), &outline, truth, &bar);
    }
}

#[test]
fn light_artwork_on_a_dark_ground_traces_the_same() {
    for id in ["shapes/star", "shapes/ring"] {
        let fixture = catalog::build(id).unwrap();
        let truth = fixture.truth.art.as_ref().unwrap();
        let image = fixture.pixels.as_gray().unwrap();
        let dark = trace(&Picture::Gray8(image.clone()), truth);
        let negative = Picture::Gray8(image.map(|&value| 255 - value));
        let light = trace_outline(
            &Source::new(&negative, Ink::Light),
            &OutlineOptions::new(truth.size_mm),
        )
        .unwrap();
        // Not to the last bit: the negative reaches the same tones by other
        // arithmetic. But the same artwork.
        assert_eq!(light.report.segments, dark.report.segments, "{id}");
        let same = overlap(&light.art, &dark.art);
        assert!(same > 0.998, "{id}: {same}");
    }
}

#[test]
fn tracing_is_the_same_every_time() {
    let fixture = catalog::build("shapes/logo-on-colour").unwrap();
    let truth = fixture.truth.art.as_ref().unwrap();
    let picture = picture_of(&fixture.pixels);
    assert_eq!(trace(&picture, truth), trace(&picture, truth));
}

#[test]
fn thin_lines_keep_what_a_pixel_can_hold() {
    // Bars and gaps from 0.8 mm down to 0.05 mm, at 0.1 mm a pixel. What
    // is a pixel wide or more comes back; the rest cannot.
    let fixture = catalog::build("shapes/thin-lines").unwrap();
    let truth = fixture.truth.art.as_ref().unwrap();
    let outline = trace(&picture_of(&fixture.pixels), truth);
    let found = overlap(&outline.art, truth);
    assert!(found >= 0.95, "the overlap is {found:.4}");
    // Fifteen bars were drawn. The 0.05 mm bar is half covered at best and
    // is lost, and the pair 0.05 mm apart comes back as one.
    assert!(
        (13..=15).contains(&outline.report.shapes),
        "{} shapes",
        outline.report.shapes
    );
}
