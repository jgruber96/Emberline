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

use ember_core::raster::{GrayImage, Picture};
use ember_core::vector::{Point, Segment, VectorArt};
use ember_fixtures::Pixels;
use ember_fixtures::catalog::{self, Fixture, PIXELS_PER_MM};
use ember_fixtures::jpeg;
use ember_fixtures::render::{RasterizeOptions, rasterize};
use ember_trace::centreline::{Centreline, CentrelineOptions, trace_centreline};
use ember_trace::fit::joint_turns;
use ember_trace::flatten::{FlattenOptions, flatten};
use ember_trace::outline::{HARD_TOLERANCE_PX, Outline, OutlineOptions, trace_outline};
use ember_trace::page::{Corners, find_page, page_size, straighten, trimmed};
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
