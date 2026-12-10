//! The round trip of brief section 7, for outline and for centreline tracing:
//! trace a fixture, draw the traced artwork with the fixtures' own
//! rasterizer, and compare it with what the fixture was drawn from.
//!
//! Three things are held to account for every fixture:
//!
//! - **Overlap.** The ink the two pictures share, as a share of the ink
//!   either has.
//! - **Node count.** The traced artwork may have at most twice the lines
//!   and curves of the artwork the fixture was drawn from.
//! - **Corners.** Every corner of the true artwork is found, sharp, within
//!   a stated distance, and nothing else is given a corner.
//!
//! The first half of the file is outline tracing, on the `shapes` fixtures;
//! the second is centreline tracing, on the `text` fixtures and the pen
//! drawing of the `paper` ones.

use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::raster::{GrayImage, Picture, Raster};
use ember_core::vector::{Path, Point, Segment, VectorArt, VectorLayer};
use ember_fixtures::Pixels;
use ember_fixtures::catalog::{self, Fixture, PIXELS_PER_MM};
use ember_fixtures::jpeg;
use ember_fixtures::render::{RasterizeOptions, paint, rasterize, to_gray};
use ember_fixtures::shapes;
use ember_trace::centreline::{Centreline, CentrelineOptions, trace_centreline};
use ember_trace::feature::{FeatureOptions, Thicken, check_features, thicken};
use ember_trace::field::Field;
use ember_trace::fit::joint_turns;
use ember_trace::flatten::{FlattenOptions, flatten};
use ember_trace::outline::{
    HARD_TOLERANCE_PX, Outline, OutlineOptions, trace_field, trace_outline,
};
use ember_trace::page::{Corners, find_page, page_size, straighten, trimmed};
use ember_trace::source::{Ink, Source};
use ember_trace::threshold::{Threshold, threshold};
use ember_trace::tones::{TonesOptions, trace_tones};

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

// ---- Centrelines

/// A pen drawing traced to centrelines, with what it is compared against.
struct Penned {
    id: &'static str,
    traced: Centreline,
    truth: VectorArt,
    pen_mm: f64,
}

fn penned(id: &'static str) -> Penned {
    penned_after(id, |source, _| source)
}

/// A pen drawing traced to centrelines with the automatic threshold, after
/// `prepare` has had the photograph: flattened it, straightened it, or left
/// it alone.
fn penned_after(id: &'static str, prepare: impl FnOnce(Source, &Fixture) -> Source) -> Penned {
    let fixture = catalog::build(id).unwrap();
    let truth = fixture.truth.art.clone().unwrap();
    let pen_mm = fixture.truth.pen_width_mm.unwrap();
    let source = prepare(
        Source::new(&picture_of(&fixture.pixels), Ink::Dark),
        &fixture,
    );
    let traced = trace_centreline(&source, &CentrelineOptions::new(truth.size_mm)).unwrap();
    // What comes out is always artwork the exporter will take.
    ember_export::svg::write(&traced.art).unwrap();
    Penned {
        id,
        traced,
        truth,
        pen_mm,
    }
}

impl Penned {
    /// The ink shared by the traced lines and the true ones, both drawn
    /// with the pen the fixture was drawn with, as a share of the ink
    /// either has.
    fn overlap(&self) -> f64 {
        let options = RasterizeOptions {
            pixels_per_mm: PIXELS_PER_MM,
            stroke_width_mm: self.pen_mm,
        };
        let drawn = rasterize(&self.traced.art, options).unwrap();
        let wanted = rasterize(&self.truth, options).unwrap();
        let (mut both, mut either) = (0.0, 0.0);
        for (a, b) in drawn.as_slice().iter().zip(wanted.as_slice()) {
            both += a.min(*b);
            either += a.max(*b);
        }
        both / either
    }

    /// Holds the trace to an overlap, to the node budget, and to having
    /// measured the pen.
    fn check(&self, least_overlap: f64) {
        // The pen's width is measured from the picture, to a pixel or a
        // fifth of the width, whichever is more.
        let width_within = (0.2 * self.pen_mm).max(1.0 / PIXELS_PER_MM);
        self.check_within(least_overlap, 2.0, width_within);
    }

    /// The same, for a fixture with a bar of its own: the node budget as a
    /// multiple of the drawing's lines and curves, and how far the
    /// measured width of the pen may be from the true one.
    fn check_within(&self, least_overlap: f64, budget: f64, width_within_mm: f64) {
        let id = self.id;
        let found = self.overlap();
        assert!(
            found >= least_overlap,
            "{id}: the overlap is {found:.4}, below {least_overlap}"
        );
        // Strokes are cut where they meet, so there are more of them than
        // were drawn; the budget is on lines and curves, as for outlines.
        let report = &self.traced.report;
        let budget = (budget * self.truth.segment_count() as f64) as usize;
        assert!(
            report.segments <= budget,
            "{id}: {} lines and curves, where the drawing has {} and the budget is {budget}",
            report.segments,
            self.truth.segment_count()
        );
        let layer = &self.traced.art.layers[0];
        assert_eq!(layer.operation, ember_core::job::Operation::Score, "{id}");
        assert_eq!(layer.paths.len(), report.strokes, "{id}");
        let width = report.stroke_width_mm.unwrap();
        assert!(
            (width - self.pen_mm).abs() <= width_within_mm,
            "{id}: the pen measures {width:.3} mm and was {} mm",
            self.pen_mm
        );
    }

    /// Every point where a traced stroke begins, ends or turns.
    fn joints(&self) -> Vec<Point> {
        let mut joints = Vec::new();
        for contour in self.traced.art.layers[0]
            .paths
            .iter()
            .flat_map(|p| &p.contours)
        {
            joints.push(contour.start);
            joints.extend(contour.segments.iter().map(Segment::end));
        }
        joints
    }
}

#[test]
fn a_pen_drawing_comes_back_as_the_lines_that_drew_it() {
    // A word, a house, a wavy line and a sun, drawn with a 0.5 mm pen and
    // photographed in even light, a little soft and a little noisy.
    let drawing = penned("paper/drawing-even");
    drawing.check(0.98);
    // The sun and the walls of the house were each drawn in one closed
    // stroke; the letter O of the word is one too. The walls are cut where
    // the roof and the door join them, so the loops that come back whole
    // are the sun and the O.
    assert_eq!(drawing.traced.report.loops, 2);
    // The corners of the house are where they were drawn. A square corner
    // along the page comes back to a fiftieth of a millimetre: the bottom
    // of the walls and the top of the door. The peak of the roof, which is
    // on the diagonal, and the two eaves, where the roof joins the walls at
    // 45 degrees, are rounded within the pen's own width: they are held to
    // 0.3 mm, a little over half of it.
    let joints = drawing.joints();
    let corners = [
        ((20.0, 30.0), 0.02),
        ((8.0, 30.0), 0.02),
        ((12.5, 24.0), 0.02),
        ((15.5, 24.0), 0.02),
        ((8.0, 18.0), 0.3),
        ((20.0, 18.0), 0.3),
        ((14.0, 12.0), 0.3),
    ];
    for ((x, y), allowed) in corners {
        let corner = Point::new(x, y);
        let nearest = joints
            .iter()
            .map(|joint| joint.distance(corner))
            .fold(f64::INFINITY, f64::min);
        assert!(
            nearest <= allowed,
            "the corner at ({x}, {y}) is {nearest:.3} mm from the nearest joint, more than \
             {allowed}"
        );
    }
}

#[test]
fn lettering_comes_back_as_pen_strokes() {
    // Every glyph of the fixture font, 3 mm high, drawn with a 0.3 mm pen:
    // three pixels wide. What is lost is what the middle of the ink cannot
    // say: the point of an acute letter (M, N, V, W), where the two strokes
    // are one blob, and a terminal shorter than the pen is wide.
    penned("text/fine-print").check(0.92);
    // Capitals 6.6 mm high drawn with a 1.2 mm pen, a fifth of their
    // height: the same losses, larger.
    penned("text/block-caps").check(0.94);
}

#[test]
fn centreline_tracing_is_the_same_every_time() {
    assert_eq!(
        penned("paper/drawing-even").traced,
        penned("paper/drawing-even").traced
    );
}

// ---- Photographs of a drawing

/// The photograph in even light, with tiles chosen for its size.
fn flattened(source: Source) -> Source {
    let options = FlattenOptions::for_picture(source.width(), source.height());
    flatten(&source, &options).unwrap().source
}

#[test]
fn a_drawing_in_shadow_traces_once_it_is_flattened() {
    // The pen drawing again, with a lamp to one side: the paper at the far
    // corner reflects half the light it does at the near one, and the lens
    // darkens the corners further.
    //
    // As it is, the automatic threshold takes the dark side of the page for
    // ink, and what is traced is the shadow.
    let shadowed = penned("paper/drawing-shadow");
    assert!(shadowed.overlap() < 0.5, "{}", shadowed.overlap());
    assert!(shadowed.traced.report.segments > 1000);

    // Flattened, it is held to what the drawing in even light is held to,
    // with the same automatic threshold and nothing set by hand.
    let drawing = penned_after("paper/drawing-shadow", |source, _| flattened(source));
    drawing.check(0.975);
    assert_eq!(drawing.traced.report.loops, 2);
    assert_eq!(
        drawing.traced.report.strokes,
        penned("paper/drawing-even").traced.report.strokes
    );
}

#[test]
fn a_faint_pencil_drawing_traces_once_it_is_flattened() {
    // A 0.35 mm pencil, a third as dark as the pen, out of focus and grainy:
    // the line stands out from the paper by ten times the grain. As it is,
    // the automatic threshold finds grain.
    let grainy = penned("paper/pencil-faint");
    assert!(grainy.overlap() < 0.5, "{}", grainy.overlap());

    // Flattened, the same strokes come back as from the pen drawing. What
    // the grain costs is stated here and in the crate's README: the blur
    // that quietens it widens a line this fine, so the pencil measures up
    // to 0.2 mm wider than it was, and what is left of the grain takes a
    // few more curves to follow, so the budget is two and a half times the
    // drawing's own instead of twice.
    let drawing = penned_after("paper/pencil-faint", |source, _| flattened(source));
    drawing.check_within(0.94, 2.5, 0.2);
    assert_eq!(drawing.traced.report.loops, 2);
    assert_eq!(
        drawing.traced.report.strokes,
        penned("paper/drawing-even").traced.report.strokes
    );
}

#[test]
fn flattening_leaves_a_drawing_in_even_light_as_it_was() {
    let plain = penned("paper/drawing-even");
    let flat = penned_after("paper/drawing-even", |source, _| flattened(source));
    flat.check(0.98);
    assert_eq!(flat.traced.report.strokes, plain.traced.report.strokes);
    assert_eq!(flat.traced.report.segments, plain.traced.report.segments);
}

/// The page of a photograph taken at an angle, as tracing is given it:
/// redrawn square from its `corners`, in the page's true shape and at the
/// size that loses nothing the photograph shows, its margin trimmed of the
/// desk, and flattened.
fn straightened(source: &Source, corners: &Corners, fixture: &Fixture) -> Source {
    let page = fixture.truth.art.as_ref().unwrap().size_mm;
    let shape = page.width.get() / page.height.get();
    let size = page_size(corners, Some(shape)).unwrap();
    flattened(trimmed(&straighten(source, corners, size).unwrap(), 2))
}

/// The furthest any of the house's corners is from the nearest joint of a
/// traced drawing: the four that are square to the page, and the three on
/// the diagonal.
fn house_corner_errors(drawing: &Penned) -> (f64, f64) {
    let joints = drawing.joints();
    let worst = |corners: &[(f64, f64)]| {
        corners
            .iter()
            .map(|&(x, y)| {
                joints
                    .iter()
                    .map(|joint| joint.distance(Point::new(x, y)))
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(0.0, f64::max)
    };
    (
        worst(&[(20.0, 30.0), (8.0, 30.0), (12.5, 24.0), (15.5, 24.0)]),
        worst(&[(8.0, 18.0), (20.0, 18.0), (14.0, 12.0)]),
    )
}

#[test]
fn the_page_is_found_in_a_photograph_taken_at_an_angle() {
    // The drawing's page lying on a desk, photographed from one side under
    // a lamp: the page is a quadrilateral that takes up a little over half
    // of the photograph.
    let fixture = catalog::build("paper/drawing-perspective").unwrap();
    let truth = fixture.truth.page_corners.unwrap();
    let source = Source::new(&picture_of(&fixture.pixels), Ink::Dark);
    let guess = find_page(&source).expect("there is a page in the photograph");
    for (found, corner) in guess.corners.iter().zip(&truth) {
        let error = found.distance(*corner);
        assert!(
            error < 0.1,
            "the corner at {corner:?} was found {error:.3} px away, at {found:?}"
        );
    }
    assert!((0.55..0.58).contains(&guess.share), "{}", guess.share);

    // Where the page fills the photograph there is none to find, shadow or
    // no shadow, and a person picks the corners.
    for id in [
        "paper/drawing-even",
        "paper/drawing-shadow",
        "paper/pencil-faint",
    ] {
        let fixture = catalog::build(id).unwrap();
        let source = Source::new(&picture_of(&fixture.pixels), Ink::Dark);
        assert_eq!(find_page(&source), None, "{id}");
    }
}

#[test]
fn a_drawing_photographed_at_an_angle_traces_once_straightened() {
    // As it is, the desk is the darker part of the photograph and the
    // automatic threshold traces it.
    let slanted = penned("paper/drawing-perspective");
    assert!(slanted.overlap() < 0.5, "{}", slanted.overlap());

    // With its four corners picked (here, the true ones) the page is
    // redrawn square, and the drawing comes back at a bar a point and a
    // half below the drawing in even light: every pixel of it has been
    // through one more resampling.
    let picked = penned_after("paper/drawing-perspective", |source, fixture| {
        let corners = fixture.truth.page_corners.unwrap();
        straightened(&source, &corners, fixture)
    });
    picked.check(0.965);
    assert_eq!(picked.traced.report.loops, 2);
    assert_eq!(
        picked.traced.report.strokes,
        penned("paper/drawing-even").traced.report.strokes
    );
    // The house's corners are where they were drawn on the page, not where
    // they were in the photograph: the square ones within 0.1 mm, the ones
    // on the diagonal within 0.3 mm as in even light.
    let (square, diagonal) = house_corner_errors(&picked);
    assert!(square <= 0.1, "a square corner is {square:.3} mm out");
    assert!(diagonal <= 0.3, "a diagonal corner is {diagonal:.3} mm out");

    // With the corners as the first guess finds them, nothing picked by
    // hand, it is held to the same.
    let found = penned_after("paper/drawing-perspective", |source, fixture| {
        let guess = find_page(&source).expect("there is a page in the photograph");
        straightened(&source, &guess.corners, fixture)
    });
    found.check(0.965);
    assert_eq!(found.traced.report.strokes, picked.traced.report.strokes);
    let (square, diagonal) = house_corner_errors(&found);
    assert!(square <= 0.1, "a square corner is {square:.3} mm out");
    assert!(diagonal <= 0.3, "a diagonal corner is {diagonal:.3} mm out");
}

// ---- The minimum-feature check

/// The widths in millimetres of the traced shapes whose middles are above
/// (`top`) or below the middle of the thin-lines page, left to right, and
/// the gaps between each shape and the next.
fn bars_of(art: &VectorArt, top: bool) -> (Vec<f64>, Vec<f64>) {
    let mut bounds: Vec<_> = art.layers[0]
        .paths
        .iter()
        .filter_map(|path| path.bounds())
        .filter(|bounds| ((bounds.min.y + bounds.max.y) / 2.0 < 12.8) == top)
        .collect();
    bounds.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
    let widths = bounds.iter().map(|b| b.max.x - b.min.x).collect();
    let gaps = bounds
        .windows(2)
        .map(|pair| pair[1].min.x - pair[0].max.x)
        .collect();
    (widths, gaps)
}

fn assert_close(found: &[f64], expected: &[f64], within: f64, what: &str) {
    assert_eq!(found.len(), expected.len(), "{what}: {found:?}");
    for (a, b) in found.iter().zip(expected) {
        assert!(
            (a - b).abs() <= within,
            "{what}: {found:?}, not {expected:?}"
        );
    }
}

#[test]
fn strokes_and_gaps_too_thin_for_the_laser_are_found_and_thickened() {
    // Bars 0.8, 0.4, 0.2, 0.1 and 0.05 mm wide, and pairs of bars as far
    // apart, at 10 pixels to the millimetre. The 0.05 mm bar is half a
    // pixel of grey and the threshold loses it; the 0.05 mm gap comes out
    // a pixel wide.
    let fixture = catalog::build("shapes/thin-lines").unwrap();
    let size_mm = fixture.truth.art.as_ref().unwrap().size_mm;
    let source = Source::new(&picture_of(&fixture.pixels), Ink::Dark);
    let field = threshold(&source, Threshold::Auto).unwrap().field;
    let options = FeatureOptions {
        size_mm,
        min_feature_mm: 0.3,
    };

    // For a laser that holds 0.3 mm: the 0.2 and 0.1 mm bars are too thin,
    // and the three narrowest gaps too narrow. The 0.4 mm ones are not.
    let found = check_features(&field, &options).unwrap();
    assert_eq!(found.report.thin_strokes, 2);
    assert_eq!(found.report.thin_stroke_px, (2 + 1) * 80);
    assert!((found.report.thinnest_stroke_mm.unwrap() - 0.1).abs() < 1e-6);
    assert_eq!(found.report.narrow_gaps, 3);
    assert_eq!(found.report.narrow_gap_px, (2 + 1 + 1) * 80);
    assert!((found.report.narrowest_gap_mm.unwrap() - 0.1).abs() < 1e-6);
    // The bars start at 4, 10.4, 16.8 and 23.2 mm, from 3 mm down.
    for (x, thin) in [(40, false), (104, false), (168, true), (232, true)] {
        assert_eq!(found.thin_strokes[(x, 60)], thin, "the bar at {x}");
    }
    // What is found depends on the laser: a finer one finds less, a
    // coarser one more.
    let with = |minimum: f64| {
        let options = FeatureOptions {
            size_mm,
            min_feature_mm: minimum,
        };
        let report = check_features(&field, &options).unwrap().report;
        (report.thin_strokes, report.narrow_gaps)
    };
    assert_eq!(with(0.16), (1, 2));
    assert_eq!(with(0.5), (3, 4));
    assert_eq!(with(1.0), (4, 5));

    // As it is, the trace keeps the thin bars thin. (The tracer puts the
    // edge of a hard-edged bar within half a pixel of where its pixels end,
    // so widths are compared to that.)
    const HALF_PIXEL_MM: f64 = 0.055;
    let traced = |field: &Field| {
        let mut options = OutlineOptions::new(size_mm);
        options.min_feature_mm = 0.3;
        trace_field(field.clone(), &options).unwrap().art
    };
    let (widths, _) = bars_of(&traced(&field), true);
    assert_close(&widths, &[0.8, 0.4, 0.2, 0.1], HALF_PIXEL_MM, "bars");

    // Thickened, nothing is left to find, and the trace has every bar and
    // every gap at 0.3 mm or more in pixels: the thin ones widened about
    // their middles, the wide ones as they were.
    let thickened = thicken(&field, &options, Thicken::Both).unwrap();
    assert_eq!(thickened.before, found.report);
    assert!(thickened.after.is_clear(), "{:?}", thickened.after);
    let art = traced(&thickened.field);
    let (widths, _) = bars_of(&art, true);
    assert_close(
        &widths,
        &[0.8, 0.4, 0.4, 0.3],
        HALF_PIXEL_MM,
        "thickened bars",
    );
    let (widths, gaps) = bars_of(&art, false);
    assert_eq!(widths.len(), 10, "{widths:?}");
    let between: Vec<f64> = gaps.iter().copied().step_by(2).collect();
    assert_close(&between, &[0.8, 0.4, 0.4, 0.3, 0.3], HALF_PIXEL_MM, "gaps");
    // The overlap with the artwork as drawn is still high: only the thin
    // places changed.
    let shared = overlap(&art, fixture.truth.art.as_ref().unwrap());
    assert!(shared > 0.9, "{shared}");

    // Only strokes, or only gaps.
    let strokes = thicken(&field, &options, Thicken::Strokes).unwrap().after;
    assert_eq!((strokes.thin_strokes, strokes.narrow_gaps), (0, 3));
    let gaps = thicken(&field, &options, Thicken::Gaps).unwrap().after;
    assert_eq!((gaps.thin_strokes, gaps.narrow_gaps), (2, 0));
}

#[test]
fn shapes_with_nothing_thin_pass_the_check_and_sharp_points_do_not() {
    let report = |id: &str| {
        let fixture = catalog::build(id).unwrap();
        let options = FeatureOptions {
            size_mm: fixture.truth.art.as_ref().unwrap().size_mm,
            min_feature_mm: 0.3,
        };
        let source = Source::new(&picture_of(&fixture.pixels), Ink::Dark);
        let field = threshold(&source, Threshold::Auto).unwrap().field;
        check_features(&field, &options).unwrap().report
    };
    // A board of 4 mm squares: its corners are not strokes.
    assert!(report("shapes/checkerboard").is_clear());
    // A five-pointed star: each of its 36 degree points ends thinner than
    // 0.3 mm, and that is all.
    let star = report("shapes/star");
    assert_eq!((star.thin_strokes, star.narrow_gaps), (5, 0));
    assert!(star.thin_stroke_px < 60, "{}", star.thin_stroke_px);
}

// ---- Multi-tone tracing

/// Artwork in three tones on a 40 by 30 mm page, with the paths of each
/// tone, the strongest first: black, a middle grey and a light grey.
/// Shapes of one tone lie on shapes of another, so the lighter have holes
/// where the darker are.
fn three_tones() -> (Picture, Size, [Vec<Path>; 3]) {
    const TONES: [f64; 3] = [0.0, 0.45, 0.75];
    let size = Size::new(40.0, 30.0);
    let triangle = shapes::regular_polygon(Point::new(13.0, 16.0), 6.0, 3, -90.0);
    let disc = shapes::circle(Point::new(31.5, 9.5), 3.0);
    let star = shapes::star(Point::new(31.5, 22.5), 5.0, 2.2, 5, -90.0);
    let square = shapes::rectangle(26.0, 4.0, 11.0, 11.0);
    let plate = shapes::rounded_rectangle(3.0, 3.0, 20.0, 24.0, 3.0);
    let layers = [
        vec![triangle.clone().into(), disc.clone().into(), star.into()],
        vec![Path::new(vec![square, disc.reversed()])],
        vec![Path::new(vec![plate, triangle.reversed()])],
    ];
    // Painted the lightest first, each over what is there, with soft
    // edges: the edge of the black triangle on the light grey plate passes
    // through the middle grey.
    let mut page = Raster::new(400, 300, 1.0f64).unwrap();
    let options = RasterizeOptions {
        pixels_per_mm: PIXELS_PER_MM,
        stroke_width_mm: 0.1,
    };
    for (paths, tone) in layers.iter().zip(TONES).rev() {
        // Each tone's own outlines, without the holes the darker make.
        let whole: Vec<Path> = paths
            .iter()
            .map(|path| Path::from(path.contours[0].clone()))
            .collect();
        let coverage = rasterize(&one_layer(size, whole), options).unwrap();
        paint(&mut page, &coverage, tone);
    }
    (Picture::Gray8(to_gray(&page)), size, layers)
}

fn one_layer(size_mm: Size, paths: Vec<Path>) -> VectorArt {
    VectorArt {
        size_mm,
        layers: vec![VectorLayer {
            name: "Ink".to_owned(),
            operation: Operation::FillEngrave,
            paths,
        }],
    }
}

#[test]
fn artwork_in_three_tones_comes_back_as_three_layers() {
    let (picture, size, truth) = three_tones();
    let source = Source::new(&picture, Ink::Dark);
    let traced = trace_tones(&source, &TonesOptions::new(size, 3)).unwrap();
    assert_eq!(traced.art.size_mm, size);
    traced.art.validate().unwrap();

    // Three levels, found from the picture, between its four tones.
    let levels = &traced.report.levels;
    let codes = [0.0, 115.0 / 255.0, 191.0 / 255.0, 1.0];
    for (index, level) in levels.iter().enumerate() {
        assert!(
            codes[index] < *level && *level < codes[index + 1],
            "{levels:?}"
        );
    }

    // Each layer is its tone and nothing else: the shapes that were drawn,
    // with the holes the darker tones make, at the bar of clean shapes
    // less half a point, and in no more than twice the lines and curves.
    let shapes_and_holes = [(3, 0), (1, 1), (1, 1)];
    for (index, paths) in truth.iter().enumerate() {
        let layer = &traced.art.layers[index];
        let report = &traced.report.layers[index];
        assert_eq!(layer.name, format!("Tone {}", index + 1));
        assert_eq!(layer.operation, Operation::FillEngrave);
        assert_eq!(
            (report.shapes, report.holes),
            shapes_and_holes[index],
            "{}",
            layer.name
        );
        let wanted = one_layer(size, paths.clone());
        let found = overlap(&one_layer(size, layer.paths.clone()), &wanted);
        assert!(found >= 0.992, "{}: the overlap is {found:.4}", layer.name);
        let budget = 2 * wanted.segment_count();
        assert!(
            report.segments <= budget,
            "{}: {} lines and curves, more than {budget}",
            layer.name,
            report.segments
        );
        // Its lightness is the tone it was painted in, to a code or two.
        let painted = codes[index];
        assert!(
            (report.lightness - painted).abs() < 0.01,
            "{}: {}",
            layer.name,
            report.lightness
        );
    }
    // The soft edges were taken for edges, not for artwork.
    assert!(
        traced.report.edge_pixels > 300,
        "{}",
        traced.report.edge_pixels
    );

    // Asked for two tones, the two greys are one.
    let two = trace_tones(&source, &TonesOptions::new(size, 2)).unwrap();
    assert_eq!(two.art.layers.len(), 2);
    let shapes: Vec<usize> = two.report.layers.iter().map(|l| l.shapes).collect();
    assert_eq!(shapes, [3, 2]);
    // And the same picture traces the same every time.
    let again = trace_tones(&source, &TonesOptions::new(size, 3)).unwrap();
    assert!(again == traced, "the second trace differs");
}

#[test]
fn a_two_tone_logo_asked_for_more_tones_has_no_rings() {
    // Black on white with soft edges, asked for three tones: there are no
    // greys but the edges', and the levels fall among those. Every edge
    // pixel is given to black or to white, the two layers between come out
    // empty, and the black layer is the plain outline trace's.
    let fixture = catalog::build("shapes/badge").unwrap();
    let truth = fixture.truth.art.as_ref().unwrap();
    let source = Source::new(&picture_of(&fixture.pixels), Ink::Dark);
    let traced = trace_tones(&source, &TonesOptions::new(truth.size_mm, 3)).unwrap();
    let shapes: Vec<usize> = traced.report.layers.iter().map(|l| l.shapes).collect();
    assert_eq!(shapes[1..], [0, 0], "{shapes:?}");
    let black = one_layer(truth.size_mm, traced.art.layers[0].paths.clone());
    let found = overlap(&black, truth);
    assert!(found >= 0.997, "the overlap is {found:.4}");
}
