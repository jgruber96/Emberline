//! A traced outline never crosses itself, and a filled layer a trace makes
//! covers nothing twice.
//!
//! xTool Studio fills by the even-odd rule and engraves a place covered
//! twice as a hole; a loop turned inside out is a speck outside the shape.
//! The exporter welds what it is given (`ember_export::weld`), but the
//! trace should not need it. So the artwork is checked here before it is
//! written: by `ember_export::weld::has_overlaps`, which is how the
//! exporter decides, and by looking for any place where a contour crosses
//! itself, which also finds a loop that is turned inside out.
//!
//! The pictures are the ones that made such loops: photographed drawings,
//! whose pen strokes end in sharp tips, and shapes and lettering with sharp
//! corners, traced at tolerances from the finest to the loosest a person
//! can choose.

use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::raster::{GrayImage, Picture, Raster};
use ember_core::vector::{Contour, Path, Point, VectorArt, VectorLayer};
use ember_export::weld::has_overlaps;
use ember_fixtures::Pixels;
use ember_fixtures::catalog::{self, PIXELS_PER_MM};
use ember_fixtures::render::{RasterizeOptions, paint, rasterize, to_gray};
use ember_fixtures::shapes;
use ember_trace::flatten::{FlattenOptions, flatten};
use ember_trace::outline::{OutlineOptions, trace_field, trace_outline};
use ember_trace::page::{page_size, straighten, trimmed};
use ember_trace::source::{Ink, Source};
use ember_trace::threshold::{Threshold, threshold};

fn picture_of(pixels: &Pixels) -> Picture {
    match pixels {
        Pixels::Gray(image) => Picture::Gray8(image.clone()),
        Pixels::Rgb(image) => Picture::Rgb8(image.clone()),
    }
}

/// Every pixel made black or white: the corners of a bitmap are its
/// sharpest.
fn hard_edged(image: &GrayImage) -> Picture {
    Picture::Gray8(image.map(|&value| if value < 128 { 0 } else { 255 }))
}

/// Where `contour` crosses itself, if it does.
///
/// Written apart from the trace's own check, and more plainly: the contour
/// is flattened to within a micrometre, half the exporter's tolerance, and
/// every two edges that are not neighbours are tested, those whose spans
/// across the page overlap.
fn crossing(contour: &Contour) -> Option<Point> {
    let mut points = contour.flatten(1e-3);
    if points.first() != points.last() {
        points.push(points[0]);
    }
    points.dedup();
    let edges: Vec<(Point, Point)> = points.windows(2).map(|pair| (pair[0], pair[1])).collect();
    let count = edges.len();
    let side = |a: Point, b: Point, c: Point| (b - a).cross(c - a);
    let crosses = |(a, b): (Point, Point), (c, d): (Point, Point)| {
        let (d1, d2) = (side(c, d, a), side(c, d, b));
        let (d3, d4) = (side(a, b, c), side(a, b, d));
        d1 * d2 < 0.0 && d3 * d4 < 0.0
    };
    let mut order: Vec<usize> = (0..count).collect();
    let left = |index: usize| edges[index].0.x.min(edges[index].1.x);
    let right = |index: usize| edges[index].0.x.max(edges[index].1.x);
    order.sort_by(|&i, &j| left(i).total_cmp(&left(j)));
    for (rank, &i) in order.iter().enumerate() {
        for &j in &order[rank + 1..] {
            if left(j) > right(i) {
                break;
            }
            let gap = i.abs_diff(j);
            if gap > 1 && gap < count - 1 && crosses(edges[i], edges[j]) {
                return Some(edges[i].0);
            }
        }
    }
    None
}

/// Holds traced artwork to covering nothing twice and to no contour
/// crossing itself.
fn check(name: &str, art: &VectorArt) {
    for layer in &art.layers {
        assert_eq!(layer.operation, Operation::FillEngrave, "{name}");
        assert!(
            !has_overlaps(layer).unwrap(),
            "{name}: layer {} covers something twice",
            layer.name
        );
        for (p, path) in layer.paths.iter().enumerate() {
            for (c, contour) in path.contours.iter().enumerate() {
                if let Some(at) = crossing(contour) {
                    panic!("{name}: path {p}, contour {c} crosses itself near {at:?}");
                }
            }
        }
    }
}

/// The tolerances a person can reach, in pixels, from the finest to the
/// loosest; `None` is the trace's own choice. Every one of them made
/// loops before.
const TOLERANCES: [Option<f64>; 4] = [None, Some(0.1), Some(0.6), Some(1.5)];

/// A drawing made ready as the app makes one ready: straightened if it was
/// photographed at an angle, and its light evened out.
fn drawing(id: &str) -> Source {
    let fixture = catalog::build(id).unwrap();
    let mut source = Source::new(&picture_of(&fixture.pixels), Ink::Dark);
    if let Some(corners) = fixture.truth.page_corners {
        let size = page_size(&corners, None).unwrap();
        source = trimmed(&straighten(&source, &corners, size).unwrap(), 2);
    }
    let options = FlattenOptions::for_picture(source.width(), source.height());
    flatten(&source, &options).unwrap().source
}

/// Traces `source` as a drawing 50 mm wide is traced, with specks smaller
/// than 0.2 mm left out.
fn trace_drawing(source: &Source, method: Threshold, tolerance: Option<f64>) -> VectorArt {
    let aspect = f64::from(source.width()) / f64::from(source.height());
    let field = threshold(source, method).unwrap().field;
    let mut options = OutlineOptions::new(Size::new(50.0, 50.0 / aspect));
    options.min_feature_mm = 0.2;
    options.tolerance_px = tolerance;
    trace_field(field, &options).unwrap().art
}

#[test]
fn traced_drawings_never_cross_themselves() {
    for id in [
        "paper/drawing-even",
        "paper/drawing-shadow",
        "paper/drawing-perspective",
    ] {
        let source = drawing(id);
        for method in [Threshold::Auto, Threshold::Level { level: 0.6 }] {
            for tolerance in TOLERANCES {
                let art = trace_drawing(&source, method, tolerance);
                check(&format!("{id}, {method:?}, {tolerance:?}"), &art);
            }
        }
    }
    // Faint pencil, found by the adaptive threshold.
    let source = drawing("paper/pencil-faint");
    let method = Threshold::adaptive_for(source.width(), source.height());
    check("paper/pencil-faint", &trace_drawing(&source, method, None));
}

#[test]
fn shapes_and_letters_with_sharp_corners_never_cross_themselves() {
    for id in [
        "shapes/square",
        "shapes/rotated-square",
        "shapes/triangle",
        "shapes/star",
        "shapes/badge",
        "shapes/checkerboard",
        "shapes/thin-lines",
        "shapes/logo-on-colour",
        "text/block-caps",
        "text/fine-print",
    ] {
        let fixture = catalog::build(id).unwrap();
        let size = fixture.truth.art.as_ref().unwrap().size_mm;
        let traced = |picture: &Picture, tolerance: Option<f64>| {
            let mut options = OutlineOptions::new(size);
            options.tolerance_px = tolerance;
            trace_outline(&Source::new(picture, Ink::Dark), &options)
                .unwrap()
                .art
        };
        let picture = picture_of(&fixture.pixels);
        for tolerance in TOLERANCES {
            check(
                &format!("{id}, {tolerance:?}"),
                &traced(&picture, tolerance),
            );
        }
        // The same with every pixel black or white, as clip art often is.
        if let Pixels::Gray(image) = &fixture.pixels {
            let art = traced(&hard_edged(image), None);
            check(&format!("{id}, hard-edged"), &art);
        }
    }
}

#[test]
fn needle_sharp_points_never_cross_themselves() {
    // Stars whose points are a few degrees across, turned so that no side
    // lies along the pixels: the corners where a curve is most tempted to
    // overshoot and come back.
    let size = Size::new(24.0, 24.0);
    let centre = Point::new(12.0, 12.0);
    let stars = [
        shapes::star(centre, 11.0, 2.0, 7, 7.0),
        shapes::star(centre, 11.0, 1.0, 12, 3.0),
        shapes::star(centre, 11.0, 4.0, 5, 11.0),
    ];
    for (index, star) in stars.into_iter().enumerate() {
        let art = VectorArt {
            size_mm: size,
            layers: vec![VectorLayer {
                name: "Ink".to_owned(),
                operation: Operation::FillEngrave,
                paths: vec![Path::from(star)],
            }],
        };
        let options = RasterizeOptions {
            pixels_per_mm: PIXELS_PER_MM,
            stroke_width_mm: 0.1,
        };
        let coverage = rasterize(&art, options).unwrap();
        let mut page = Raster::new(coverage.width(), coverage.height(), 1.0f64).unwrap();
        paint(&mut page, &coverage, 0.0);
        let image = to_gray(&page);
        for (kind, picture) in [
            ("soft", Picture::Gray8(image.clone())),
            ("hard-edged", hard_edged(&image)),
        ] {
            let source = Source::new(&picture, Ink::Dark);
            for tolerance in TOLERANCES {
                let mut options = OutlineOptions::new(size);
                options.tolerance_px = tolerance;
                let traced = trace_outline(&source, &options).unwrap().art;
                check(&format!("star {index}, {kind}, {tolerance:?}"), &traced);
            }
        }
    }
}
