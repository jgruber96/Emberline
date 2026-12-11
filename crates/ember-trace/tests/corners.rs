//! A corner of a traced outline lies on the ink, or as near it as the
//! picture can have lost of the point.
//!
//! A corner is put where the lines of the two sides cross. Where the sides
//! run nearly side by side, as along a pen stroke that ends in a round tip,
//! the lines cross far beyond the end of the ink, and the stroke used to end
//! in a spike over a millimetre long. A picture does lose the
//! point of a sharp corner, where the shape gets narrower than a pixel or is
//! rounded off, and the trace should give it back; it should give back no
//! more than that.
//!
//! The outlines are fitted here from the points the trace follows, so that
//! each corner can be measured against them.

use ember_core::raster::Picture;
use ember_core::vector::Point;
use ember_fixtures::Pixels;
use ember_fixtures::catalog;
use ember_trace::contour::contours;
use ember_trace::fit::{FitOptions, fit_closed, joint_turns};
use ember_trace::flatten::{FlattenOptions, flatten};
use ember_trace::page::{page_size, straighten, trimmed};
use ember_trace::source::{Ink, Source};
use ember_trace::threshold::{Threshold, threshold};

/// A drawing made ready as the app makes one ready: straightened if it was
/// photographed at an angle, and its light evened out.
fn drawing(id: &str) -> Source {
    let fixture = catalog::build(id).unwrap();
    let picture = match &fixture.pixels {
        Pixels::Gray(image) => Picture::Gray8(image.clone()),
        Pixels::Rgb(image) => Picture::Rgb8(image.clone()),
    };
    let mut source = Source::new(&picture, Ink::Dark);
    if let Some(corners) = fixture.truth.page_corners {
        let size = page_size(&corners, None).unwrap();
        source = trimmed(&straighten(&source, &corners, size).unwrap(), 2);
    }
    let options = FlattenOptions::for_picture(source.width(), source.height());
    flatten(&source, &options).unwrap().source
}

/// What a corner turning by `turn` radians loses of its point, as far as
/// where its sides' lines cross: rounded off at a pixel's radius, or faded
/// where it is narrower than a pixel, whichever loses more.
fn lost_point(turn: f64) -> f64 {
    let rounded = 1.0 / libm::cos(turn / 2.0).max(0.05) - 1.0;
    let faded = 0.5 * libm::tan(turn / 2.0).min(20.0);
    rounded.max(faded)
}

/// Turns smaller than this, in radians, are where two curves meet, not
/// corners: about ten degrees.
const LEAST_CORNER: f64 = 0.17;

#[test]
fn the_corners_of_a_traced_drawing_lie_on_its_ink() {
    for id in [
        "paper/drawing-even",
        "paper/drawing-shadow",
        "paper/drawing-perspective",
    ] {
        let source = drawing(id);
        for method in [Threshold::Auto, Threshold::Level { level: 0.6 }] {
            let field = threshold(&source, method).unwrap().field;
            let traced = contours(&field);
            for tolerance in [0.1, 0.25, 0.6, 1.5] {
                let options = FitOptions {
                    tolerance,
                    corner_radius: 1.0,
                    on_edge: true,
                };
                for shape in &traced.shapes {
                    for points in std::iter::once(&shape.outline).chain(&shape.holes) {
                        let Some(contour) = fit_closed(points, &options) else {
                            continue;
                        };
                        for (at, turn) in joint_turns(&contour) {
                            let turn = turn.abs();
                            if turn < LEAST_CORNER {
                                continue;
                            }
                            let away = points
                                .iter()
                                .map(|point: &Point| point.distance(at))
                                .fold(f64::INFINITY, f64::min);
                            // The tolerance twice, since the turn is known
                            // only from sides fitted within it, and a pixel.
                            let allowed = 2.0 * tolerance + 1.0 + lost_point(turn);
                            assert!(
                                away <= allowed,
                                "{id}, {method:?}, tolerance {tolerance}: a corner turning \
                                 {:.0} degrees lies {away:.2} pixels from the ink at {at:?}, \
                                 more than {allowed:.2}",
                                turn.to_degrees()
                            );
                        }
                    }
                }
            }
        }
    }
}
