//! Points on the file's grid, and the tests made on them exactly.
//!
//! Every coordinate here is a whole number of the file's units (a tenth of a
//! micrometre), and every test is integer arithmetic that cannot round: a
//! cross product of two differences, or a comparison of two fractions by
//! multiplying across. That is what makes the weld robust. No test can come
//! out differently on another computer, or disagree with another test
//! because of a rounding in between.
//!
//! The coordinates are kept within [`LIMIT`], which keeps every product
//! below in an `i128` with room to spare.

use std::cmp::Ordering;

/// The largest coordinate, in grid units, that the weld takes: 2^38 units,
/// or 27 kilometres. The products the tests below form are then at most
/// about 2^125, inside an `i128`.
pub(super) const LIMIT: i64 = 1 << 38;

/// A point on the file's grid: whole tenths of a micrometre, `x` right and
/// `y` down. Points are ordered by `x` and then `y`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct GridPoint {
    pub(super) x: i64,
    pub(super) y: i64,
}

impl GridPoint {
    pub(super) const fn new(x: i64, y: i64) -> Self {
        Self { x, y }
    }
}

/// Twice the signed area of the triangle `a b c`: the cross product
/// `(b - a) x (c - a)`.
///
/// Positive when `c` lies on the **positive side** of the line from `a` to
/// `b`, the side that is to the right of the direction of travel as drawn
/// with `y` down. An outline that runs clockwise as drawn, which
/// `Contour::signed_area` counts as positive, has its inside on the positive
/// side of every edge.
pub(super) fn orient(a: GridPoint, b: GridPoint, c: GridPoint) -> i128 {
    let (abx, aby) = (i128::from(b.x - a.x), i128::from(b.y - a.y));
    let (acx, acy) = (i128::from(c.x - a.x), i128::from(c.y - a.y));
    abx * acy - aby * acx
}

/// Whether `p` lies on the segment from `a` to `b` and is neither end.
pub(super) fn strictly_inside(a: GridPoint, b: GridPoint, p: GridPoint) -> bool {
    if orient(a, b, p) != 0 || p == a || p == b {
        return false;
    }
    let along = |from: GridPoint, to: GridPoint| {
        i128::from(p.x - from.x) * i128::from(to.x - from.x)
            + i128::from(p.y - from.y) * i128::from(to.y - from.y)
    };
    along(a, b) > 0 && along(b, a) > 0
}

/// The grid point nearest to the point where the segments `a b` and `c d`
/// cross, if they cross at a single point inside both. Segments that only
/// touch, at an end or along a shared stretch, do not cross: where they meet
/// is already a point of one of them.
///
/// "Nearest" uses the same half-open rule as [`pixel_entry`]: the grid point
/// whose pixel holds the crossing.
pub(super) fn crossing(
    a: GridPoint,
    b: GridPoint,
    c: GridPoint,
    d: GridPoint,
) -> Option<GridPoint> {
    let (oa, ob) = (orient(c, d, a), orient(c, d, b));
    let (oc, od) = (orient(a, b, c), orient(a, b, d));
    let opposite = |p: i128, q: i128| (p > 0 && q < 0) || (p < 0 && q > 0);
    if !(opposite(oa, ob) && opposite(oc, od)) {
        return None;
    }
    // Along a b the cross product with c d changes linearly from `oa` to
    // `ob`, so the crossing is at t = oa / (oa - ob).
    let den = oa - ob;
    let x = i128::from(a.x) * den + i128::from(b.x - a.x) * oa;
    let y = i128::from(a.y) * den + i128::from(b.y - a.y) * oa;
    Some(GridPoint::new(nearest(x, den), nearest(y, den)))
}

/// The whole number whose half-open unit interval `[n - 1/2, n + 1/2)` holds
/// `num / den`.
fn nearest(num: i128, den: i128) -> i64 {
    let (num, den) = if den < 0 { (-num, -den) } else { (num, den) };
    let n = (2 * num + den).div_euclid(2 * den);
    // Within the limit, as the segments that crossed are.
    n as i64
}

/// A fraction with a positive denominator, compared exactly.
#[derive(Debug, Clone, Copy)]
pub(super) struct Ratio {
    num: i128,
    den: i128,
}

impl Ratio {
    const ZERO: Ratio = Ratio { num: 0, den: 1 };
    const ONE: Ratio = Ratio { num: 1, den: 1 };

    fn new(num: i128, den: i128) -> Self {
        if den < 0 {
            Self {
                num: -num,
                den: -den,
            }
        } else {
            Self { num, den }
        }
    }

    pub(super) fn cmp(self, other: Ratio) -> Ordering {
        (self.num * other.den).cmp(&(other.num * self.den))
    }

    fn max(self, other: Ratio) -> Ratio {
        if self.cmp(other) == Ordering::Less {
            other
        } else {
            self
        }
    }

    fn min(self, other: Ratio) -> Ratio {
        if self.cmp(other) == Ordering::Greater {
            other
        } else {
            self
        }
    }
}

/// Where the segment from `a` to `b` enters the pixel of the grid point
/// `h`, as a fraction of the way along it, or `None` if it does not pass
/// through that pixel.
///
/// A pixel is the half-open square `[h.x - 1/2, h.x + 1/2) x [h.y - 1/2,
/// h.y + 1/2)`, so that every point of the plane is in exactly one pixel.
/// The segment is clipped to the closed square first; the part on the
/// square's right or bottom edge alone does not count.
///
/// Because pixels do not overlap, the pixels a segment passes through are
/// entered at different fractions, and sorting them by this value puts them
/// in the order the segment meets them.
pub(super) fn pixel_entry(a: GridPoint, b: GridPoint, h: GridPoint) -> Option<Ratio> {
    // In doubled coordinates the square's sides are whole numbers.
    let start = [2 * i128::from(a.x), 2 * i128::from(a.y)];
    let step = [2 * i128::from(b.x - a.x), 2 * i128::from(b.y - a.y)];
    let low = [2 * i128::from(h.x) - 1, 2 * i128::from(h.y) - 1];
    let high = [2 * i128::from(h.x) + 1, 2 * i128::from(h.y) + 1];

    let (mut enter, mut leave) = (Ratio::ZERO, Ratio::ONE);
    for axis in 0..2 {
        if step[axis] == 0 {
            if start[axis] < low[axis] || start[axis] > high[axis] {
                return None;
            }
        } else {
            let to_low = Ratio::new(low[axis] - start[axis], step[axis]);
            let to_high = Ratio::new(high[axis] - start[axis], step[axis]);
            let (first, last) = if step[axis] > 0 {
                (to_low, to_high)
            } else {
                (to_high, to_low)
            };
            enter = enter.max(first);
            leave = leave.min(last);
        }
    }
    match enter.cmp(leave) {
        Ordering::Greater => None,
        Ordering::Equal => {
            // A single point: it must lie inside the half-open square.
            let inside = (0..2).all(|axis| {
                // start + enter * step < high, multiplied through by the
                // positive denominator.
                start[axis] * enter.den + enter.num * step[axis] < high[axis] * enter.den
            });
            inside.then_some(enter)
        }
        Ordering::Less => {
            // A stretch inside the closed square. Only a stretch lying
            // along the right or the bottom edge is outside the half-open
            // one: anything else has points off both those edges. (A
            // segment between grid points never runs along a side, which
            // lies halfway between grid lines; the test is for
            // completeness.)
            let along_edge = (0..2).any(|axis| step[axis] == 0 && start[axis] == high[axis]);
            (!along_edge).then_some(enter)
        }
    }
}

/// Whether the segment from `lo` to `hi`, given with `lo.x <= hi.x`,
/// crosses the ray that goes straight up from the point `m`, given in
/// **doubled** coordinates so that the midpoint of two grid points is one.
///
/// The ray is taken to run a hair to the right of `m`, so a segment that
/// ends level with `m` is counted once, by the half-open rule, and a
/// vertical segment never. `None` if the segment passes through `m` itself,
/// where the question has no answer.
pub(super) fn crosses_above(lo: GridPoint, hi: GridPoint, m: GridPoint) -> Option<bool> {
    let (lo, hi) = (
        GridPoint::new(2 * lo.x, 2 * lo.y),
        GridPoint::new(2 * hi.x, 2 * hi.y),
    );
    if !(lo.x <= m.x && m.x < hi.x) {
        return Some(false);
    }
    // With lo.x < hi.x, the segment is above m (smaller y) exactly when m
    // is on its positive side.
    match orient(lo, hi, m) {
        0 => None,
        side => Some(side > 0),
    }
}

/// Twice the signed area enclosed by a closed polygon: positive when it
/// runs clockwise as drawn, as `Contour::signed_area` counts.
pub(super) fn twice_area(points: impl Iterator<Item = (GridPoint, GridPoint)>) -> i128 {
    points
        .map(|(from, to)| {
            i128::from(from.x) * i128::from(to.y) - i128::from(from.y) * i128::from(to.x)
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i64, y: i64) -> GridPoint {
        GridPoint::new(x, y)
    }

    #[test]
    fn orientation_puts_the_inside_of_a_clockwise_outline_on_the_positive_side() {
        // Along the top of a square drawn clockwise with y down, the inside
        // is below.
        assert!(orient(p(0, 0), p(10, 0), p(5, 5)) > 0);
        assert!(orient(p(0, 0), p(10, 0), p(5, -5)) < 0);
        assert_eq!(orient(p(0, 0), p(10, 0), p(20, 0)), 0);
    }

    #[test]
    fn a_point_strictly_inside_a_segment() {
        assert!(strictly_inside(p(0, 0), p(10, 10), p(3, 3)));
        assert!(!strictly_inside(p(0, 0), p(10, 10), p(0, 0)));
        assert!(!strictly_inside(p(0, 0), p(10, 10), p(10, 10)));
        assert!(!strictly_inside(p(0, 0), p(10, 10), p(11, 11)));
        assert!(!strictly_inside(p(0, 0), p(10, 10), p(3, 4)));
    }

    #[test]
    fn crossings_are_rounded_to_the_pixel_that_holds_them() {
        // An X crossing at (5, 5) exactly.
        assert_eq!(
            crossing(p(0, 0), p(10, 10), p(0, 10), p(10, 0)),
            Some(p(5, 5))
        );
        // Crossing at (0.5, 0.5): the half-open pixel of (1, 1) holds it.
        assert_eq!(crossing(p(0, 0), p(1, 1), p(0, 1), p(1, 0)), Some(p(1, 1)));
        // Crossing at (1/3, 1/3) is in the pixel of (0, 0).
        assert_eq!(crossing(p(0, 0), p(1, 1), p(0, 1), p(1, -1)), Some(p(0, 0)));
        // Touching at an end, or running along each other, is no crossing.
        assert_eq!(crossing(p(0, 0), p(10, 0), p(5, 0), p(5, 5)), None);
        assert_eq!(crossing(p(0, 0), p(10, 0), p(5, 0), p(15, 0)), None);
        assert_eq!(crossing(p(0, 0), p(10, 0), p(0, 1), p(10, 1)), None);
    }

    #[test]
    fn crossings_far_from_the_origin_stay_exact() {
        let far = LIMIT - 10;
        assert_eq!(
            crossing(p(-far, -far), p(far, far), p(-far, far), p(far, -far)),
            Some(p(0, 0))
        );
    }

    #[test]
    fn pixels_are_half_open() {
        // A vertical segment through pixel centres is in those pixels only.
        assert!(pixel_entry(p(0, 0), p(0, 10), p(0, 5)).is_some());
        assert!(pixel_entry(p(0, 0), p(0, 10), p(1, 5)).is_none());
        assert!(pixel_entry(p(0, 0), p(0, 10), p(-1, 5)).is_none());
        // The diagonal from (0, 0) to (2, -2) passes the corner (0.5, -0.5)
        // shared by four pixels. The corner is the bottom right of the
        // pixel of (0, -1), which does not hold it, and the top left of the
        // pixel of (1, 0), which does.
        assert!(pixel_entry(p(0, 0), p(2, -2), p(0, -1)).is_none());
        assert!(pixel_entry(p(0, 0), p(2, -2), p(1, 0)).is_some());
        assert!(pixel_entry(p(0, 0), p(2, -2), p(1, -1)).is_some());
        // Doubled, the segment from (0, 0) to (1, 0) runs from the centre of
        // one pixel to the centre of the next, across the side they share.
        assert!(pixel_entry(p(0, 0), p(1, 0), p(0, 0)).is_some());
        assert!(pixel_entry(p(0, 0), p(1, 0), p(1, 0)).is_some());
    }

    #[test]
    fn a_segment_meets_the_pixels_it_passes_in_order() {
        let (a, b) = (p(0, 0), p(10, 3));
        let mut met: Vec<(Ratio, GridPoint)> = (-1..12)
            .flat_map(|x| (-1..5).map(move |y| p(x, y)))
            .filter_map(|h| pixel_entry(a, b, h).map(|t| (t, h)))
            .collect();
        met.sort_by(|x, y| x.0.cmp(y.0));
        let order: Vec<GridPoint> = met.iter().map(|m| m.1).collect();
        // It starts in its own first pixel and ends in its last.
        assert_eq!(order.first(), Some(&a));
        assert_eq!(order.last(), Some(&b));
        // Each pixel met is next to the one before.
        for pair in order.windows(2) {
            assert!((pair[1].x - pair[0].x).abs() <= 1 && (pair[1].y - pair[0].y).abs() <= 1);
            assert!(pair[1].x >= pair[0].x && pair[1].y >= pair[0].y);
        }
        // No two pixels are entered at the same place.
        for pair in met.windows(2) {
            assert_eq!(pair[0].0.cmp(pair[1].0), Ordering::Less);
        }
    }

    #[test]
    fn a_ray_up_counts_what_is_above() {
        // The midpoint (5, 5), doubled.
        let m = p(10, 10);
        assert_eq!(crosses_above(p(0, 0), p(10, 0), m), Some(true));
        assert_eq!(crosses_above(p(0, 9), p(10, 9), m), Some(false));
        assert_eq!(crosses_above(p(0, 0), p(10, 10), m), None);
        // Level with m at an end: the left end counts, the right does not.
        assert_eq!(crosses_above(p(5, 0), p(10, 0), m), Some(true));
        assert_eq!(crosses_above(p(0, 0), p(5, 0), m), Some(false));
        // Vertical, or off to the side: never.
        assert_eq!(crosses_above(p(5, 0), p(5, 3), m), Some(false));
        assert_eq!(crosses_above(p(6, 0), p(9, 0), m), Some(false));
    }

    #[test]
    fn area_has_the_sign_of_the_direction() {
        let square = [p(0, 0), p(4, 0), p(4, 3), p(0, 3)];
        let edges = |points: &[GridPoint]| {
            (0..points.len())
                .map(|i| (points[i], points[(i + 1) % points.len()]))
                .collect::<Vec<_>>()
        };
        assert_eq!(twice_area(edges(&square).into_iter()), 24);
        let mut backwards = square;
        backwards.reverse();
        assert_eq!(twice_area(edges(&backwards).into_iter()), -24);
    }
}
