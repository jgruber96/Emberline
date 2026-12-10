//! Small pieces of plane geometry shared by the tracing steps.
//!
//! Angles come from `libm`, never from the standard library, whose
//! trigonometry differs in its last bits between platforms
//! (`docs/decisions.md`, decision 10). Everything else here is arithmetic
//! and square roots, which are exact everywhere.

use ember_core::vector::Point;

/// `v` scaled to length one, or `fallback` if it has no length.
pub(crate) fn unit_or(v: Point, fallback: Point) -> Point {
    let length = v.length();
    if length > 0.0 && length.is_finite() {
        v * (1.0 / length)
    } else {
        fallback
    }
}

/// `v` scaled to length one; a vector of no length points along `x`.
pub(crate) fn unit(v: Point) -> Point {
    unit_or(v, Point::new(1.0, 0.0))
}

/// `v` turned a quarter turn clockwise as drawn (with `y` down): the
/// direction to the right of someone walking along `v`.
pub(crate) fn right_of(v: Point) -> Point {
    Point::new(-v.y, v.x)
}

/// The angle from direction `a` to direction `b`, in radians from -pi to
/// pi; positive is a turn to the right as drawn.
pub(crate) fn turn(a: Point, b: Point) -> f64 {
    libm::atan2(a.cross(b), a.dot(b))
}

/// The distance from `point` to the segment from `a` to `b`.
pub(crate) fn distance_to_segment(point: Point, a: Point, b: Point) -> f64 {
    let along = b - a;
    let length_squared = along.dot(along);
    let t = if length_squared > 0.0 {
        ((point - a).dot(along) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    point.distance(a + along * t)
}

/// A straight line: a point on it and its direction, of length one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Line {
    pub origin: Point,
    pub dir: Point,
}

impl Line {
    /// How far along the line the foot of `point` is from the origin.
    pub(crate) fn along(&self, point: Point) -> f64 {
        (point - self.origin).dot(self.dir)
    }

    /// How far `point` is to the right of the line; negative to the left.
    pub(crate) fn offset(&self, point: Point) -> f64 {
        (point - self.origin).dot(right_of(self.dir))
    }

    /// The point `along` the line from its origin.
    pub(crate) fn at(&self, along: f64) -> Point {
        self.origin + self.dir * along
    }

    /// Where this line meets `other`, or `None` if they are parallel or
    /// nearly so.
    pub(crate) fn meet(&self, other: &Line) -> Option<Point> {
        let cross = self.dir.cross(other.dir);
        if cross.abs() < 1e-9 {
            return None;
        }
        let along = (other.origin - self.origin).cross(other.dir) / cross;
        let point = self.at(along);
        point.is_finite().then_some(point)
    }
}

/// The straight line that best fits `points`: the one for which the squared
/// distances of the points from it add up to the least. It passes through
/// their centre and points the way the first point leads to the last.
///
/// Returns `None` for no points at all. A single point, or several in one
/// place, give a line along `x`.
pub(crate) fn best_line(points: &[Point]) -> Option<Line> {
    let (&first, &last) = (points.first()?, points.last()?);
    let count = points.len() as f64;
    let mut centre = Point::ZERO;
    for &point in points {
        centre = centre + point;
    }
    centre = centre * (1.0 / count);
    // How the points are spread about their centre.
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for &point in points {
        let d = point - centre;
        xx += d.x * d.x;
        xy += d.x * d.y;
        yy += d.y * d.y;
    }
    // The direction of greatest spread, without trigonometry: whichever of
    // the two forms of it is the longer vector is the better conditioned.
    let difference = xx - yy;
    let root = (difference * difference + 4.0 * xy * xy).sqrt();
    let direction = if difference >= 0.0 {
        Point::new(difference + root, 2.0 * xy)
    } else {
        Point::new(2.0 * xy, root - difference)
    };
    let mut dir = unit_or(direction, unit(last - first));
    if dir.dot(last - first) < 0.0 {
        dir = dir * -1.0;
    }
    Some(Line {
        origin: centre,
        dir,
    })
}

/// The total length of the polyline through `points`.
pub(crate) fn path_length(points: &[Point]) -> f64 {
    points
        .windows(2)
        .map(|pair| pair[0].distance(pair[1]))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn directions_and_turns() {
        assert!(unit(pt(3.0, 4.0)).distance(pt(0.6, 0.8)) < 1e-15);
        assert_eq!(unit(pt(0.0, 0.0)), pt(1.0, 0.0));
        assert_eq!(unit_or(pt(0.0, 0.0), pt(0.0, 1.0)), pt(0.0, 1.0));
        // Walking east with y down, south is on the right.
        assert_eq!(right_of(pt(1.0, 0.0)), pt(0.0, 1.0));
        assert_eq!(right_of(pt(0.0, 1.0)), pt(-1.0, 0.0));
        let quarter = std::f64::consts::FRAC_PI_2;
        assert!((turn(pt(1.0, 0.0), pt(0.0, 1.0)) - quarter).abs() < 1e-15);
        assert!((turn(pt(1.0, 0.0), pt(0.0, -1.0)) + quarter).abs() < 1e-15);
        assert_eq!(turn(pt(2.0, 0.0), pt(5.0, 0.0)), 0.0);
    }

    #[test]
    fn distance_to_a_segment_stops_at_its_ends() {
        let (a, b) = (pt(0.0, 0.0), pt(10.0, 0.0));
        assert_eq!(distance_to_segment(pt(5.0, 3.0), a, b), 3.0);
        assert_eq!(distance_to_segment(pt(-4.0, 3.0), a, b), 5.0);
        assert_eq!(distance_to_segment(pt(13.0, -4.0), a, b), 5.0);
        assert_eq!(distance_to_segment(pt(3.0, 4.0), a, a), 5.0);
    }

    #[test]
    fn lines_measure_and_meet() {
        let line = Line {
            origin: pt(1.0, 1.0),
            dir: pt(1.0, 0.0),
        };
        assert_eq!(line.along(pt(4.0, 7.0)), 3.0);
        assert_eq!(line.offset(pt(4.0, 7.0)), 6.0);
        assert_eq!(line.at(2.5), pt(3.5, 1.0));
        let upright = Line {
            origin: pt(6.0, -3.0),
            dir: pt(0.0, 1.0),
        };
        assert_eq!(line.meet(&upright), Some(pt(6.0, 1.0)));
        assert_eq!(upright.meet(&line), Some(pt(6.0, 1.0)));
        let parallel = Line {
            origin: pt(0.0, 5.0),
            dir: pt(-1.0, 0.0),
        };
        assert_eq!(line.meet(&parallel), None);
    }

    #[test]
    fn the_best_line_goes_through_the_middle_of_noisy_points() {
        // Points along y = 2 + x / 2, alternately a little above and below.
        let points: Vec<Point> = (0..40)
            .map(|i| {
                let x = f64::from(i);
                let wobble = if i % 2 == 0 { 0.2 } else { -0.2 };
                pt(x, 2.0 + 0.5 * x + wobble)
            })
            .collect();
        let line = best_line(&points).unwrap();
        let expected = unit(pt(2.0, 1.0));
        assert!(line.dir.distance(expected) < 1e-3, "{:?}", line.dir);
        assert!(line.offset(pt(0.0, 2.0)).abs() < 0.02);
        // It points from the first point towards the last, either way round.
        let reversed: Vec<Point> = points.iter().rev().copied().collect();
        let back = best_line(&reversed).unwrap();
        assert!(back.dir.distance(expected * -1.0) < 1e-3);
    }

    #[test]
    fn the_best_line_of_upright_and_of_degenerate_points() {
        let upright = best_line(&[pt(3.0, 0.0), pt(3.0, 5.0), pt(3.0, 9.0)]).unwrap();
        assert_eq!(upright.dir, pt(0.0, 1.0));
        assert_eq!(upright.origin.x, 3.0);
        let one = best_line(&[pt(2.0, 2.0)]).unwrap();
        assert_eq!((one.origin, one.dir), (pt(2.0, 2.0), pt(1.0, 0.0)));
        assert!(best_line(&[]).is_none());
        assert_eq!(
            path_length(&[pt(0.0, 0.0), pt(3.0, 4.0), pt(3.0, 5.0)]),
            6.0
        );
    }
}
