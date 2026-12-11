//! Whether a closed contour crosses itself, or one contour another, and
//! where.
//!
//! A filled outline that crosses itself covers some of its shape twice, or
//! turns a loop inside out into a speck outside the shape; two outlines
//! that cross cover where they cross twice, and a hole that crosses its
//! outline leaves a speck outside it. The fitting checks every closed
//! contour it makes with [`crossings`] and mends what it finds (`fit.rs`),
//! and the outline trace checks the contours of a layer against each other
//! with [`crossing_each_other`] (`outline.rs`).
//!
//! # How
//!
//! The contour is flattened to edges, each remembering the segment it came
//! from, and the edges are swept from left to right: sorted by where each
//! begins, an edge is tested only against those that begin before it ends.
//! That is the plain sweep of computational geometry (de Berg et al.,
//! *Computational Geometry*, chapter 2) without its balanced tree, which a
//! contour, whose edges are short, does not need. Two edges are tested by
//! the signs of the areas of the triangles their ends make, and edges that
//! touch count as crossing.
//!
//! An edge and the one after it meet by design, at the point they share,
//! and are not tested that way. What can go wrong there is that the path
//! turns straight back on itself, so that the two lie along each other: a
//! fold, which is counted as a crossing. And two curves that leave a point
//! almost along one line can cross very near it, inside the first edge of
//! each; so each curve's flattening has an extra, very short edge at each
//! end, and only those go untested.

use ember_core::vector::{Contour, Point, Segment};

/// How closely a curve is flattened to look for crossings, in the
/// contour's units: a two-hundredth of a pixel for a traced picture, far
/// below anything a crossing that matters is made of.
const FLATNESS: f64 = 0.005;

/// Where, as a share of a curve's parameter, the short edge at each of its
/// ends stops.
const END_EDGE: f64 = 1e-4;

/// How nearly an edge has to turn back along the one before it to be a
/// fold: the sine of the angle between them, a seventeenth of a degree.
const FOLD: f64 = 1e-3;

/// One straight edge of the flattened contour.
#[derive(Debug, Clone, Copy)]
struct Edge {
    a: Point,
    b: Point,
    /// The index of the segment it is part of; the closing line of a
    /// contour that does not end where it began counts as one more.
    segment: usize,
}

impl Edge {
    fn left(&self) -> f64 {
        self.a.x.min(self.b.x)
    }

    fn right(&self) -> f64 {
        self.a.x.max(self.b.x)
    }
}

fn cubic_at(p: [Point; 4], t: f64) -> Point {
    let s = 1.0 - t;
    p[0] * (s * s * s) + p[1] * (3.0 * s * s * t) + p[2] * (3.0 * s * t * t) + p[3] * (t * t * t)
}

/// The edges of `contour` flattened, without any of no length.
fn edges(contour: &Contour) -> Vec<Edge> {
    let mut edges = Vec::new();
    let mut from = contour.start;
    let add = |a: Point, b: Point, segment: usize, edges: &mut Vec<Edge>| {
        if a != b {
            edges.push(Edge { a, b, segment });
        }
    };
    for (index, segment) in contour.segments.iter().enumerate() {
        match *segment {
            Segment::Line { to } => add(from, to, index, &mut edges),
            Segment::Cubic { ctrl1, ctrl2, to } => {
                let one = Contour {
                    start: from,
                    segments: vec![*segment],
                    closed: false,
                };
                let mut points = one.flatten(FLATNESS);
                let control = [from, ctrl1, ctrl2, to];
                let last = points.len() - 1;
                points.insert(last, cubic_at(control, 1.0 - END_EDGE));
                points.insert(1, cubic_at(control, END_EDGE));
                for pair in points.windows(2) {
                    add(pair[0], pair[1], index, &mut edges);
                }
            }
        }
        from = segment.end();
    }
    add(from, contour.start, contour.segments.len(), &mut edges);
    edges
}

/// Which side of the line through `a` and `b` the point `c` is on: the sign
/// of twice the area of the triangle `a b c`.
fn side(a: Point, b: Point, c: Point) -> f64 {
    (b - a).cross(c - a)
}

/// Whether `c`, on the line through `a` and `b`, lies between them.
fn within(a: Point, b: Point, c: Point) -> bool {
    c.x >= a.x.min(b.x) && c.x <= a.x.max(b.x) && c.y >= a.y.min(b.y) && c.y <= a.y.max(b.y)
}

/// Whether the edges `p` and `q` cross, each passing from one side of the
/// other to the other.
fn cross(p: &Edge, q: &Edge) -> bool {
    let (d1, d2) = (side(q.a, q.b, p.a), side(q.a, q.b, p.b));
    let (d3, d4) = (side(p.a, p.b, q.a), side(p.a, p.b, q.b));
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

/// Whether the edges `p` and `q` cross or touch.
fn meet(p: &Edge, q: &Edge) -> bool {
    if cross(p, q) {
        return true;
    }
    let (d1, d2) = (side(q.a, q.b, p.a), side(q.a, q.b, p.b));
    let (d3, d4) = (side(p.a, p.b, q.a), side(p.a, p.b, q.b));
    (d1 == 0.0 && within(q.a, q.b, p.a))
        || (d2 == 0.0 && within(q.a, q.b, p.b))
        || (d3 == 0.0 && within(p.a, p.b, q.a))
        || (d4 == 0.0 && within(p.a, p.b, q.b))
}

/// Whether edge `q`, which follows `p`, turns back along it.
fn folds(p: &Edge, q: &Edge) -> bool {
    let (u, v) = (p.b - p.a, q.b - q.a);
    u.dot(v) < 0.0 && u.cross(v).abs() <= FOLD * u.length() * v.length()
}

/// Calls `visit` with every two edges, by index, whose boxes overlap.
fn sweep(edges: &[Edge], mut visit: impl FnMut(usize, usize)) {
    let mut order: Vec<usize> = (0..edges.len()).collect();
    order.sort_by(|&i, &j| edges[i].left().total_cmp(&edges[j].left()));
    for (rank, &i) in order.iter().enumerate() {
        let edge = &edges[i];
        let (top, bottom) = (edge.a.y.min(edge.b.y), edge.a.y.max(edge.b.y));
        for &j in &order[rank + 1..] {
            let other = &edges[j];
            if other.left() > edge.right() {
                break;
            }
            if other.a.y.max(other.b.y) >= top && other.a.y.min(other.b.y) <= bottom {
                visit(i, j);
            }
        }
    }
}

/// The pairs of segments of a closed `contour` that cross, touch or fold
/// back on each other, each pair once, the lower index first, in order;
/// empty if the contour is simple. A segment can be paired with itself. The
/// closing line of a contour that does not end where it began is segment
/// `contour.segments.len()`.
pub(crate) fn crossings(contour: &Contour) -> Vec<(usize, usize)> {
    let edges = edges(contour);
    let count = edges.len();
    if count < 3 {
        return Vec::new();
    }
    let mut found = Vec::new();
    let pair = |p: &Edge, q: &Edge| (p.segment.min(q.segment), p.segment.max(q.segment));
    for index in 0..count {
        let (p, q) = (&edges[index], &edges[(index + 1) % count]);
        if folds(p, q) {
            found.push(pair(p, q));
        }
    }
    sweep(&edges, |i, j| {
        // Two edges meet by design if one follows the other round the
        // ring.
        let gap = i.abs_diff(j);
        if gap != 1 && gap != count - 1 && meet(&edges[i], &edges[j]) {
            found.push(pair(&edges[i], &edges[j]));
        }
    });
    found.sort_unstable();
    found.dedup();
    found
}

/// The pairs of `contours`, by index, of which one crosses the other, each
/// pair once, the lower index first, in order. Whether a contour crosses
/// itself is not asked here: that is [`crossings`].
///
/// Only a crossing counts, not a touch: two shapes may meet at a point, as
/// the squares of a checkerboard meet at their corners, or along a side,
/// and cover nothing twice.
pub(crate) fn crossing_each_other(contours: &[&Contour]) -> Vec<(usize, usize)> {
    let mut edges = Vec::new();
    let mut owner = Vec::new();
    for (index, contour) in contours.iter().enumerate() {
        let some = self::edges(contour);
        owner.extend(std::iter::repeat_n(index, some.len()));
        edges.extend(some);
    }
    let mut found = Vec::new();
    sweep(&edges, |i, j| {
        let (a, b) = (owner[i], owner[j]);
        if a != b && cross(&edges[i], &edges[j]) {
            found.push((a.min(b), a.max(b)));
        }
    });
    found.sort_unstable();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn polygon(points: &[Point]) -> Contour {
        let mut contour = Contour::new(points[0]);
        for &point in &points[1..] {
            contour = contour.line_to(point);
        }
        contour.close()
    }

    #[test]
    fn a_simple_contour_has_no_crossings() {
        let square = polygon(&[pt(0.0, 0.0), pt(4.0, 0.0), pt(4.0, 4.0), pt(0.0, 4.0)]);
        assert!(crossings(&square).is_empty());
        // Closed back onto its start, with the closing line drawn.
        let drawn = square.clone().line_to(pt(0.0, 0.0));
        assert!(crossings(&drawn).is_empty());
        // A circle of curves.
        let k = 0.552_284_75;
        let circle = Contour::new(pt(1.0, 0.0))
            .cubic_to(pt(1.0, k), pt(k, 1.0), pt(0.0, 1.0))
            .cubic_to(pt(-k, 1.0), pt(-1.0, k), pt(-1.0, 0.0))
            .cubic_to(pt(-1.0, -k), pt(-k, -1.0), pt(0.0, -1.0))
            .cubic_to(pt(k, -1.0), pt(1.0, -k), pt(1.0, 0.0))
            .close();
        assert!(crossings(&circle).is_empty());
        // A sharp spike is not a fold.
        let spike = polygon(&[pt(0.0, 0.0), pt(100.0, 1.0), pt(0.0, 2.0)]);
        assert!(crossings(&spike).is_empty());
    }

    #[test]
    fn a_figure_of_eight_crosses_where_it_crosses() {
        // A bow tie: the first and third sides cross.
        let bow = polygon(&[pt(0.0, 0.0), pt(4.0, 4.0), pt(4.0, 0.0), pt(0.0, 4.0)]);
        assert_eq!(crossings(&bow), [(0, 2)]);
    }

    #[test]
    fn a_loop_in_one_curve_is_found() {
        // A cubic whose control points are swapped over loops on itself.
        let looped = Contour::new(pt(0.0, 0.0))
            .cubic_to(pt(6.0, 3.0), pt(-2.0, 3.0), pt(4.0, 0.0))
            .line_to(pt(4.0, -3.0))
            .line_to(pt(0.0, -3.0))
            .close();
        assert_eq!(crossings(&looped), [(0, 0)]);
    }

    #[test]
    fn a_hook_past_a_corner_is_found() {
        // A curve that reaches past its corner and comes back to it, then
        // a side that sets off along the line it overshot.
        let hooked = Contour::new(pt(10.0, 10.0))
            .line_to(pt(1.0, 10.0))
            .cubic_to(pt(0.1, 10.0), pt(-0.15, 9.6), pt(0.0, 10.0))
            .line_to(pt(0.0, 0.0))
            .line_to(pt(10.0, 0.0))
            .close();
        assert_eq!(crossings(&hooked), [(1, 2)]);
    }

    #[test]
    fn two_curves_leaving_a_corner_along_one_line_are_found() {
        // Both curves set off from the corner at (0, 0) towards (1, 1), and
        // bend opposite ways: they cross within a hundredth of it.
        let cusp = Contour::new(pt(0.0, 0.0))
            .cubic_to(pt(0.01, 0.01), pt(0.02, 0.03), pt(0.0, 4.0))
            .line_to(pt(-4.0, 0.0))
            .cubic_to(pt(0.03, 0.02), pt(0.01, 0.01), pt(0.0, 0.0))
            .close();
        assert!(!crossings(&cusp).is_empty());
    }

    #[test]
    fn touching_and_folding_count_as_crossing() {
        // A vertex that lands on another side.
        let pinched = polygon(&[
            pt(0.0, 0.0),
            pt(4.0, 0.0),
            pt(2.0, 2.0),
            pt(2.0, 0.0),
            pt(1.0, 3.0),
        ]);
        assert!(!crossings(&pinched).is_empty());
        // A side that goes back along the one before it.
        let folded = polygon(&[pt(0.0, 0.0), pt(4.0, 0.0), pt(2.0, 0.0), pt(2.0, 3.0)]);
        assert!(crossings(&folded).contains(&(0, 1)));
    }
}
