//! The budget for tracing a drawing at camera resolution (brief section 7,
//! "performance budgets").
//!
//! The case is a phone's photograph of a pen drawing: the fixtures' drawing
//! on its 48 by 36 mm page, photographed at 4000 by 3000 pixels, 12
//! megapixels, with a shadow across it and grain, as `paper/drawing-shadow`
//! is at a tenth of the size. The pen's line is about 40 pixels wide. It is
//! made ready and traced the way the command line does it: flattened, then
//! divided at the automatic threshold and traced.
//!
//! | What | Budget | On the development PC |
//! |---|---|---|
//! | Reading the light and flattening it | 5 s | 0.25 s |
//! | The centreline trace | 10 s | 0.4 s |
//! | The outline trace | 10 s | 0.5 s |
//!
//! The limits are generous because a CI runner is several times slower
//! than the development PC, and a budget that fails by chance teaches
//! nobody anything; they are there to catch the tracer becoming many times
//! slower, as an algorithm that goes with the square of a contour's length
//! would, not ten per cent.
//!
//! A second budget is for a busy page: thousands of small stars, every one
//! a filled outline with sharp points, on a strip 30 mm wide and 1200 mm
//! long, traced at the loosest tolerance, where the most contours are
//! mended. The contours of a layer are checked against each other, and a
//! check that only sorted them along `x` grew with the square of their
//! number on a page standing on end (5.3 s, against 1.4 s lying down). The
//! strip is traced standing and lying, and standing may take no longer
//! than twice as long: measured, 1.5 s each way. That holds on a slow
//! machine as on a fast one.
//!
//! The budgets are marked `#[ignore]` and run in the release build; the
//! other tests are the same things smaller, run always, and keep the
//! budgets from rotting.

use std::time::{Duration, Instant};

use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::raster::{Picture, Raster};
use ember_core::vector::{Path, Point, VectorArt, VectorLayer};
use ember_fixtures::catalog::{self, PIXELS_PER_MM};
use ember_fixtures::paper::{Lighting, Shot, photograph};
use ember_fixtures::render::{RasterizeOptions, paint, rasterize, to_gray};
use ember_fixtures::shapes;
use ember_trace::centreline::{Centreline, CentrelineOptions, trace_centreline};
use ember_trace::flatten::{FlattenOptions, flatten};
use ember_trace::outline::{Outline, OutlineOptions, trace_outline};
use ember_trace::source::{Ink, Source};

/// How long reading the photograph's light and flattening it may take.
const PREPARE_BUDGET: Duration = Duration::from_secs(5);

/// How long either trace may take.
const TRACE_BUDGET: Duration = Duration::from_secs(10);

/// The width of the pen the drawing is drawn with, in millimetres.
const PEN_MM: f64 = 0.5;

/// The fixtures' drawing photographed at `width` by `height` pixels, in
/// the light of `paper/drawing-shadow`, and the size of its page.
fn photographed_drawing(width: u32, height: u32) -> (Picture, Size) {
    let fixture = catalog::build("paper/drawing-shadow").unwrap();
    let art = fixture.truth.art.unwrap();
    let options = RasterizeOptions {
        pixels_per_mm: f64::from(width) / art.size_mm.width.get(),
        stroke_width_mm: PEN_MM,
    };
    let page = rasterize(&art, options).unwrap();
    let shot = Shot {
        width,
        height,
        paper: 0.93,
        ink: 0.18,
        desk: 0.22,
        lighting: Lighting {
            near: 1.0,
            far: 0.5,
            direction: Point::new(1.0, 0.6),
            vignette: 0.18,
        },
        blur_passes: 1,
        noise: 0.02,
        corners: None,
        seed: 21,
    };
    let photo = photograph(&page, &shot).unwrap();
    (Picture::Gray8(photo), art.size_mm)
}

/// What was traced, and how long each step took.
struct Timed {
    centreline: Centreline,
    outline: Outline,
    prepare: Duration,
    centreline_took: Duration,
    outline_took: Duration,
}

fn trace_both(picture: &Picture, size_mm: Size) -> Timed {
    let started = Instant::now();
    let source = Source::new(picture, Ink::Dark);
    let options = FlattenOptions::for_picture(source.width(), source.height());
    let flat = flatten(&source, &options).unwrap().source;
    let prepare = started.elapsed();

    let started = Instant::now();
    let centreline = trace_centreline(&flat, &CentrelineOptions::new(size_mm)).unwrap();
    let centreline_took = started.elapsed();

    let started = Instant::now();
    let outline = trace_outline(&flat, &OutlineOptions::new(size_mm)).unwrap();
    let outline_took = started.elapsed();
    Timed {
        centreline,
        outline,
        prepare,
        centreline_took,
        outline_took,
    }
}

/// The drawing is what was traced, whatever the size: its 19 strokes, two
/// of them closed, drawn with its pen; and as shapes, the letters, the
/// house, the wave and the sun.
fn check_the_drawing(timed: &Timed) {
    let report = &timed.centreline.report;
    assert_eq!((report.strokes, report.loops), (19, 2));
    let pen = report.stroke_width_mm.unwrap();
    assert!((pen - PEN_MM).abs() < 0.1, "the pen measures {pen} mm");
    assert_eq!(timed.outline.report.shapes, 8);
}

#[test]
fn a_drawing_photographed_small_is_flattened_and_traced() {
    let (picture, size_mm) = photographed_drawing(400, 300);
    check_the_drawing(&trace_both(&picture, size_mm));
}

#[test]
#[ignore = "a performance budget: run in a release build"]
#[allow(clippy::print_stdout)] // a budget reports what it measured
fn perf_a_drawing_at_camera_resolution_is_traced_within_its_budget() {
    let (picture, size_mm) = photographed_drawing(4000, 3000);
    let timed = trace_both(&picture, size_mm);
    println!(
        "12-megapixel drawing: made ready in {:.2} s, centreline {:.2} s, outline {:.2} s",
        timed.prepare.as_secs_f64(),
        timed.centreline_took.as_secs_f64(),
        timed.outline_took.as_secs_f64()
    );
    check_the_drawing(&timed);
    for (what, took, budget) in [
        ("making the photograph ready", timed.prepare, PREPARE_BUDGET),
        ("the centreline trace", timed.centreline_took, TRACE_BUDGET),
        ("the outline trace", timed.outline_took, TRACE_BUDGET),
    ] {
        assert!(
            took <= budget,
            "{what} took {:.2} s; the budget is {} s",
            took.as_secs_f64(),
            budget.as_secs()
        );
    }
}

/// The side of the square of stars a busy page repeats, in millimetres.
const TILE_MM: f64 = 30.0;

/// A strip `long` millimetres by 30, standing on end or lying down, of
/// five-pointed stars 2.2 mm across, twelve to a row and a row every
/// 2.5 mm, each turned a little from the last. The stars of a square of
/// the strip are drawn once and repeated along it; lying down, the square
/// is turned over onto its diagonal. Returns the page and its size.
fn busy_page(long: f64, standing: bool) -> (Picture, Size) {
    let tile_size = Size::new(TILE_MM, TILE_MM);
    let mut paths = Vec::new();
    for row in 0..12 {
        for column in 0..12 {
            let centre = Point::new(1.25 + 2.5 * f64::from(column), 1.25 + 2.5 * f64::from(row));
            let turn = f64::from(column * 7 + row * 3);
            paths.push(Path::from(shapes::star(centre, 1.1, 0.45, 5, turn)));
        }
    }
    let art = VectorArt {
        size_mm: tile_size,
        layers: vec![VectorLayer {
            name: "Ink".to_owned(),
            operation: Operation::FillEngrave,
            paths,
        }],
    };
    let options = RasterizeOptions {
        pixels_per_mm: PIXELS_PER_MM,
        stroke_width_mm: 0.1,
    };
    let coverage = rasterize(&art, options).unwrap();
    let mut page = Raster::new(coverage.width(), coverage.height(), 1.0f64).unwrap();
    paint(&mut page, &coverage, 0.0);
    let tile = to_gray(&page);
    let side = tile.width();
    let length = side * (long / TILE_MM).round() as u32;
    let page = if standing {
        Raster::from_fn(side, length, |x, y| tile[(x, y % side)])
    } else {
        Raster::from_fn(length, side, |x, y| tile[(y, x % side)])
    };
    let size = if standing {
        Size::new(TILE_MM, long)
    } else {
        Size::new(long, TILE_MM)
    };
    (Picture::Gray8(page.unwrap()), size)
}

/// Traces a busy page at the loosest tolerance, checks that every star
/// came back, and says how long it took.
fn trace_busy(long: f64, standing: bool) -> Duration {
    let (picture, size_mm) = busy_page(long, standing);
    let source = Source::new(&picture, Ink::Dark);
    let mut options = OutlineOptions::new(size_mm);
    options.tolerance_px = Some(1.5);
    let started = Instant::now();
    let outline = trace_outline(&source, &options).unwrap();
    let took = started.elapsed();
    assert_eq!(outline.report.shapes, 12 * (long / 2.5) as usize);
    took
}

#[test]
fn a_busy_strip_is_traced_standing_and_lying() {
    trace_busy(60.0, true);
    trace_busy(60.0, false);
}

#[test]
#[ignore = "a performance budget: run in a release build"]
#[allow(clippy::print_stdout)] // a budget reports what it measured
fn perf_a_busy_page_standing_on_end_is_traced_as_fast_as_lying_down() {
    let standing = trace_busy(1200.0, true);
    let lying = trace_busy(1200.0, false);
    println!(
        "5760 stars on a strip: standing {:.2} s, lying {:.2} s",
        standing.as_secs_f64(),
        lying.as_secs_f64()
    );
    for took in [standing, lying] {
        assert!(took <= TRACE_BUDGET, "{:.2} s", took.as_secs_f64());
    }
    assert!(
        standing <= lying * 2,
        "standing took {:.2} s, lying {:.2} s",
        standing.as_secs_f64(),
        lying.as_secs_f64()
    );
}
