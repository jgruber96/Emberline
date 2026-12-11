//! Whether a closed contour crosses itself, or one contour another, and
//! where; and whether a point lies inside a contour.
//!
//! A filled outline that crosses itself covers some of its shape twice, or
//! turns a loop inside out into a speck outside the shape; two outlines
//! that cross cover where they cross twice, and a hole that crosses its
//! outline leaves a speck outside it. The fitting checks every closed
//! contour it makes with [`crossings`] and mends what it finds (`fit.rs`),
//! and the outline trace checks the contours of a layer against each other
//! with [`crossing_each_other`] and [`Flat::contains`] (`outline.rs`).
//!
//! # How
//!
//! A contour is flattened to straight edges, each remembering the segment
//! it came from, to within a share of the fitting tolerance ([`flatness`]).
//! The edges are dropped into a uniform grid of square cells a few edges
//! wide, and only edges that share a cell, and whose boxes overlap, are
//! tested against each other: the uniform grid of Ericson, *Real-Time
//! Collision Detection* (2005), chapter 7. However the contours lie on the
//! page, the work grows with the number of edges and of the pairs that
//! are near each other, not with the square of either. Two edges are
//! tested by the signs of the areas of the triangles their ends make.
//!
//! Within one contour, edges that touch count as crossing. An edge and the
//! one after it meet by design, at the point they share, and are not tested
//! that way. What can go wrong there is that the path turns straight back
//! on itself, so that the two lie along each other: a fold, which is
//! counted as a crossing. And two curves that leave a point almost along
//! one line can cross very near it, inside the first edge of each; so each
//! curve's flattening has an extra, very short edge at each end, and only
//! those go untested.
//!
//! Between two contours a touch is not a crossing: shapes may meet at a
//! point, as the squares of a checkerboard do. Where a corner of one lies
//! exactly on the other, the path either side of that corner says which it
//! is: on the same side of the other contour, a touch; on both sides, it
//! passes through.

use ember_core::vector::{Bounds, Contour, Point, Segment};

/// How closely curves are flattened to look for crossings, for fitting at
/// `tolerance`: a fiftieth of it, which for a traced picture at the usual
/// tolerance is a two-hundredth of a pixel, far below anything a crossing
/// that matters is made of. As a share of the tolerance it holds in
/// whatever units the points are in.
pub(crate) fn flatness(tolerance: f64) -> f64 {
    let tolerance = if tolerance.is_finite() && tolerance > 0.0 {
        tolerance
    } else {
        0.5
    };
    tolerance / 50.0
}

/// Where, as a share of a curve's parameter, the short edge at each of its
/// ends stops.
const END_EDGE: f64 = 1e-4;

/// How nearly an edge has to turn back along the one before it to be a
/// fold: the sine of the angle between them, a seventeenth of a degree.
const FOLD: f64 = 1e-3;

/// How wide a cell of the grid is, in the lengths of the edge of middling
/// length.
const CELL_EDGES: f64 = 4.0;

/// An edge whose box covers more cells than this is entered cell by cell
/// along its length.
const BOX_CELLS: i64 = 9;

/// The most cells a side a grid has: the cells grow larger than the items
/// call for, rather than one large item lying in very many of them.
const MOST_CELLS: f64 = 256.0;

/// One straight edge of a flattened contour.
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

    fn top(&self) -> f64 {
        self.a.y.min(self.b.y)
    }

    fn bottom(&self) -> f64 {
        self.a.y.max(self.b.y)
    }

    fn boxes_overlap(&self, other: &Edge) -> bool {
        other.left() <= self.right()
            && other.right() >= self.left()
            && other.top() <= self.bottom()
            && other.bottom() >= self.top()
    }
}

fn cubic_at(p: [Point; 4], t: f64) -> Point {
    let s = 1.0 - t;
    p[0] * (s * s * s) + p[1] * (3.0 * s * s * t) + p[2] * (3.0 * s * t * t) + p[3] * (t * t * t)
}

/// The edges of `contour` flattened to within `flatness`, without any of
/// no length.
fn edges(contour: &Contour, flatness: f64) -> Vec<Edge> {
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
                let mut points = one.flatten(flatness);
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

/// Whether `c` lies on the edge `p`, its ends included.
fn on(p: &Edge, c: Point) -> bool {
    side(p.a, p.b, c) == 0.0 && within(p.a, p.b, c)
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
    cross(p, q) || on(q, p.a) || on(q, p.b) || on(p, q.a) || on(p, q.b)
}

/// Whether edge `q`, which follows `p`, turns back along it.
fn folds(p: &Edge, q: &Edge) -> bool {
    let (u, v) = (p.b - p.a, q.b - q.a);
    u.dot(v) < 0.0 && u.cross(v).abs() <= FOLD * u.length() * v.length()
}

/// The side of a cell of the grid for items whose boxes measure `sizes`
/// at their longer side: [`CELL_EDGES`] times the middling one. Items
/// entered by their boxes, which lie `extent` across in all, also have
/// cells no smaller than make [`MOST_CELLS`] a side, so that one large box
/// does not lie in very many; items entered along their length give an
/// `extent` of nothing.
fn cell_for(mut sizes: Vec<f64>, extent: f64) -> f64 {
    sizes.sort_by(f64::total_cmp);
    let middling = sizes.get(sizes.len() / 2).copied().unwrap_or(1.0);
    let cell = (middling * CELL_EDGES).max(extent / MOST_CELLS);
    if cell.is_finite() && cell > 0.0 {
        cell
    } else {
        1.0
    }
}

/// Every two of `count` items, by index, the lower first, in order, that
/// lie in a cell together and that `overlap` says overlap. `cells_of`
/// lists the cells, by column and row, that item `index` lies in.
fn grid_pairs(
    count: usize,
    mut cells_of: impl FnMut(usize, &mut Vec<(i64, i64)>),
    overlap: impl Fn(usize, usize) -> bool,
) -> Vec<(usize, usize)> {
    let mut entries: Vec<(i64, i64, u32)> = Vec::with_capacity(count * 2);
    let mut cells = Vec::new();
    for index in 0..count {
        cells.clear();
        cells_of(index, &mut cells);
        cells.sort_unstable();
        cells.dedup();
        entries.extend(
            cells
                .iter()
                .map(|&(column, row)| (column, row, index as u32)),
        );
    }
    entries.sort_unstable();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for group in entries.chunk_by(|p, q| (p.0, p.1) == (q.0, q.1)) {
        for (rank, &(_, _, i)) in group.iter().enumerate() {
            for &(_, _, j) in &group[rank + 1..] {
                let (i, j) = (i.min(j) as usize, i.max(j) as usize);
                if overlap(i, j) {
                    pairs.push((i, j));
                }
            }
        }
    }
    pairs.sort_unstable();
    pairs.dedup();
    pairs
}

/// Every cell of a grid of cells `cell` wide that the box from `min` to
/// `max` touches.
fn box_cells(min: Point, max: Point, cell: f64, cells: &mut Vec<(i64, i64)>) {
    let key = |value: f64| (value / cell).floor() as i64;
    for column in key(min.x)..=key(max.x) {
        for row in key(min.y)..=key(max.y) {
            cells.push((column, row));
        }
    }
}

/// Calls `visit` once with every two edges, by index, the lower first,
/// whose boxes overlap, in order.
fn sweep(edges: &[Edge], mut visit: impl FnMut(usize, usize)) {
    if edges.len() < 2 {
        return;
    }
    let sizes = edges
        .iter()
        .map(|edge| (edge.right() - edge.left()).max(edge.bottom() - edge.top()))
        .collect();
    // A long edge is entered along its length, not by its box, so the
    // cells need not grow for it.
    let cell = cell_for(sizes, 0.0);
    let key = |value: f64| (value / cell).floor() as i64;
    let cells_of = |index: usize, cells: &mut Vec<(i64, i64)>| {
        let edge = &edges[index];
        let (min, max) = (
            Point::new(edge.left(), edge.top()),
            Point::new(edge.right(), edge.bottom()),
        );
        let span = (key(max.x) - key(min.x) + 1).saturating_mul(key(max.y) - key(min.y) + 1);
        if span <= BOX_CELLS {
            box_cells(min, max, cell, cells);
        } else {
            // A long edge across many cells: its points at every half a
            // cell, and the cells round each, which hold all of it.
            let steps = (edge.a.distance(edge.b) / (cell / 2.0)).ceil().max(1.0) as usize;
            for step in 0..=steps {
                let point = edge.a.lerp(edge.b, step as f64 / steps as f64);
                let (column, row) = (key(point.x), key(point.y));
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        cells.push((column + dx, row + dy));
                    }
                }
            }
        }
    };
    let overlap = |i: usize, j: usize| edges[i].boxes_overlap(&edges[j]);
    for (i, j) in grid_pairs(edges.len(), cells_of, overlap) {
        visit(i, j);
    }
}

/// Every two of `boxes`, by index, the lower first, in order, that overlap.
pub(crate) fn overlapping(boxes: &[Bounds]) -> Vec<(usize, usize)> {
    let Some(first) = boxes.first() else {
        return Vec::new();
    };
    let all = boxes.iter().fold(*first, |all, other| all.union(*other));
    let sizes = boxes
        .iter()
        .map(|one| one.width().max(one.height()))
        .collect();
    let cell = cell_for(sizes, all.width().max(all.height()));
    let cells_of = |index: usize, cells: &mut Vec<(i64, i64)>| {
        box_cells(boxes[index].min, boxes[index].max, cell, cells);
    };
    let overlap = |i: usize, j: usize| {
        let (a, b) = (&boxes[i], &boxes[j]);
        a.min.x <= b.max.x && a.max.x >= b.min.x && a.min.y <= b.max.y && a.max.y >= b.min.y
    };
    grid_pairs(boxes.len(), cells_of, overlap)
}

/// The pairs of segments of a closed `contour` that cross, touch or fold
/// back on each other, each pair once, the lower index first, in order;
/// empty if the contour is simple. A segment can be paired with itself. The
/// closing line of a contour that does not end where it began is segment
/// `contour.segments.len()`. Curves are flattened to within `flatness`
/// (see [`flatness`]).
pub(crate) fn crossings(contour: &Contour, flatness: f64) -> Vec<(usize, usize)> {
    let edges = edges(contour, flatness);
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

/// A closed contour flattened to straight edges, once, for the questions
/// asked of it against others.
#[derive(Debug, Clone)]
pub(crate) struct Flat {
    edges: Vec<Edge>,
    bounds: Option<Bounds>,
}

impl Flat {
    /// `contour` flattened to within `flatness` (see [`flatness`]).
    pub(crate) fn new(contour: &Contour, flatness: f64) -> Self {
        Self::of_edges(edges(contour, flatness))
    }

    /// The closed polygon through `points`.
    pub(crate) fn of_points(points: &[Point]) -> Self {
        let mut edges = Vec::with_capacity(points.len());
        for (index, &a) in points.iter().enumerate() {
            let b = points[(index + 1) % points.len()];
            if a != b {
                edges.push(Edge {
                    a,
                    b,
                    segment: index,
                });
            }
        }
        Self::of_edges(edges)
    }

    fn of_edges(edges: Vec<Edge>) -> Self {
        let mut bounds: Option<Bounds> = None;
        for edge in &edges {
            let found = bounds.get_or_insert(Bounds::at(edge.a));
            found.include(edge.a);
            found.include(edge.b);
        }
        Self { edges, bounds }
    }

    /// The box round the edges; `None` if there are none.
    pub(crate) fn bounds(&self) -> Option<Bounds> {
        self.bounds
    }

    /// Whether `point` lies inside, going by its winding number (Sunday's
    /// test, which counts the edges a ray from the point crosses upwards and
    /// downwards); `None` if it lies on one of the edges, where the answer
    /// is neither.
    pub(crate) fn contains(&self, point: Point) -> Option<bool> {
        let Some(bounds) = self.bounds else {
            return Some(false);
        };
        if point.x < bounds.min.x
            || point.x > bounds.max.x
            || point.y < bounds.min.y
            || point.y > bounds.max.y
        {
            return Some(false);
        }
        let mut winding = 0i64;
        for edge in &self.edges {
            if on(edge, point) {
                return None;
            }
            let s = side(edge.a, edge.b, point);
            if edge.a.y <= point.y {
                if edge.b.y > point.y && s > 0.0 {
                    winding += 1;
                }
            } else if edge.b.y <= point.y && s < 0.0 {
                winding -= 1;
            }
        }
        Some(winding != 0)
    }

    /// Which way round the edges run: the sign of their signed area, so
    /// that the inside lies to the left of each edge where it is positive,
    /// with the sign of [`side`].
    fn orientation(&self) -> f64 {
        let twice: f64 = self.edges.iter().map(|edge| edge.a.cross(edge.b)).sum();
        if twice < 0.0 { -1.0 } else { 1.0 }
    }
}

/// Where a point lies against a contour, near one place on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Inside,
    Outside,
    On,
}

/// A contour near one place on it: along one edge, or at a corner between
/// two, which bends towards its inside (`convex`) or away.
#[derive(Debug, Clone, Copy)]
enum Near {
    Edge(Point, Point),
    Corner(Point, Point, Point, bool),
}

impl Near {
    /// Where `point` lies, near here, against a contour running the way
    /// `orientation` says (see [`Flat::orientation`]).
    fn place(self, point: Point, orientation: f64) -> Place {
        let of = |s: f64| {
            if s > 0.0 {
                Place::Inside
            } else if s < 0.0 {
                Place::Outside
            } else {
                Place::On
            }
        };
        match self {
            Near::Edge(a, b) => of(side(a, b, point) * orientation),
            Near::Corner(before, at, after, convex) => {
                let s1 = side(before, at, point) * orientation;
                let s2 = side(at, after, point) * orientation;
                let (inside, outside) = if convex {
                    (s1 > 0.0 && s2 > 0.0, s1 < 0.0 || s2 < 0.0)
                } else {
                    (s1 > 0.0 || s2 > 0.0, s1 < 0.0 && s2 < 0.0)
                };
                if inside {
                    Place::Inside
                } else if outside {
                    Place::Outside
                } else {
                    Place::On
                }
            }
        }
    }
}

/// The pairs of `contours`, by index, of which one crosses the other, each
/// pair once, the lower index first, in order. Whether a contour crosses
/// itself is not asked here: that is [`crossings`]; nor whether one lies
/// inside another, which is [`Flat::contains`].
///
/// Only a crossing counts, not a touch: two shapes may meet at a point, as
/// the squares of a checkerboard meet at their corners, or along a side,
/// and cover nothing twice. Where a corner of one contour lies exactly on
/// the other, it is a crossing if the path either side of the corner lies
/// on both sides of the other contour there.
pub(crate) fn crossing_each_other(contours: &[&Flat]) -> Vec<(usize, usize)> {
    let mut edges = Vec::new();
    let mut owner = Vec::new();
    let mut starts = vec![0];
    for (index, contour) in contours.iter().enumerate() {
        edges.extend_from_slice(&contour.edges);
        owner.extend(std::iter::repeat_n(index, contour.edges.len()));
        starts.push(edges.len());
    }
    let orientation: Vec<f64> = contours.iter().map(|flat| flat.orientation()).collect();
    // The edges before and after each, round its own contour.
    let next = |edge: usize| {
        let contour = owner[edge];
        if edge + 1 == starts[contour + 1] {
            starts[contour]
        } else {
            edge + 1
        }
    };
    let previous = |edge: usize| {
        let contour = owner[edge];
        if edge == starts[contour] {
            starts[contour + 1] - 1
        } else {
            edge - 1
        }
    };
    // Whether the contour of edge `i` passes through that of edge `j` at
    // an end of `i` that lies on `j`.
    let passes = |i: usize, j: usize| {
        let (mine, theirs) = (owner[i], owner[j]);
        let length = starts[mine + 1] - starts[mine];
        let (p, q) = (&edges[i], &edges[j]);
        [p.a, p.b].into_iter().filter(|&at| on(q, at)).any(|at| {
            let near = if at == q.a {
                corner(edges[previous(j)].a, at, q.b, orientation[theirs])
            } else if at == q.b {
                corner(q.a, at, edges[next(j)].b, orientation[theirs])
            } else {
                Near::Edge(q.a, q.b)
            };
            let place = |point: Point| near.place(point, orientation[theirs]);
            // The edges that arrive at the corner and leave it, and past
            // them while the path runs along the other contour.
            let (mut before, mut after) = if at == p.b {
                (i, next(i))
            } else {
                (previous(i), i)
            };
            let mut steps = 0;
            while place(edges[before].a) == Place::On && steps < length {
                before = previous(before);
                steps += 1;
            }
            let mut steps = 0;
            while place(edges[after].b) == Place::On && steps < length {
                after = next(after);
                steps += 1;
            }
            matches!(
                (place(edges[before].a), place(edges[after].b)),
                (Place::Inside, Place::Outside) | (Place::Outside, Place::Inside)
            )
        })
    };
    let mut found = Vec::new();
    sweep(&edges, |i, j| {
        let (a, b) = (owner[i], owner[j]);
        if a == b {
            return;
        }
        let (p, q) = (&edges[i], &edges[j]);
        if cross(p, q) || (meet(p, q) && (passes(i, j) || passes(j, i))) {
            found.push((a.min(b), a.max(b)));
        }
    });
    found.sort_unstable();
    found.dedup();
    found
}

/// A contour near its corner `at`, between the edge from `before` and the
/// edge to `after`.
fn corner(before: Point, at: Point, after: Point, orientation: f64) -> Near {
    let bend = side(before, at, after) * orientation;
    if bend == 0.0 {
        Near::Edge(before, at)
    } else {
        Near::Corner(before, at, after, bend > 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flatness these tests look with.
    const FINE: f64 = 0.005;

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

    fn flat(points: &[Point]) -> Flat {
        Flat::new(&polygon(points), FINE)
    }

    fn square(x: f64, y: f64, side: f64) -> Vec<Point> {
        vec![
            pt(x, y),
            pt(x + side, y),
            pt(x + side, y + side),
            pt(x, y + side),
        ]
    }

    #[test]
    fn a_simple_contour_has_no_crossings() {
        let square = polygon(&square(0.0, 0.0, 4.0));
        assert!(crossings(&square, FINE).is_empty());
        // Closed back onto its start, with the closing line drawn.
        let drawn = square.clone().line_to(pt(0.0, 0.0));
        assert!(crossings(&drawn, FINE).is_empty());
        // A circle of curves.
        let k = 0.552_284_75;
        let circle = Contour::new(pt(1.0, 0.0))
            .cubic_to(pt(1.0, k), pt(k, 1.0), pt(0.0, 1.0))
            .cubic_to(pt(-k, 1.0), pt(-1.0, k), pt(-1.0, 0.0))
            .cubic_to(pt(-1.0, -k), pt(-k, -1.0), pt(0.0, -1.0))
            .cubic_to(pt(k, -1.0), pt(1.0, -k), pt(1.0, 0.0))
            .close();
        assert!(crossings(&circle, FINE).is_empty());
        // A sharp spike is not a fold.
        let spike = polygon(&[pt(0.0, 0.0), pt(100.0, 1.0), pt(0.0, 2.0)]);
        assert!(crossings(&spike, FINE).is_empty());
    }

    #[test]
    fn a_figure_of_eight_crosses_where_it_crosses() {
        // A bow tie: the first and third sides cross.
        let bow = polygon(&[pt(0.0, 0.0), pt(4.0, 4.0), pt(4.0, 0.0), pt(0.0, 4.0)]);
        assert_eq!(crossings(&bow, FINE), [(0, 2)]);
    }

    #[test]
    fn a_loop_in_one_curve_is_found() {
        // A cubic whose control points are swapped over loops on itself.
        let looped = Contour::new(pt(0.0, 0.0))
            .cubic_to(pt(6.0, 3.0), pt(-2.0, 3.0), pt(4.0, 0.0))
            .line_to(pt(4.0, -3.0))
            .line_to(pt(0.0, -3.0))
            .close();
        assert_eq!(crossings(&looped, FINE), [(0, 0)]);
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
        assert_eq!(crossings(&hooked, FINE), [(1, 2)]);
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
        assert!(!crossings(&cusp, FINE).is_empty());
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
        assert!(!crossings(&pinched, FINE).is_empty());
        // A side that goes back along the one before it.
        let folded = polygon(&[pt(0.0, 0.0), pt(4.0, 0.0), pt(2.0, 0.0), pt(2.0, 3.0)]);
        assert!(crossings(&folded, FINE).contains(&(0, 1)));
    }

    #[test]
    fn long_sides_and_many_short_edges_are_all_looked_at() {
        // A long thin triangle whose long sides span hundreds of cells of
        // a grid made fine by a circle of many short edges nearby; the
        // spike's point is pushed back across its own base.
        let mut contour = Contour::new(pt(0.0, 0.0))
            .line_to(pt(500.0, 3.0))
            .line_to(pt(-1.0, 1.0));
        contour = contour.line_to(pt(0.0, 6.0)).close();
        assert!(!crossings(&contour, FINE).is_empty());
        let k = 0.552_284_75;
        let circle = |x: f64| {
            Contour::new(pt(x + 1.0, 0.0))
                .cubic_to(pt(x + 1.0, k), pt(x + k, 1.0), pt(x, 1.0))
                .cubic_to(pt(x - k, 1.0), pt(x - 1.0, k), pt(x - 1.0, 0.0))
                .cubic_to(pt(x - 1.0, -k), pt(x - k, -1.0), pt(x, -1.0))
                .cubic_to(pt(x + k, -1.0), pt(x + 1.0, -k), pt(x + 1.0, 0.0))
                .close()
        };
        let bar = Flat::new(
            &polygon(&[pt(0.0, 0.2), pt(500.0, 0.2), pt(500.0, 0.4), pt(0.0, 0.4)]),
            FINE,
        );
        let rings: Vec<Flat> = (0..50)
            .map(|n| Flat::new(&circle(f64::from(n) * 10.0 + 5.0), FINE))
            .collect();
        let mut all: Vec<&Flat> = vec![&bar];
        all.extend(rings.iter());
        let found = crossing_each_other(&all);
        assert_eq!(found.len(), 50, "{found:?}");
        assert!(found.iter().all(|&(a, _)| a == 0));
    }

    #[test]
    fn contours_that_cross_are_told_from_those_that_touch() {
        let b = flat(&square(0.0, 0.0, 4.0));
        let crosses = |points: &[Point]| !crossing_each_other(&[&b, &flat(points)]).is_empty();
        // Crossing properly.
        assert!(crosses(&square(2.0, 2.0, 4.0)));
        // Apart, and meeting at a corner as a checkerboard's squares do,
        // or along a side.
        assert!(!crosses(&square(5.0, 0.0, 4.0)));
        assert!(!crosses(&square(4.0, 4.0, 4.0)));
        assert!(!crosses(&[pt(1.0, 0.0), pt(2.0, -2.0), pt(3.0, 0.0)]));
        // Inside, touching a side from within at a corner of its own.
        assert!(!crosses(&[pt(2.0, 0.0), pt(3.0, 2.0), pt(1.0, 2.0)]));
        // Passing through a side exactly at two corners of its own.
        assert!(crosses(&[
            pt(1.0, 0.0),
            pt(2.0, -2.0),
            pt(3.0, 0.0),
            pt(2.0, 2.0)
        ]));
        // Passing through two sides, a corner on each.
        assert!(crosses(&[
            pt(4.0, 3.0),
            pt(5.0, 4.0),
            pt(4.0, 5.0),
            pt(3.0, 4.0)
        ]));
        // Passing in and out at two of its corners, exactly at corners of
        // its own.
        assert!(crosses(&[
            pt(4.0, 4.0),
            pt(2.0, 1.0),
            pt(0.0, 0.0),
            pt(5.0, -1.0)
        ]));
        // Running along a side, then inside: in through the side.
        assert!(crosses(&[
            pt(-1.0, -1.0),
            pt(1.0, 0.0),
            pt(3.0, 0.0),
            pt(2.0, 2.0)
        ]));
        // The same either way round.
        assert!(crosses(&[
            pt(2.0, 2.0),
            pt(3.0, 0.0),
            pt(1.0, 0.0),
            pt(-1.0, -1.0)
        ]));
    }

    #[test]
    fn a_point_is_inside_or_not_or_on() {
        let b = flat(&square(0.0, 0.0, 4.0));
        assert_eq!(b.contains(pt(2.0, 2.0)), Some(true));
        assert_eq!(b.contains(pt(5.0, 2.0)), Some(false));
        assert_eq!(b.contains(pt(-1.0, 9.0)), Some(false));
        assert_eq!(b.contains(pt(4.0, 2.0)), None);
        assert_eq!(b.contains(pt(0.0, 0.0)), None);
        // The other way round, the same.
        let reversed = Flat::new(&polygon(&square(0.0, 0.0, 4.0)).reversed(), FINE);
        assert_eq!(reversed.contains(pt(2.0, 2.0)), Some(true));
        assert_eq!(
            Flat::of_points(&square(0.0, 0.0, 4.0)).contains(pt(1.0, 3.0)),
            Some(true)
        );
    }

    #[test]
    fn overlapping_boxes_are_found_as_a_pairwise_search_finds_them() {
        // Small boxes scattered over a page, a few large ones across them,
        // and one that covers everything: every pair the grid finds is
        // every pair that overlaps.
        let mut boxes = Vec::new();
        let mut seed = 7u64;
        let mut next = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        for _ in 0..300 {
            let (x, y, w, h) = (next() * 500.0, next() * 500.0, next() * 6.0, next() * 6.0);
            boxes.push(Bounds {
                min: pt(x, y),
                max: pt(x + w, y + h),
            });
        }
        for _ in 0..5 {
            let (x, y) = (next() * 400.0, next() * 400.0);
            boxes.push(Bounds {
                min: pt(x, y),
                max: pt(x + 100.0, y + 3.0),
            });
        }
        boxes.push(Bounds {
            min: pt(-10.0, -10.0),
            max: pt(600.0, 600.0),
        });
        let mut expected = Vec::new();
        for i in 0..boxes.len() {
            for j in i + 1..boxes.len() {
                let (a, b) = (&boxes[i], &boxes[j]);
                if a.min.x <= b.max.x
                    && a.max.x >= b.min.x
                    && a.min.y <= b.max.y
                    && a.max.y >= b.min.y
                {
                    expected.push((i, j));
                }
            }
        }
        assert_eq!(overlapping(&boxes), expected);
        assert!(overlapping(&[]).is_empty());
    }
}
