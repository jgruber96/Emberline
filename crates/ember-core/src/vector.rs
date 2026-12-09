//! Vector artwork: the path type that tracing and text produce and that
//! geometry, preview and export consume.
//!
//! # Conventions
//!
//! - Coordinates are bare `f64` **millimetres**, with the origin at the
//!   top-left corner of the artwork, `x` to the right and `y` **down**, the
//!   same way round as a raster and an SVG.
//! - A path is made of straight lines and cubic Béziers only. Quadratic
//!   curves (TrueType outlines) are raised to cubics exactly by
//!   [`Contour::quad_to`]; there are no arcs.
//! - Filled artwork uses the **non-zero winding rule**, which is what an SVG
//!   `<path>` does by default. A hole must therefore run the opposite way to
//!   the contour it is cut from, and sit in the same [`Path`].
//!   [`Contour::signed_area`] tells which way a contour runs.
//!
//! The operations here are the ones the type cannot do without: building,
//! mapping, exact bounds, exact area and flattening to a polyline within a
//! stated tolerance. Tracing, warping and rendering are other crates' work.

use std::ops::{Add, Mul, Sub};

use crate::error::{Problems, Result};
use crate::geometry::Size;
use crate::job::Operation;

/// A position, or a displacement, in the plane of the artwork, in
/// millimetres.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    /// Distance to the right of the origin.
    pub x: f64,
    /// Distance below the origin.
    pub y: f64,
}

impl Point {
    /// The origin.
    pub const ZERO: Point = Point { x: 0.0, y: 0.0 };

    /// The point `(x, y)`.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// The point a fraction `t` of the way from `self` to `other`.
    pub fn lerp(self, other: Point, t: f64) -> Point {
        self + (other - self) * t
    }

    /// The dot product of two displacements.
    pub fn dot(self, other: Point) -> f64 {
        self.x * other.x + self.y * other.y
    }

    /// The cross product of two displacements: `x1 * y2 - y1 * x2`.
    pub fn cross(self, other: Point) -> f64 {
        self.x * other.y - self.y * other.x
    }

    /// The length of this displacement.
    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    /// The distance to `other`.
    pub fn distance(self, other: Point) -> f64 {
        (other - self).length()
    }

    /// Whether both coordinates are finite.
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

impl Add for Point {
    type Output = Point;
    fn add(self, rhs: Point) -> Point {
        Point::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Point {
    type Output = Point;
    fn sub(self, rhs: Point) -> Point {
        Point::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Mul<f64> for Point {
    type Output = Point;
    fn mul(self, rhs: f64) -> Point {
        Point::new(self.x * rhs, self.y * rhs)
    }
}

/// An axis-aligned bounding box in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    /// The top-left corner: the smallest `x` and `y`.
    pub min: Point,
    /// The bottom-right corner: the largest `x` and `y`.
    pub max: Point,
}

impl Bounds {
    /// The box containing just `point`.
    pub const fn at(point: Point) -> Self {
        Self {
            min: point,
            max: point,
        }
    }

    /// Extent along `x`.
    pub fn width(&self) -> f64 {
        self.max.x - self.min.x
    }

    /// Extent along `y`.
    pub fn height(&self) -> f64 {
        self.max.y - self.min.y
    }

    /// The extent as a physical size.
    pub fn size(&self) -> Size {
        Size::new(self.width(), self.height())
    }

    /// Grows the box to include `point`.
    pub fn include(&mut self, point: Point) {
        self.min.x = self.min.x.min(point.x);
        self.min.y = self.min.y.min(point.y);
        self.max.x = self.max.x.max(point.x);
        self.max.y = self.max.y.max(point.y);
    }

    /// The smallest box containing both `self` and `other`.
    pub fn union(mut self, other: Bounds) -> Bounds {
        self.include(other.min);
        self.include(other.max);
        self
    }
}

/// One piece of a contour, continuing from where the previous piece ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Segment {
    /// A straight line to `to`.
    Line {
        /// Where the line ends.
        to: Point,
    },
    /// A cubic Bézier curve to `to`.
    Cubic {
        /// The control point that sets the direction leaving the start.
        ctrl1: Point,
        /// The control point that sets the direction arriving at `to`.
        ctrl2: Point,
        /// Where the curve ends.
        to: Point,
    },
}

impl Segment {
    /// Where the segment ends.
    pub const fn end(&self) -> Point {
        match *self {
            Segment::Line { to } | Segment::Cubic { to, .. } => to,
        }
    }

    fn map_points(&self, map: &mut impl FnMut(Point) -> Point) -> Segment {
        match *self {
            Segment::Line { to } => Segment::Line { to: map(to) },
            Segment::Cubic { ctrl1, ctrl2, to } => Segment::Cubic {
                ctrl1: map(ctrl1),
                ctrl2: map(ctrl2),
                to: map(to),
            },
        }
    }

    fn points(&self) -> impl Iterator<Item = Point> {
        let (controls, to) = match *self {
            Segment::Line { to } => (None, to),
            Segment::Cubic { ctrl1, ctrl2, to } => (Some([ctrl1, ctrl2]), to),
        };
        controls.into_iter().flatten().chain(std::iter::once(to))
    }
}

/// The point at parameter `t` of the cubic Bézier `p0 p1 p2 p3`.
fn cubic_point(p0: Point, p1: Point, p2: Point, p3: Point, t: f64) -> Point {
    let u = 1.0 - t;
    p0 * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + p3 * (t * t * t)
}

/// The parameters strictly inside 0..1 where one coordinate of a cubic
/// Bézier with values `p0 p1 p2 p3` has a stationary point.
fn cubic_extrema(p0: f64, p1: f64, p2: f64, p3: f64) -> impl Iterator<Item = f64> {
    // A third of the derivative is a*t^2 + b*t + c.
    let a = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
    let b = 2.0 * (p0 - 2.0 * p1 + p2);
    let c = p1 - p0;
    let mut roots = [f64::NAN; 2];
    if a == 0.0 {
        if b != 0.0 {
            roots[0] = -c / b;
        }
    } else {
        let discriminant = b * b - 4.0 * a * c;
        if discriminant >= 0.0 {
            // The form that avoids cancellation between -b and the root.
            let q = -0.5 * (b + discriminant.sqrt().copysign(b));
            roots[0] = q / a;
            if q != 0.0 {
                roots[1] = c / q;
            }
        }
    }
    roots.into_iter().filter(|t| *t > 0.0 && *t < 1.0)
}

/// A connected run of segments: one outline, one hole, or one open stroke.
#[derive(Debug, Clone, PartialEq)]
pub struct Contour {
    /// Where the contour begins.
    pub start: Point,
    /// The segments, each continuing from the end of the one before.
    pub segments: Vec<Segment>,
    /// Whether the contour is closed. A closed contour is joined from its
    /// last point back to `start` with a straight line if the two differ.
    pub closed: bool,
}

impl Contour {
    /// An open contour with no segments yet, beginning at `start`.
    pub fn new(start: Point) -> Self {
        Self {
            start,
            segments: Vec::new(),
            closed: false,
        }
    }

    /// A closed contour of straight lines through `points`, or `None` if
    /// there are fewer than three.
    pub fn polygon(points: &[Point]) -> Option<Self> {
        let (&start, rest) = points.split_first()?;
        if rest.len() < 2 {
            return None;
        }
        let segments = rest.iter().map(|&to| Segment::Line { to }).collect();
        Some(Self {
            start,
            segments,
            closed: true,
        })
    }

    /// Adds a straight line to `to`.
    pub fn line_to(mut self, to: Point) -> Self {
        self.segments.push(Segment::Line { to });
        self
    }

    /// Adds a cubic Bézier curve to `to`.
    pub fn cubic_to(mut self, ctrl1: Point, ctrl2: Point, to: Point) -> Self {
        self.segments.push(Segment::Cubic { ctrl1, ctrl2, to });
        self
    }

    /// Adds a quadratic Bézier curve to `to`, stored as the cubic that traces
    /// exactly the same curve.
    pub fn quad_to(self, ctrl: Point, to: Point) -> Self {
        let from = self.end();
        let ctrl1 = from.lerp(ctrl, 2.0 / 3.0);
        let ctrl2 = to.lerp(ctrl, 2.0 / 3.0);
        self.cubic_to(ctrl1, ctrl2, to)
    }

    /// Marks the contour closed.
    pub fn close(mut self) -> Self {
        self.closed = true;
        self
    }

    /// The point the contour currently ends at: the end of its last segment,
    /// or `start` if it has none.
    pub fn end(&self) -> Point {
        self.segments.last().map_or(self.start, Segment::end)
    }

    /// Every point that defines the contour, control points included, in
    /// order.
    pub fn points(&self) -> impl Iterator<Item = Point> {
        std::iter::once(self.start).chain(self.segments.iter().flat_map(Segment::points))
    }

    /// The contour with `map` applied to every defining point.
    ///
    /// This is exact for an affine map (move, scale, rotate, skew). For any
    /// other map it moves the control points only, which is not the same as
    /// warping the curve; subdivide first if that matters.
    pub fn map_points(&self, mut map: impl FnMut(Point) -> Point) -> Contour {
        Contour {
            start: map(self.start),
            segments: self
                .segments
                .iter()
                .map(|segment| segment.map_points(&mut map))
                .collect(),
            closed: self.closed,
        }
    }

    /// The exact bounding box of the curve itself, which can be smaller than
    /// the box around its control points.
    pub fn bounds(&self) -> Bounds {
        let mut bounds = Bounds::at(self.start);
        let mut from = self.start;
        for segment in &self.segments {
            if let Segment::Cubic { ctrl1, ctrl2, to } = *segment {
                let xs = cubic_extrema(from.x, ctrl1.x, ctrl2.x, to.x);
                let ys = cubic_extrema(from.y, ctrl1.y, ctrl2.y, to.y);
                for t in xs.chain(ys) {
                    bounds.include(cubic_point(from, ctrl1, ctrl2, to, t));
                }
            }
            from = segment.end();
            bounds.include(from);
        }
        bounds
    }

    /// The area enclosed by the contour, exactly, with a sign that tells
    /// which way it runs: positive when it runs clockwise as drawn (with `y`
    /// down), negative when anticlockwise. An open contour is treated as if
    /// it were closed with a straight line.
    pub fn signed_area(&self) -> f64 {
        let mut twice_area = 0.0;
        let mut from = self.start;
        for segment in &self.segments {
            match *segment {
                Segment::Line { to } => twice_area += from.cross(to),
                Segment::Cubic { ctrl1, ctrl2, to } => {
                    // The integral of (x dy - y dx) along a cubic Bézier, in
                    // closed form.
                    twice_area += (6.0 * from.cross(ctrl1)
                        + 3.0 * from.cross(ctrl2)
                        + from.cross(to)
                        + 3.0 * ctrl1.cross(ctrl2)
                        + 3.0 * ctrl1.cross(to)
                        + 6.0 * ctrl2.cross(to))
                        / 10.0;
                }
            }
            from = segment.end();
        }
        twice_area += from.cross(self.start);
        twice_area / 2.0
    }

    /// The same contour traced in the opposite direction.
    pub fn reversed(&self) -> Contour {
        let mut segments = Vec::with_capacity(self.segments.len());
        // Walking backwards, each segment ends where the one before it began.
        let starts = std::iter::once(self.start).chain(self.segments.iter().map(Segment::end));
        let pairs: Vec<(Point, Segment)> = starts.zip(self.segments.iter().copied()).collect();
        for &(segment_start, segment) in pairs.iter().rev() {
            segments.push(match segment {
                Segment::Line { .. } => Segment::Line { to: segment_start },
                Segment::Cubic { ctrl1, ctrl2, .. } => Segment::Cubic {
                    ctrl1: ctrl2,
                    ctrl2: ctrl1,
                    to: segment_start,
                },
            });
        }
        Contour {
            start: self.end(),
            segments,
            closed: self.closed,
        }
    }

    /// The contour as a polyline that stays within `tolerance` millimetres of
    /// the true curve.
    ///
    /// The first vertex is `start`. For a closed contour the closing edge
    /// back to the first vertex is implied: a final vertex that merely
    /// repeats the first is left out.
    ///
    /// # Panics
    ///
    /// Panics if `tolerance` is not finite and greater than zero.
    pub fn flatten(&self, tolerance: f64) -> Vec<Point> {
        assert!(
            tolerance.is_finite() && tolerance > 0.0,
            "flatten tolerance must be greater than zero, got {tolerance}"
        );
        let mut vertices = vec![self.start];
        let mut from = self.start;
        for segment in &self.segments {
            match *segment {
                Segment::Line { to } => vertices.push(to),
                Segment::Cubic { ctrl1, ctrl2, to } => {
                    let pieces = cubic_pieces(from, ctrl1, ctrl2, to, tolerance);
                    for piece in 1..pieces {
                        let t = piece as f64 / pieces as f64;
                        vertices.push(cubic_point(from, ctrl1, ctrl2, to, t));
                    }
                    vertices.push(to);
                }
            }
            from = segment.end();
        }
        if self.closed && vertices.len() > 1 && vertices.last() == vertices.first() {
            vertices.pop();
        }
        vertices
    }

    fn collect(&self, must_close: bool, problems: &mut Problems) {
        problems.require(
            self.points().all(Point::is_finite),
            "",
            "every coordinate must be a finite number",
        );
        problems.require(
            !self.segments.is_empty(),
            "segments",
            "must have at least one segment",
        );
        if must_close {
            problems.require(self.closed, "closed", "a filled contour must be closed");
        }
    }
}

/// How many equal parameter steps flatten the cubic `p0 p1 p2 p3` to within
/// `tolerance`.
///
/// A chord across a parameter step `h` strays from the curve by at most
/// `h^2 / 8` times the largest second derivative, and the second derivative
/// of a cubic Bézier is bounded by six times the larger second difference of
/// its control points. Solving for `h` gives the step count.
fn cubic_pieces(p0: Point, p1: Point, p2: Point, p3: Point, tolerance: f64) -> usize {
    let bend = (p0 - p1 * 2.0 + p2)
        .length()
        .max((p1 - p2 * 2.0 + p3).length());
    let pieces = (0.75 * bend / tolerance).sqrt().ceil();
    // A curve with non-finite coordinates has no meaningful flattening;
    // return its end points rather than loop for ever.
    if pieces.is_finite() {
        (pieces as usize).max(1)
    } else {
        1
    }
}

/// One shape: an outline together with any holes cut from it, or a single
/// stroke. It becomes one `<path>` element on export.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Path {
    /// The contours of the shape.
    pub contours: Vec<Contour>,
}

impl Path {
    /// A path made of `contours`.
    pub fn new(contours: Vec<Contour>) -> Self {
        Self { contours }
    }

    /// The path with `map` applied to every defining point; see
    /// [`Contour::map_points`] for when that is exact.
    pub fn map_points(&self, mut map: impl FnMut(Point) -> Point) -> Path {
        Path {
            contours: self
                .contours
                .iter()
                .map(|contour| contour.map_points(&mut map))
                .collect(),
        }
    }

    /// The exact bounding box of the path, or `None` if it has no contours.
    pub fn bounds(&self) -> Option<Bounds> {
        self.contours
            .iter()
            .map(Contour::bounds)
            .reduce(Bounds::union)
    }

    /// The number of segments in the path: its node count, which tracing
    /// keeps within a budget.
    pub fn segment_count(&self) -> usize {
        self.contours
            .iter()
            .map(|contour| contour.segments.len())
            .sum()
    }
}

impl From<Contour> for Path {
    fn from(contour: Contour) -> Self {
        Self {
            contours: vec![contour],
        }
    }
}

/// The paths that share one operation and one set of laser settings. Each
/// layer becomes one layer, in its own colour, in the control software.
#[derive(Debug, Clone, PartialEq)]
pub struct VectorLayer {
    /// Display name, unique within the artwork. It is the name of the job
    /// layer ([`crate::job::JobLayer`]) that holds this layer's settings:
    /// artwork and job are paired by layer name, not by position, so a job
    /// may also have raster layers that no vector artwork knows of.
    pub name: String,
    /// What the laser does with the paths: [`Operation::FillEngrave`] or
    /// [`Operation::Score`].
    pub operation: Operation,
    /// The shapes or strokes of the layer.
    pub paths: Vec<Path>,
}

/// Vector artwork at its real physical size, ready to be warped, previewed or
/// exported.
#[derive(Debug, Clone, PartialEq)]
pub struct VectorArt {
    /// The size of the artwork's page. The paths lie within
    /// `0..=width` by `0..=height` ([`VectorArt::validate`] checks), and on
    /// export this becomes the SVG's width, height and viewBox.
    pub size_mm: Size,
    /// The layers, bottom first, each with a name of its own.
    pub layers: Vec<VectorLayer>,
}

/// How far outside its page a path may stray before [`VectorArt::validate`]
/// objects: a thousandth of a millimetre.
///
/// That forgives rounding, including the rounding of a file: an SVG keeps
/// four decimals, which can move a curve that touches the edge of its page
/// by a twentieth of this, and artwork that was valid before it was written
/// must still be valid when it is read back. It forgives nothing a laser
/// could show (its finest spot is thirty times this), and nothing like the
/// mistake the check exists for, artwork left in the wrong unit.
const PAGE_TOLERANCE_MM: f64 = 1e-3;

impl VectorArt {
    /// The artwork with `map` applied to every defining point and the page
    /// size left as it is; see [`Contour::map_points`] for when that is
    /// exact.
    pub fn map_points(&self, mut map: impl FnMut(Point) -> Point) -> VectorArt {
        VectorArt {
            size_mm: self.size_mm,
            layers: self
                .layers
                .iter()
                .map(|layer| VectorLayer {
                    name: layer.name.clone(),
                    operation: layer.operation,
                    paths: layer
                        .paths
                        .iter()
                        .map(|path| path.map_points(&mut map))
                        .collect(),
                })
                .collect(),
        }
    }

    /// The exact bounding box of everything drawn, or `None` if nothing is.
    pub fn bounds(&self) -> Option<Bounds> {
        self.layers
            .iter()
            .flat_map(|layer| &layer.paths)
            .filter_map(Path::bounds)
            .reduce(Bounds::union)
    }

    /// The total number of segments: the node count of the artwork.
    pub fn segment_count(&self) -> usize {
        self.layers
            .iter()
            .flat_map(|layer| &layer.paths)
            .map(Path::segment_count)
            .sum()
    }

    /// Checks that the artwork is well formed, listing every problem found:
    /// a positive page size; layers with names, each used once, and a vector
    /// operation; finite coordinates; no empty contours; closed contours in
    /// filled layers; and nothing drawn outside the page.
    ///
    /// The last check is what catches artwork left in the wrong unit, such as
    /// a trace still in pixels.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        problems.scope("size_mm", |p| self.size_mm.collect(p));
        let page = self.size_mm;
        let on_page = |bounds: &Bounds| {
            bounds.min.x >= -PAGE_TOLERANCE_MM
                && bounds.min.y >= -PAGE_TOLERANCE_MM
                && bounds.max.x <= page.width.get() + PAGE_TOLERANCE_MM
                && bounds.max.y <= page.height.get() + PAGE_TOLERANCE_MM
        };
        for (layer_index, layer) in self.layers.iter().enumerate() {
            problems.scope(&format!("layers[{layer_index}]"), |p| {
                p.require_text("name", &layer.name);
                let duplicate = self.layers[..layer_index]
                    .iter()
                    .any(|other| other.name == layer.name);
                p.require(
                    !duplicate,
                    "name",
                    format!("{:?} is used more than once", layer.name),
                );
                p.require(
                    layer.operation.is_vector(),
                    "operation",
                    format!("{} is not a vector operation", layer.operation),
                );
                let must_close = layer.operation == Operation::FillEngrave;
                for (path_index, path) in layer.paths.iter().enumerate() {
                    for (contour_index, contour) in path.contours.iter().enumerate() {
                        p.scope(
                            &format!("paths[{path_index}].contours[{contour_index}]"),
                            |p| {
                                contour.collect(must_close, p);
                                // A contour with a coordinate that is not a
                                // number has been reported already, and has
                                // no bounds to speak of.
                                if page.is_positive() && contour.points().all(Point::is_finite) {
                                    let bounds = contour.bounds();
                                    p.require(
                                        on_page(&bounds),
                                        "",
                                        format!(
                                            "reaches from ({}, {}) to ({}, {}), outside the {page} \
                                             page",
                                            bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y
                                        ),
                                    );
                                }
                            },
                        );
                    }
                }
            });
        }
        problems.finish("vector artwork")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The control-point offset that makes four cubics the closest fit to a
    /// circle of radius 1.
    const KAPPA: f64 = 0.552_284_749_830_793_4;

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() <= tolerance
    }

    /// A 2 x 1 rectangle at the origin, clockwise as drawn (y down).
    fn rectangle() -> Contour {
        Contour::polygon(&[pt(0.0, 0.0), pt(2.0, 0.0), pt(2.0, 1.0), pt(0.0, 1.0)]).unwrap()
    }

    /// A circle of `radius` about `centre` as four cubics, clockwise as drawn.
    fn circle(centre: Point, radius: f64) -> Contour {
        let k = KAPPA * radius;
        let at = |dx: f64, dy: f64| pt(centre.x + dx, centre.y + dy);
        Contour::new(at(radius, 0.0))
            .cubic_to(at(radius, k), at(k, radius), at(0.0, radius))
            .cubic_to(at(-k, radius), at(-radius, k), at(-radius, 0.0))
            .cubic_to(at(-radius, -k), at(-k, -radius), at(0.0, -radius))
            .cubic_to(at(k, -radius), at(radius, -k), at(radius, 0.0))
            .close()
    }

    /// An S-shaped cubic whose curve stays well inside its control box.
    fn wave() -> Contour {
        Contour::new(pt(0.0, 0.0)).cubic_to(pt(0.0, 10.0), pt(10.0, -10.0), pt(10.0, 0.0))
    }

    /// The largest distance from the true curve of `contour` to `polyline`.
    fn deviation(contour: &Contour, polyline: &[Point]) -> f64 {
        let distance_to_polyline = |point: Point| {
            polyline
                .windows(2)
                .map(|edge| {
                    let (a, b) = (edge[0], edge[1]);
                    let along = b - a;
                    let length_squared = along.dot(along);
                    let t = if length_squared == 0.0 {
                        0.0
                    } else {
                        ((point - a).dot(along) / length_squared).clamp(0.0, 1.0)
                    };
                    point.distance(a + along * t)
                })
                .fold(f64::INFINITY, f64::min)
        };
        let mut worst: f64 = 0.0;
        let mut from = contour.start;
        for segment in &contour.segments {
            if let Segment::Cubic { ctrl1, ctrl2, to } = *segment {
                for step in 0..=2000 {
                    let point = cubic_point(from, ctrl1, ctrl2, to, f64::from(step) / 2000.0);
                    worst = worst.max(distance_to_polyline(point));
                }
            }
            from = segment.end();
        }
        worst
    }

    #[test]
    fn point_arithmetic() {
        let a = pt(3.0, 4.0);
        let b = pt(1.0, -2.0);
        assert_eq!(a + b, pt(4.0, 2.0));
        assert_eq!(a - b, pt(2.0, 6.0));
        assert_eq!(a * 2.0, pt(6.0, 8.0));
        assert_eq!(a.dot(b), -5.0);
        assert_eq!(a.cross(b), -10.0);
        assert_eq!(a.length(), 5.0);
        assert_eq!(Point::ZERO.distance(a), 5.0);
        assert_eq!(a.lerp(b, 0.5), pt(2.0, 1.0));
        assert!(a.is_finite());
        assert!(!pt(f64::NAN, 0.0).is_finite());
        assert_eq!(Point::default(), Point::ZERO);
    }

    #[test]
    fn building_a_contour() {
        let contour = Contour::new(pt(1.0, 1.0)).line_to(pt(5.0, 1.0));
        assert!(!contour.closed);
        assert_eq!(contour.end(), pt(5.0, 1.0));
        assert_eq!(Contour::new(pt(1.0, 1.0)).end(), pt(1.0, 1.0));
        let closed = contour.line_to(pt(5.0, 4.0)).close();
        assert!(closed.closed);
        assert_eq!(closed.segments.len(), 2);
        assert_eq!(closed.points().count(), 3);
        assert_eq!(wave().points().count(), 4);
    }

    #[test]
    fn polygon_needs_three_points() {
        assert!(Contour::polygon(&[]).is_none());
        assert!(Contour::polygon(&[pt(0.0, 0.0), pt(1.0, 0.0)]).is_none());
        let triangle = Contour::polygon(&[pt(0.0, 0.0), pt(1.0, 0.0), pt(0.0, 1.0)]).unwrap();
        assert!(triangle.closed);
        assert_eq!(triangle.segments.len(), 2);
    }

    #[test]
    fn a_quadratic_is_raised_to_the_same_curve() {
        let (from, ctrl, to) = (pt(1.0, 2.0), pt(4.0, 9.0), pt(8.0, 3.0));
        let contour = Contour::new(from).quad_to(ctrl, to);
        let Segment::Cubic {
            ctrl1,
            ctrl2,
            to: end,
        } = contour.segments[0]
        else {
            panic!("expected a cubic");
        };
        assert_eq!(end, to);
        for step in 0..=20 {
            let t = f64::from(step) / 20.0;
            let u = 1.0 - t;
            let quadratic = from * (u * u) + ctrl * (2.0 * u * t) + to * (t * t);
            let cubic = cubic_point(from, ctrl1, ctrl2, to, t);
            assert!(quadratic.distance(cubic) < 1e-12, "t = {t}");
        }
    }

    #[test]
    fn bounds_of_lines_are_the_corners() {
        let bounds = rectangle().bounds();
        assert_eq!(bounds.min, pt(0.0, 0.0));
        assert_eq!(bounds.max, pt(2.0, 1.0));
        assert_eq!(bounds.width(), 2.0);
        assert_eq!(bounds.height(), 1.0);
        assert_eq!(bounds.size(), Size::new(2.0, 1.0));
    }

    #[test]
    fn bounds_follow_the_curve_not_the_control_points() {
        // The control points reach y = 10 and y = -10; the curve does not.
        let bounds = wave().bounds();
        assert!(close(bounds.min.x, 0.0, 1e-12) && close(bounds.max.x, 10.0, 1e-12));
        let expected = 10.0 * 3.0_f64.sqrt() / 6.0;
        assert!(close(bounds.max.y, expected, 1e-12), "{}", bounds.max.y);
        assert!(close(bounds.min.y, -expected, 1e-12), "{}", bounds.min.y);

        // An arch: the top is at three quarters of the control height.
        let arch = Contour::new(pt(0.0, 0.0)).cubic_to(pt(0.0, 4.0), pt(6.0, 4.0), pt(6.0, 0.0));
        assert!(close(arch.bounds().max.y, 3.0, 1e-12));
    }

    #[test]
    fn bounds_of_a_circle() {
        let bounds = circle(pt(10.0, 20.0), 5.0).bounds();
        assert!(close(bounds.min.x, 5.0, 1e-9) && close(bounds.max.x, 15.0, 1e-9));
        assert!(close(bounds.min.y, 15.0, 1e-9) && close(bounds.max.y, 25.0, 1e-9));
    }

    #[test]
    fn bounds_agree_with_dense_sampling() {
        let curves = [
            wave(),
            Contour::new(pt(3.0, 7.0)).cubic_to(pt(-4.0, 1.0), pt(12.0, 15.0), pt(5.0, -2.0)),
            Contour::new(pt(0.0, 0.0)).cubic_to(pt(1.0, 1.0), pt(2.0, 2.0), pt(3.0, 3.0)),
            Contour::new(pt(0.0, 0.0)).cubic_to(pt(9.0, 0.0), pt(-6.0, 0.0), pt(3.0, 0.0)),
        ];
        for contour in curves {
            let Segment::Cubic { ctrl1, ctrl2, to } = contour.segments[0] else {
                unreachable!()
            };
            let mut sampled = Bounds::at(contour.start);
            for step in 0..=20_000 {
                let t = f64::from(step) / 20_000.0;
                sampled.include(cubic_point(contour.start, ctrl1, ctrl2, to, t));
            }
            let exact = contour.bounds();
            // The exact box can only be a hair larger than the sampled one.
            for (exact, sampled) in [
                (exact.min.x, sampled.min.x),
                (exact.min.y, sampled.min.y),
                (exact.max.x, sampled.max.x),
                (exact.max.y, sampled.max.y),
            ] {
                assert!(
                    close(exact, sampled, 1e-6),
                    "{contour:?}: {exact} vs {sampled}"
                );
            }
        }
    }

    #[test]
    fn signed_area_gives_size_and_direction() {
        assert_eq!(rectangle().signed_area(), 2.0);
        assert_eq!(rectangle().reversed().signed_area(), -2.0);
        // Moving a shape does not change its area.
        let moved = rectangle().map_points(|p| p + pt(100.0, -40.0));
        assert!(close(moved.signed_area(), 2.0, 1e-9));
        // An open contour is closed with a straight line for the purpose.
        let open = Contour::new(pt(0.0, 0.0))
            .line_to(pt(2.0, 0.0))
            .line_to(pt(2.0, 1.0));
        assert_eq!(open.signed_area(), 1.0);
    }

    #[test]
    fn signed_area_of_curves_is_exact() {
        let ring = circle(pt(3.0, -2.0), 5.0);
        // Four cubics enclose slightly more than the true circle.
        let true_area = std::f64::consts::PI * 25.0;
        assert!(close(ring.signed_area(), true_area, true_area * 3e-4));
        assert!(ring.signed_area() > true_area);
        // The closed form agrees with the polygon area of a fine flattening.
        let polygon = Contour::polygon(&ring.flatten(1e-7)).unwrap();
        assert!(close(ring.signed_area(), polygon.signed_area(), 1e-4));
        assert!(close(
            ring.reversed().signed_area(),
            -ring.signed_area(),
            1e-9
        ));
    }

    #[test]
    fn reversed_traces_the_same_curve_backwards() {
        for contour in [rectangle(), circle(pt(0.0, 0.0), 3.0), wave()] {
            let reversed = contour.reversed();
            assert_eq!(reversed.closed, contour.closed);
            assert_eq!(reversed.start, contour.end());
            assert_eq!(reversed.end(), contour.start);
            assert_eq!(reversed.segments.len(), contour.segments.len());
            assert_eq!(reversed.reversed(), contour);
            let forwards = contour.bounds();
            let backwards = reversed.bounds();
            assert!(close(forwards.min.x, backwards.min.x, 1e-12));
            assert!(close(forwards.max.y, backwards.max.y, 1e-12));
        }
    }

    #[test]
    fn flatten_stays_within_tolerance() {
        let contours = [
            wave(),
            circle(pt(50.0, 50.0), 40.0),
            Contour::new(pt(3.0, 7.0)).cubic_to(pt(-40.0, 1.0), pt(120.0, 15.0), pt(5.0, -2.0)),
        ];
        for contour in &contours {
            let mut previous_len = 0;
            for tolerance in [1.0, 0.1, 0.01, 0.001] {
                let mut polyline = contour.flatten(tolerance);
                if contour.closed {
                    polyline.push(polyline[0]);
                }
                let worst = deviation(contour, &polyline);
                assert!(worst <= tolerance, "tolerance {tolerance}: off by {worst}");
                // A tighter tolerance never uses fewer vertices.
                assert!(polyline.len() >= previous_len);
                previous_len = polyline.len();
            }
        }
    }

    #[test]
    fn flatten_keeps_lines_and_end_points_exact() {
        assert_eq!(
            rectangle().flatten(0.01),
            [pt(0.0, 0.0), pt(2.0, 0.0), pt(2.0, 1.0), pt(0.0, 1.0)]
        );
        // A closed contour that returns to its start does not repeat it.
        let ring = circle(pt(0.0, 0.0), 10.0);
        let vertices = ring.flatten(0.01);
        assert_eq!(vertices[0], ring.start);
        assert_ne!(vertices.last(), vertices.first());
        // An open one keeps its last point.
        let open = wave().flatten(0.01);
        assert_eq!(open[0], pt(0.0, 0.0));
        assert_eq!(*open.last().unwrap(), pt(10.0, 0.0));
        // A cubic that is really a straight line needs no extra vertices.
        let straight =
            Contour::new(pt(0.0, 0.0)).cubic_to(pt(1.0, 1.0), pt(2.0, 2.0), pt(3.0, 3.0));
        assert_eq!(straight.flatten(0.001), [pt(0.0, 0.0), pt(3.0, 3.0)]);
    }

    #[test]
    fn flatten_survives_non_finite_coordinates() {
        let broken =
            Contour::new(pt(0.0, 0.0)).cubic_to(pt(f64::INFINITY, 0.0), pt(1.0, 1.0), pt(2.0, 0.0));
        assert_eq!(broken.flatten(0.1).len(), 2);
    }

    #[test]
    #[should_panic(expected = "flatten tolerance must be greater than zero")]
    fn flatten_rejects_a_zero_tolerance() {
        let _ = wave().flatten(0.0);
    }

    #[test]
    fn mapping_points_is_exact_for_an_affine_map() {
        let scale_and_move = |p: Point| pt(p.x * 2.0 + 5.0, p.y * 0.5 - 1.0);
        let original = circle(pt(3.0, 4.0), 2.0);
        let mapped = original.map_points(scale_and_move);
        let Segment::Cubic { ctrl1, ctrl2, to } = original.segments[0] else {
            unreachable!()
        };
        let Segment::Cubic {
            ctrl1: m1,
            ctrl2: m2,
            to: m3,
        } = mapped.segments[0]
        else {
            unreachable!()
        };
        for step in 0..=10 {
            let t = f64::from(step) / 10.0;
            let before = scale_and_move(cubic_point(original.start, ctrl1, ctrl2, to, t));
            let after = cubic_point(mapped.start, m1, m2, m3, t);
            assert!(before.distance(after) < 1e-12);
        }
    }

    fn sample_art() -> VectorArt {
        let badge = Path::new(vec![
            circle(pt(20.0, 20.0), 15.0),
            circle(pt(20.0, 20.0), 8.0).reversed(),
        ]);
        VectorArt {
            size_mm: Size::new(60.0, 40.0),
            layers: vec![
                VectorLayer {
                    name: "Fill".to_owned(),
                    operation: Operation::FillEngrave,
                    paths: vec![badge, Path::from(rectangle())],
                },
                VectorLayer {
                    name: "Score".to_owned(),
                    operation: Operation::Score,
                    paths: vec![Path::from(wave().map_points(|p| p + pt(45.0, 20.0)))],
                },
            ],
        }
    }

    #[test]
    fn art_bounds_and_counts() {
        let art = sample_art();
        art.validate().unwrap();
        let bounds = art.bounds().unwrap();
        assert!(close(bounds.min.x, 0.0, 1e-9) && close(bounds.min.y, 0.0, 1e-9));
        assert!(close(bounds.max.x, 55.0, 1e-9) && close(bounds.max.y, 35.0, 1e-9));
        // Two circles of four cubics, a rectangle of three lines, one wave.
        assert_eq!(art.segment_count(), 4 + 4 + 3 + 1);
        assert_eq!(art.layers[0].paths[0].segment_count(), 8);

        let empty = VectorArt {
            size_mm: Size::new(10.0, 10.0),
            layers: Vec::new(),
        };
        assert!(empty.bounds().is_none());
        assert_eq!(empty.segment_count(), 0);
        assert!(Path::default().bounds().is_none());
        empty.validate().unwrap();
    }

    #[test]
    fn a_hole_runs_the_other_way() {
        let art = sample_art();
        let badge = &art.layers[0].paths[0];
        assert!(badge.contours[0].signed_area() > 0.0);
        assert!(badge.contours[1].signed_area() < 0.0);
    }

    #[test]
    fn art_can_be_moved_as_a_whole() {
        let art = sample_art();
        let moved = art.map_points(|p| p + pt(1.0, 2.0));
        assert_eq!(moved.size_mm, art.size_mm);
        assert_eq!(moved.segment_count(), art.segment_count());
        let (before, after) = (art.bounds().unwrap(), moved.bounds().unwrap());
        assert!(close(after.min.x - before.min.x, 1.0, 1e-9));
        assert!(close(after.max.y - before.max.y, 2.0, 1e-9));
    }

    #[test]
    fn validation_lists_every_problem() {
        let mut art = sample_art();
        art.size_mm = Size::new(0.0, 40.0);
        art.layers[0].name.clear();
        // A filled contour left open.
        art.layers[0].paths[1].contours[0].closed = false;
        // A raster operation on vector artwork.
        art.layers[1].operation = Operation::DitherEngrave;
        // A contour with nothing in it and a coordinate that is not a number.
        art.layers[1].paths[0].contours[0] = Contour::new(pt(f64::NAN, 0.0));

        let error = art.validate().unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(
            fields,
            [
                "size_mm.width",
                "layers[0].name",
                "layers[0].paths[1].contours[0].closed",
                "layers[1].operation",
                "layers[1].paths[0].contours[0]",
                "layers[1].paths[0].contours[0].segments",
            ]
        );
    }

    #[test]
    fn open_contours_are_fine_in_a_score_layer() {
        let art = sample_art();
        assert!(!art.layers[1].paths[0].contours[0].closed);
        art.validate().unwrap();
    }

    /// Artwork and job are paired by layer name, so a name may be used once.
    #[test]
    fn layer_names_must_be_unique() {
        let mut art = sample_art();
        art.layers[1].name = "Fill".to_owned();
        let error = art.validate().unwrap_err();
        assert_eq!(error.problems().len(), 1);
        assert_eq!(error.problems()[0].field, "layers[1].name");
        assert_eq!(
            error.problems()[0].message,
            "\"Fill\" is used more than once"
        );
    }

    /// A trace left in pixels, at ten pixels to the millimetre, is ten times
    /// too big for its page; that is caught here and not on the laser.
    #[test]
    fn artwork_outside_its_page_is_refused() {
        let in_pixels = sample_art().map_points(|p| p * 10.0);
        let error = in_pixels.validate().unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(
            fields,
            [
                "layers[0].paths[0].contours[0]",
                "layers[0].paths[0].contours[1]",
                "layers[1].paths[0].contours[0]",
            ],
            "the small rectangle still fits; everything else is off the page"
        );
        assert!(
            error.problems()[0]
                .message
                .ends_with("outside the 60 x 40 mm page"),
            "{error}"
        );

        // Shifted so that it starts left of the page.
        let shifted = sample_art().map_points(|p| p + pt(-0.5, 0.0));
        assert!(shifted.validate().is_err());
    }

    #[test]
    fn artwork_that_touches_the_edge_of_its_page_is_fine() {
        // Exactly on the edges, and a rounding error beyond them.
        let on_edge = |nudge: f64| VectorArt {
            size_mm: Size::new(2.0, 1.0),
            layers: vec![VectorLayer {
                name: "Fill".to_owned(),
                operation: Operation::FillEngrave,
                paths: vec![Path::from(rectangle().map_points(|p| p * (1.0 + nudge)))],
            }],
        };
        on_edge(0.0).validate().unwrap();
        on_edge(1e-12).validate().unwrap();
        // What four decimals in a file can do: the far corner, at 2 mm,
        // lands a few ten-thousandths of a millimetre past the edge.
        on_edge(2e-4).validate().unwrap();
        // Two thousandths of a millimetre past it is past the tolerance.
        assert!(on_edge(1e-3).validate().is_err());
    }
}
