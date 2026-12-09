//! Constructors for the vector shapes the fixtures are drawn from.
//!
//! Each returns a closed [`Contour`] that runs clockwise as drawn (positive
//! [`Contour::signed_area`]); reverse one to make a hole. The contour is the
//! ground truth for the image drawn from it: a polygon's vertices are its
//! true corners.
//!
//! Units are whatever the caller works in; the catalog uses millimetres.

use ember_core::vector::{Contour, Point};

use crate::math::sin_cos_degrees;

/// The control-point distance, as a fraction of the radius, at which four
/// cubic Béziers come closest to a circle.
pub const KAPPA: f64 = 0.552_284_749_830_793_4;

/// The point `radius` from `centre` in the direction `degrees`, measured
/// clockwise as drawn from the positive x axis.
pub fn polar(centre: Point, radius: f64, degrees: f64) -> Point {
    let (sin, cos) = sin_cos_degrees(degrees);
    Point::new(centre.x + radius * cos, centre.y + radius * sin)
}

/// `contour` turned by `degrees` about `centre`, clockwise as drawn.
pub fn rotated(contour: &Contour, centre: Point, degrees: f64) -> Contour {
    let (sin, cos) = sin_cos_degrees(degrees);
    contour.map_points(|point| {
        let offset = point - centre;
        Point::new(
            centre.x + offset.x * cos - offset.y * sin,
            centre.y + offset.x * sin + offset.y * cos,
        )
    })
}

/// A circle, as four cubic Béziers. It strays from a true circle by less than
/// three parts in ten thousand of the radius.
pub fn circle(centre: Point, radius: f64) -> Contour {
    ellipse(centre, radius, radius)
}

/// An ellipse with its axes along x and y, as four cubic Béziers.
pub fn ellipse(centre: Point, radius_x: f64, radius_y: f64) -> Contour {
    let (kx, ky) = (KAPPA * radius_x, KAPPA * radius_y);
    let at = |dx: f64, dy: f64| Point::new(centre.x + dx, centre.y + dy);
    Contour::new(at(radius_x, 0.0))
        .cubic_to(at(radius_x, ky), at(kx, radius_y), at(0.0, radius_y))
        .cubic_to(at(-kx, radius_y), at(-radius_x, ky), at(-radius_x, 0.0))
        .cubic_to(at(-radius_x, -ky), at(-kx, -radius_y), at(0.0, -radius_y))
        .cubic_to(at(kx, -radius_y), at(radius_x, -ky), at(radius_x, 0.0))
        .close()
}

/// A rectangle with its top-left corner at `(x, y)`.
pub fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Contour {
    Contour::new(Point::new(x, y))
        .line_to(Point::new(x + width, y))
        .line_to(Point::new(x + width, y + height))
        .line_to(Point::new(x, y + height))
        .close()
}

/// A rectangle with its top-left corner at `(x, y)` and quarter-circle
/// corners of `radius`, which is limited to half the shorter side.
pub fn rounded_rectangle(x: f64, y: f64, width: f64, height: f64, radius: f64) -> Contour {
    let r = radius.min(width / 2.0).min(height / 2.0).max(0.0);
    let k = r * (1.0 - KAPPA);
    let (right, bottom) = (x + width, y + height);
    let pt = Point::new;
    Contour::new(pt(x + r, y))
        .line_to(pt(right - r, y))
        .cubic_to(pt(right - k, y), pt(right, y + k), pt(right, y + r))
        .line_to(pt(right, bottom - r))
        .cubic_to(
            pt(right, bottom - k),
            pt(right - k, bottom),
            pt(right - r, bottom),
        )
        .line_to(pt(x + r, bottom))
        .cubic_to(pt(x + k, bottom), pt(x, bottom - k), pt(x, bottom - r))
        .line_to(pt(x, y + r))
        .cubic_to(pt(x, y + k), pt(x + k, y), pt(x + r, y))
        .close()
}

/// A regular polygon with `sides` corners on a circle of `radius`, the first
/// corner in the direction `degrees`.
///
/// # Panics
///
/// Panics if `sides` is less than three.
pub fn regular_polygon(centre: Point, radius: f64, sides: u32, degrees: f64) -> Contour {
    assert!(
        sides >= 3,
        "a polygon needs at least three sides, got {sides}"
    );
    let step = 360.0 / f64::from(sides);
    let corners: Vec<Point> = (0..sides)
        .map(|index| polar(centre, radius, degrees + step * f64::from(index)))
        .collect();
    Contour::polygon(&corners).expect("three or more corners make a polygon")
}

/// A star with `points` tips on a circle of `outer` radius and the notches
/// between them on a circle of `inner` radius, the first tip in the direction
/// `degrees`.
///
/// # Panics
///
/// Panics if `points` is less than two.
pub fn star(centre: Point, outer: f64, inner: f64, points: u32, degrees: f64) -> Contour {
    assert!(
        points >= 2,
        "a star needs at least two points, got {points}"
    );
    let step = 180.0 / f64::from(points);
    let corners: Vec<Point> = (0..points * 2)
        .map(|index| {
            let radius = if index % 2 == 0 { outer } else { inner };
            polar(centre, radius, degrees + step * f64::from(index))
        })
        .collect();
    Contour::polygon(&corners).expect("four or more corners make a polygon")
}

/// A smooth closed curve through `points`, with no corners: a cubic Bézier
/// between each neighbouring pair, shaped so the direction is continuous at
/// every point (a closed Catmull-Rom spline).
///
/// # Panics
///
/// Panics if there are fewer than three points.
pub fn smooth_loop(points: &[Point]) -> Contour {
    assert!(
        points.len() >= 3,
        "a smooth loop needs at least three points"
    );
    let count = points.len();
    let at = |index: usize| points[index % count];
    let mut contour = Contour::new(points[0]);
    for index in 0..count {
        let (previous, from, to, next) = (
            at(index + count - 1),
            at(index),
            at(index + 1),
            at(index + 2),
        );
        let ctrl1 = from + (to - previous) * (1.0 / 6.0);
        let ctrl2 = to - (next - from) * (1.0 / 6.0);
        contour = contour.cubic_to(ctrl1, ctrl2, to);
    }
    contour.close()
}

/// A rounded, lopsided blob with no corners and no straight edges, about
/// `radius` across, for testing curve fitting. `lobes` sets how many bumps it
/// has; the same arguments always give the same blob.
///
/// # Panics
///
/// Panics if `lobes` is less than three.
pub fn blob(centre: Point, radius: f64, lobes: u32) -> Contour {
    assert!(lobes >= 3, "a blob needs at least three lobes, got {lobes}");
    // Alternate wide and narrow radii, with a slow drift so no two lobes
    // match.
    let count = lobes * 2;
    let step = 360.0 / f64::from(count);
    let points: Vec<Point> = (0..count)
        .map(|index| {
            let swing = if index % 2 == 0 { 1.0 } else { 0.62 };
            let drift = 1.0 + 0.11 * f64::from(index % 5) / 4.0;
            polar(centre, radius * swing * drift, step * f64::from(index))
        })
        .collect();
    smooth_loop(&points)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::vector::Segment;

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() <= tolerance
    }

    #[test]
    fn every_shape_is_closed_and_runs_clockwise() {
        let centre = pt(20.0, 20.0);
        let shapes = [
            circle(centre, 5.0),
            ellipse(centre, 8.0, 3.0),
            rectangle(1.0, 2.0, 10.0, 4.0),
            rounded_rectangle(1.0, 2.0, 10.0, 4.0, 1.5),
            regular_polygon(centre, 6.0, 3, -90.0),
            star(centre, 10.0, 4.0, 5, -90.0),
            blob(centre, 10.0, 4),
            smooth_loop(&[pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0), pt(0.0, 10.0)]),
        ];
        for shape in shapes {
            assert!(shape.closed);
            assert!(shape.signed_area() > 0.0, "{shape:?}");
        }
    }

    #[test]
    fn circle_and_ellipse_areas() {
        let pi = std::f64::consts::PI;
        let area = circle(pt(3.0, 4.0), 5.0).signed_area();
        assert!(close(area, pi * 25.0, pi * 25.0 * 3e-4));
        let area = ellipse(pt(3.0, 4.0), 8.0, 3.0).signed_area();
        assert!(close(area, pi * 24.0, pi * 24.0 * 3e-4));
        let bounds = ellipse(pt(3.0, 4.0), 8.0, 3.0).bounds();
        assert!(close(bounds.min.x, -5.0, 1e-9) && close(bounds.max.x, 11.0, 1e-9));
        assert!(close(bounds.min.y, 1.0, 1e-9) && close(bounds.max.y, 7.0, 1e-9));
    }

    #[test]
    fn a_circle_stays_within_three_parts_in_ten_thousand_of_round() {
        let centre = pt(0.0, 0.0);
        for vertex in circle(centre, 100.0).flatten(0.001) {
            let radius = vertex.distance(centre);
            assert!((99.999..=100.03).contains(&radius), "{radius}");
        }
    }

    #[test]
    fn rectangle_area_and_corners() {
        let shape = rectangle(1.0, 2.0, 10.0, 4.0);
        assert_eq!(shape.signed_area(), 40.0);
        let corners: Vec<Point> = shape.points().collect();
        assert_eq!(
            corners,
            [pt(1.0, 2.0), pt(11.0, 2.0), pt(11.0, 6.0), pt(1.0, 6.0)]
        );
    }

    #[test]
    fn rounded_rectangle_loses_its_corners() {
        let (width, height, radius) = (10.0, 4.0, 1.5);
        let shape = rounded_rectangle(1.0, 2.0, width, height, radius);
        // A square corner less a quarter circle, four times.
        let lost = (4.0 - std::f64::consts::PI) * radius * radius;
        assert!(close(shape.signed_area(), width * height - lost, 0.005));
        let bounds = shape.bounds();
        assert!(close(bounds.min.x, 1.0, 1e-9) && close(bounds.max.x, 11.0, 1e-9));
        assert!(close(bounds.min.y, 2.0, 1e-9) && close(bounds.max.y, 6.0, 1e-9));
    }

    #[test]
    fn a_corner_radius_is_limited_to_half_the_shorter_side() {
        let capped = rounded_rectangle(0.0, 0.0, 10.0, 4.0, 50.0);
        let half = rounded_rectangle(0.0, 0.0, 10.0, 4.0, 2.0);
        assert_eq!(capped, half);
        let square = rounded_rectangle(0.0, 0.0, 10.0, 4.0, -1.0);
        assert!(close(square.signed_area(), 40.0, 1e-9));
    }

    #[test]
    fn regular_polygon_corners_lie_on_the_circle() {
        let centre = pt(5.0, 5.0);
        let hexagon = regular_polygon(centre, 3.0, 6, 0.0);
        let corners: Vec<Point> = hexagon.points().collect();
        assert_eq!(corners.len(), 6);
        for corner in &corners {
            assert!(close(corner.distance(centre), 3.0, 1e-12));
        }
        assert!(close(corners[0].x, 8.0, 1e-12) && close(corners[0].y, 5.0, 1e-12));
        // The area of a regular hexagon of circumradius r is (3 sqrt 3 / 2) r^2.
        assert!(close(
            hexagon.signed_area(),
            1.5 * 3.0_f64.sqrt() * 9.0,
            1e-9
        ));
    }

    #[test]
    fn star_alternates_tips_and_notches() {
        let centre = pt(0.0, 0.0);
        let shape = star(centre, 10.0, 4.0, 5, -90.0);
        let corners: Vec<Point> = shape.points().collect();
        assert_eq!(corners.len(), 10);
        for (index, corner) in corners.iter().enumerate() {
            let expected = if index % 2 == 0 { 10.0 } else { 4.0 };
            assert!(close(corner.distance(centre), expected, 1e-12));
        }
        // The first tip points straight up.
        assert!(close(corners[0].x, 0.0, 1e-12) && close(corners[0].y, -10.0, 1e-12));
    }

    #[test]
    fn rotation_keeps_shape_and_area() {
        let centre = pt(4.0, 3.0);
        let shape = rectangle(1.0, 2.0, 6.0, 2.0);
        let turned = rotated(&shape, centre, 90.0);
        assert!(close(turned.signed_area(), shape.signed_area(), 1e-9));
        // A quarter turn clockwise as drawn sends the top-left corner to the
        // top-right.
        let corner = turned.start;
        assert!(close(corner.x, 5.0, 1e-12) && close(corner.y, 0.0, 1e-12));
        let back = rotated(&turned, centre, -90.0);
        for (a, b) in back.points().zip(shape.points()) {
            assert!(a.distance(b) < 1e-12);
        }
    }

    #[test]
    fn polar_measures_clockwise_from_the_x_axis() {
        let centre = pt(10.0, 10.0);
        let east = polar(centre, 2.0, 0.0);
        let south = polar(centre, 2.0, 90.0);
        assert!(close(east.x, 12.0, 1e-12) && close(east.y, 10.0, 1e-12));
        assert!(close(south.x, 10.0, 1e-12) && close(south.y, 12.0, 1e-12));
    }

    #[test]
    fn smooth_loop_passes_through_its_points_without_corners() {
        let points = [
            pt(0.0, 0.0),
            pt(10.0, 1.0),
            pt(12.0, 9.0),
            pt(3.0, 12.0),
            pt(-2.0, 6.0),
        ];
        let shape = smooth_loop(&points);
        assert_eq!(shape.segments.len(), points.len());
        let ends: Vec<Point> = shape.segments.iter().map(Segment::end).collect();
        assert_eq!(&ends[..4], &points[1..]);
        assert_eq!(ends[4], points[0]);

        // At each join the direction arriving equals the direction leaving.
        for index in 0..shape.segments.len() {
            let next = (index + 1) % shape.segments.len();
            let Segment::Cubic {
                ctrl2: arriving,
                to: join,
                ..
            } = shape.segments[index]
            else {
                unreachable!()
            };
            let Segment::Cubic { ctrl1: leaving, .. } = shape.segments[next] else {
                unreachable!()
            };
            let (into, out_of) = (join - arriving, leaving - join);
            assert!(into.cross(out_of).abs() < 1e-9, "a corner at point {next}");
            assert!(
                into.dot(out_of) > 0.0,
                "the curve doubles back at point {next}"
            );
        }
    }

    #[test]
    fn blob_is_deterministic_and_about_the_right_size() {
        let centre = pt(50.0, 50.0);
        let shape = blob(centre, 20.0, 4);
        assert_eq!(shape, blob(centre, 20.0, 4));
        assert_eq!(shape.segments.len(), 8);
        let bounds = shape.bounds();
        assert!(
            bounds.width() > 25.0 && bounds.width() < 50.0,
            "{}",
            bounds.width()
        );
        assert!(
            bounds.height() > 25.0 && bounds.height() < 50.0,
            "{}",
            bounds.height()
        );
        assert!(
            shape
                .segments
                .iter()
                .all(|segment| matches!(segment, Segment::Cubic { .. }))
        );
    }
}
