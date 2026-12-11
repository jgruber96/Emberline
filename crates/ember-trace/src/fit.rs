//! Fitting: from a string of points to a path of straight lines and smooth
//! curves, with sharp corners kept sharp and as few pieces as will do.
//!
//! The points are what [`crate::contour`] follows round a shape, or what
//! [`crate::centreline`] finds down the middle of a stroke: one about every
//! pixel, each a little off the true edge. The path that comes out stays
//! within a stated tolerance of them.
//!
//! # How
//!
//! 1. **Straight runs.** The points are cut into the longest runs that each
//!    lie along a straight line to within the tolerance. Along a straight
//!    edge a run is the whole edge; round a curve the runs are the sides of
//!    a polygon drawn about it.
//! 2. **Corners.** Where two runs meet at an angle that no smooth curve
//!    could turn in the room there is, there is a corner, and it is put
//!    where the lines of the two runs cross: not at any one point of the
//!    data, which near a corner is always rounded or cut.
//! 3. **Curves.** Between corners, places on the runs where the path is
//!    well known (its middle, and points towards its ends) are candidates
//!    for joints, each with the direction the path has there. A search over
//!    them finds the fewest lines and cubic Béziers that pass through
//!    joints, keep their directions, and stay within the tolerance of every
//!    point between. The tolerance holds both ways: no curve strays further
//!    than it from the points, and none sets off from a corner, or arrives
//!    at one, turned back against the side it belongs to.
//! 4. **No crossings.** A closed path is checked for crossing itself. A
//!    stretch between two corners that crosses something is drawn again as
//!    straight lines through its points, and if that still crosses, the
//!    corner where the trouble is gives way to the points round it. The
//!    points of a traced outline never cross, so in the end nothing does.
//!
//! # Where the methods come from
//!
//! The least-squares fit of one cubic Bézier, with its points re-timed by
//! Newton's method, is Schneider's ("An algorithm for automatically fitting
//! digitized curves", Graphics Gems, 1990). Choosing the joints by a search
//! for the fewest pieces is the dynamic programming of Plass and Stone
//! ("Curve-fitting with piecewise parametric cubics", SIGGRAPH 1983).
//! Finding corners from the sides of a polygon about the shape, and putting
//! them where the sides' lines cross, follows the idea of Selinger's
//! "Potrace: a polygon-based tracing algorithm" (2003). All three are
//! written here from the papers.

use ember_core::vector::{Contour, Point, Segment};

use crate::crossing;
use crate::geom::{Line, best_line, distance_to_segment, right_of, turn, unit, unit_or};

/// How closely and how sharply a path is fitted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FitOptions {
    /// How far the path may stray from the points, in their own units
    /// (pixels, for a traced picture). It has to be at least as large as
    /// the points are off the true edge: half a pixel for a bitmap.
    pub tolerance: f64,
    /// How rounded a corner may be and still be drawn sharp: the radius of
    /// the rounding, in the points' units. A blurred or anti-aliased picture
    /// rounds every corner by about its blur.
    pub corner_radius: f64,
    /// Whether the points are the edge of the shape itself, as a traced
    /// outline's are. A corner then lies beyond them only by what the
    /// picture lost of its point. The points of a centreline are a middle
    /// worked out from the ink, rounded at every turn by up to the pen's
    /// width, and its corners lie where the lines of the sides cross.
    pub on_edge: bool,
}

impl FitOptions {
    /// Options with the given tolerance and the usual corner rounding, of
    /// one unit. The points are an edge.
    pub fn new(tolerance: f64) -> Self {
        Self {
            tolerance,
            corner_radius: 1.0,
            on_edge: true,
        }
    }

    fn sane(&self) -> Self {
        let positive = |value: f64, fallback: f64| {
            if value.is_finite() && value > 0.0 {
                value
            } else {
                fallback
            }
        };
        Self {
            tolerance: positive(self.tolerance, 0.5),
            corner_radius: positive(self.corner_radius, 1.0),
            on_edge: self.on_edge,
        }
    }
}

/// Fits a closed path to `points`, a closed string in which the last point
/// joins back to the first. Returns `None` if there are fewer than three
/// distinct points.
///
/// The path does not cross itself unless the points do: where the best fit
/// would, the stretches it would cross in are drawn as straight lines
/// instead, and failing that the whole path is.
pub fn fit_closed(points: &[Point], options: &FitOptions) -> Option<Contour> {
    let options = options.sane();
    let mut points = distinct(points, true);
    if points.len() < 3 {
        return None;
    }
    let fitted =
        closed_path(&mut points, &options).unwrap_or_else(|| polygon(&points, true, &options));
    Some(simple(fitted, &points, &options))
}

/// A closed path through `points` of straight lines only: with `every`,
/// through every one of the points; otherwise thinned to keep closer to
/// them than the tolerance, unless that would make it cross itself.
/// Returns `None` where [`fit_closed`] does.
///
/// It is what is left when a fitted path comes too close to another for
/// the two to be told apart: points traced from two edges never cross,
/// so lines through every one of them cannot cross either.
pub(crate) fn plain_closed(points: &[Point], options: &FitOptions, every: bool) -> Option<Contour> {
    let options = options.sane();
    let points = distinct(points, true);
    if points.len() < 3 {
        return None;
    }
    let all = FitOptions {
        tolerance: 0.0,
        ..options
    };
    if !every {
        let thinned = polygon(&points, true, &options);
        if crossing::crossings(&thinned, crossing::flatness(options.tolerance)).is_empty() {
            return Some(thinned);
        }
    }
    Some(polygon(&points, true, &all))
}

/// Fits an open path to `points`, from the first to the last. Returns
/// `None` if there are fewer than two distinct points.
pub fn fit_open(points: &[Point], options: &FitOptions) -> Option<Contour> {
    let options = options.sane();
    let points = distinct(points, false);
    if points.len() < 2 {
        return None;
    }
    Some(open_path(&points, &options).unwrap_or_else(|| polygon(&points, false, &options)))
}

/// `points` without those that repeat the one before them, or are not
/// numbers.
fn distinct(points: &[Point], closed: bool) -> Vec<Point> {
    const SAME: f64 = 1e-9;
    let mut kept: Vec<Point> = Vec::with_capacity(points.len());
    for &point in points {
        if point.is_finite() && kept.last().is_none_or(|last| last.distance(point) > SAME) {
            kept.push(point);
        }
    }
    while closed && kept.len() > 1 && kept[0].distance(kept[kept.len() - 1]) <= SAME {
        kept.pop();
    }
    kept
}

// ---- One cubic Bézier

/// The four weights of a cubic Bézier's control points at parameter `u`.
fn weights(u: f64) -> [f64; 4] {
    let v = 1.0 - u;
    [v * v * v, 3.0 * u * v * v, 3.0 * u * u * v, u * u * u]
}

fn cubic_at(c: &[Point; 4], u: f64) -> Point {
    let w = weights(u);
    c[0] * w[0] + c[1] * w[1] + c[2] * w[2] + c[3] * w[3]
}

/// The first derivative of the cubic at `u`.
fn cubic_velocity(c: &[Point; 4], u: f64) -> Point {
    let v = 1.0 - u;
    ((c[1] - c[0]) * (v * v) + (c[2] - c[1]) * (2.0 * u * v) + (c[3] - c[2]) * (u * u)) * 3.0
}

/// The second derivative of the cubic at `u`.
fn cubic_acceleration(c: &[Point; 4], u: f64) -> Point {
    let v = 1.0 - u;
    ((c[2] - c[1] * 2.0 + c[0]) * v + (c[3] - c[2] * 2.0 + c[1]) * u) * 6.0
}

/// A better parameter for `point` on the cubic than `u`: one step of
/// Newton's method towards the place where the curve passes closest.
fn nearer_parameter(c: &[Point; 4], point: Point, u: f64) -> f64 {
    let offset = cubic_at(c, u) - point;
    let velocity = cubic_velocity(c, u);
    let slope = velocity.dot(velocity) + offset.dot(cubic_acceleration(c, u));
    if slope.abs() < 1e-12 {
        return u;
    }
    (u - offset.dot(velocity) / slope).clamp(0.0, 1.0)
}

/// Solves `m * x = rhs` for three unknowns, or `None` if the equations do
/// not determine them.
fn solve3(m: [[f64; 3]; 3], rhs: [f64; 3]) -> Option<[f64; 3]> {
    let det = |m: &[[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let whole = det(&m);
    let size = m.iter().flatten().fold(0.0f64, |a, b| a.max(b.abs()));
    if !whole.is_finite() || whole.abs() <= 1e-12 * size * size * size {
        return None;
    }
    let mut x = [0.0; 3];
    for (column, value) in x.iter_mut().enumerate() {
        let mut replaced = m;
        for row in 0..3 {
            replaced[row][column] = rhs[row];
        }
        *value = det(&replaced) / whole;
    }
    x.iter().all(|value| value.is_finite()).then_some(x)
}

/// The control points of the cubic from `p0` to `p3` that best fits `data`
/// at the parameters `u`, in the least-squares sense.
///
/// An end with a direction (`t0` leaving `p0`, `t3` arriving at `p3`, both
/// pointing the way the path runs) keeps it: only how far the control point
/// lies along it is free. An end without one is a corner, and its control
/// point is free to lie anywhere.
fn best_cubic(
    data: &[Point],
    u: &[f64],
    p0: Point,
    t0: Option<Point>,
    p3: Point,
    t3: Option<Point>,
) -> [Point; 4] {
    let chord = p0.distance(p3);
    // What is used when the points do not say: control points a third of
    // the way along, which draws a gentle curve (or a straight line).
    let towards = |from: Point, to: Point, tangent: Option<Point>| {
        from + tangent.unwrap_or_else(|| unit(to - from)) * (chord / 3.0)
    };
    let fallback = [
        p0,
        towards(p0, p3, t0),
        towards(p3, p0, t3.map(|t| t * -1.0)),
        p3,
    ];
    if data.is_empty() {
        return fallback;
    }
    // The control point at the far end is `p3 - a3 * t3`.
    let back = t3.map(|t| t * -1.0);

    // Sums over the points of the products of the two inner weights, and of
    // each with what is left of the point once the ends' share is taken.
    let (mut b11, mut b12, mut b22) = (0.0, 0.0, 0.0);
    let (mut r1, mut r2) = (Point::ZERO, Point::ZERO);
    for (&point, &u) in data.iter().zip(u) {
        let w = weights(u);
        // With a direction at an end, that end's control point starts at
        // the end itself; without, it is wholly unknown.
        let from_p0 = if t0.is_some() { w[0] + w[1] } else { w[0] };
        let from_p3 = if t3.is_some() { w[2] + w[3] } else { w[3] };
        let rest = point - p0 * from_p0 - p3 * from_p3;
        b11 += w[1] * w[1];
        b12 += w[1] * w[2];
        b22 += w[2] * w[2];
        r1 = r1 + rest * w[1];
        r2 = r2 + rest * w[2];
    }

    let solved = match (t0, back) {
        (Some(t0), Some(back)) => {
            // Two unknowns: how far each control point lies along its
            // direction.
            let c01 = b12 * t0.dot(back);
            let det = b11 * b22 - c01 * c01;
            let (x0, x1) = (t0.dot(r1), back.dot(r2));
            (det.abs() > 1e-12 * b11 * b22).then(|| {
                let a0 = (x0 * b22 - x1 * c01) / det;
                let a3 = (b11 * x1 - c01 * x0) / det;
                (a0, a3, p0 + t0 * a0, p3 + back * a3)
            })
        }
        (None, Some(back)) => {
            // Three unknowns: the first control point, and how far the
            // second lies along its direction.
            solve3(
                [
                    [b11, 0.0, b12 * back.x],
                    [0.0, b11, b12 * back.y],
                    [b12 * back.x, b12 * back.y, b22],
                ],
                [r1.x, r1.y, back.dot(r2)],
            )
            .map(|[x, y, a3]| (1.0, a3, Point::new(x, y), p3 + back * a3))
        }
        (Some(t0), None) => solve3(
            [
                [b22, 0.0, b12 * t0.x],
                [0.0, b22, b12 * t0.y],
                [b12 * t0.x, b12 * t0.y, b11],
            ],
            [r2.x, r2.y, t0.dot(r1)],
        )
        .map(|[x, y, a0]| (a0, 1.0, p0 + t0 * a0, Point::new(x, y))),
        (None, None) => {
            let det = b11 * b22 - b12 * b12;
            (det.abs() > 1e-12 * b11 * b22).then(|| {
                let c1 = (r1 * b22 - r2 * b12) * (1.0 / det);
                let c2 = (r2 * b11 - r1 * b12) * (1.0 / det);
                (1.0, 1.0, c1, c2)
            })
        }
    };
    match solved {
        // A control point behind its end, or far beyond the other one,
        // makes a loop or a cusp: no curve a tracing wants.
        Some((a0, a3, c1, c2))
            if a0 > 1e-6 * chord
                && a3 > 1e-6 * chord
                && c1.is_finite()
                && c2.is_finite()
                && c1.distance(p0) <= 4.0 * chord
                && c2.distance(p3) <= 4.0 * chord =>
        {
            [p0, c1, c2, p3]
        }
        _ => fallback,
    }
}

/// How many times a trial fit re-times its points before giving up, unless
/// it has come close by then.
const RETIMINGS: usize = 5;

/// How many times the fit of a piece that has been chosen re-times its
/// points, to bring it as close to them as one cubic can come.
const SETTLING: usize = 12;

/// Fits one cubic from `p0` to `p3` through `data`, and returns it with the
/// greatest distance of any point of `data` from it. A trial fit stops as
/// soon as it is within `tolerance`; with `settle` it goes on to the closest
/// fit it can find.
fn fit_cubic(
    data: &[Point],
    p0: Point,
    t0: Option<Point>,
    p3: Point,
    t3: Option<Point>,
    tolerance: f64,
    settle: bool,
) -> ([Point; 4], f64) {
    // Each point's place along the curve, to begin with by distance along
    // the points themselves.
    let mut u = Vec::with_capacity(data.len());
    let (mut travelled, mut previous) = (0.0, p0);
    for &point in data {
        travelled += previous.distance(point);
        u.push(travelled);
        previous = point;
    }
    let whole = travelled + previous.distance(p3);
    for value in &mut u {
        *value = if whole > 0.0 { *value / whole } else { 0.5 };
    }

    let mut best: Option<([Point; 4], f64)> = None;
    for pass in 0..SETTLING {
        let cubic = best_cubic(data, &u, p0, t0, p3, t3);
        let mut error = 0.0f64;
        for (&point, u) in data.iter().zip(u.iter_mut()) {
            *u = nearer_parameter(&cubic, point, *u);
            error = error.max(cubic_at(&cubic, *u).distance(point));
        }
        if best.is_none_or(|(_, least)| error < least) {
            best = Some((cubic, error));
        }
        // Good enough, or so far off that re-timing will not save it.
        if !settle && (error <= tolerance || error > 16.0 * tolerance) {
            break;
        }
        // A trial that is still far off after a few passes is given up; a
        // near miss is worth the rest of them.
        let least = best.map_or(error, |(_, least)| least);
        if !settle && pass + 1 >= RETIMINGS && least > 2.0 * tolerance {
            break;
        }
    }
    best.expect("at least one fit is made")
}

// ---- Straight runs

/// Whether `points` lie along one straight line to within `tolerance`.
fn is_straight(points: &[Point], tolerance: f64) -> bool {
    if points.len() <= 2 {
        return true;
    }
    let line = best_line(points).expect("there are points");
    points
        .iter()
        .all(|&point| line.offset(point).abs() <= tolerance)
}

/// The last index of the longest straight run of `points` that begins at
/// `first`.
fn longest_run(points: &[Point], first: usize, tolerance: f64) -> usize {
    let limit = points.len() - 1;
    // Two points are always straight.
    let mut good = (first + 1).min(limit);
    if good == limit {
        return limit;
    }
    // Double the run until it fails, then halve the gap between the last
    // that held and the first that did not.
    let mut step = 2;
    let mut bad = loop {
        let last = (first + step).min(limit);
        if is_straight(&points[first..=last], tolerance) {
            good = last;
            if last == limit {
                return limit;
            }
            step *= 2;
        } else {
            break last;
        }
    };
    while bad - good > 1 {
        let middle = (good + bad) / 2;
        if is_straight(&points[first..=middle], tolerance) {
            good = middle;
        } else {
            bad = middle;
        }
    }
    good
}

/// Cuts `points` into straight runs, each as long as it can be made from
/// where the one before ended: the first and last index of each.
fn straight_runs(points: &[Point], tolerance: f64) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut first = 0;
    while first < points.len() {
        let last = longest_run(points, first, tolerance);
        runs.push((first, last));
        first = last + 1;
    }
    runs
}

/// Whether a run is known to be straight, known to be the side of a curve,
/// or too short to tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bend {
    Straight,
    Bowed,
    Unknown,
}

/// One straight run of points, with what is known of the path along it.
#[derive(Debug, Clone)]
struct Run {
    /// The first and last index of its points.
    first: usize,
    last: usize,
    /// The line through its middle part, pointing the way the path runs.
    line: Line,
    /// Where its first and last points are along the line.
    lo: f64,
    hi: f64,
    /// How far the path is to the right of the line at `x` along it:
    /// `bow[0] + bow[1] * x + bow[2] * x * x`. All zero for a run that is
    /// known to be straight, or too short to say anything of.
    bow: [f64; 3],
    /// How much of each end was left out of the line, as too near another
    /// run to be trusted: the path is not known there.
    trim: [f64; 2],
    bend: Bend,
}

impl Run {
    /// A run of `points[first..=last]`. The ends that meet another run are
    /// left out of the line: near a corner the points are rounded off, and
    /// a run reaches a little way round it.
    fn new(points: &[Point], first: usize, last: usize, tolerance: f64, ends: [bool; 2]) -> Self {
        let run = &points[first..=last];
        if run.len() == 1 {
            // One point has no direction of its own: take its neighbours'.
            // An end of an open path has a neighbour on one side only.
            let before = if ends[0] {
                points[(first + points.len() - 1) % points.len()]
            } else {
                run[0]
            };
            let after = if ends[1] {
                points[(last + 1) % points.len()]
            } else {
                run[0]
            };
            let line = Line {
                origin: run[0],
                dir: unit(after - before),
            };
            return Self {
                first,
                last,
                line,
                lo: 0.0,
                hi: 0.0,
                bow: [0.0; 3],
                trim: [0.0; 2],
                bend: Bend::Unknown,
            };
        }

        // How far along the run each point is.
        let mut travelled = Vec::with_capacity(run.len());
        let mut distance = 0.0;
        for (index, &point) in run.iter().enumerate() {
            if index > 0 {
                distance += run[index - 1].distance(point);
            }
            travelled.push(distance);
        }
        let trim = (0.15 * distance).clamp(1.0, 4.0);
        let trim = [
            if ends[0] { trim } else { 0.0 },
            if ends[1] { trim } else { 0.0 },
        ];
        let (from, to) = (trim[0], distance - trim[1]);
        let middle: Vec<Point> = run
            .iter()
            .zip(&travelled)
            .filter(|&(_, &at)| at >= from && at <= to)
            .map(|(&point, _)| point)
            .collect();
        let middle = if middle.len() >= 3 && run.len() >= 5 {
            middle
        } else {
            run.to_vec()
        };

        let line = best_line(&middle).expect("a run has points");
        let (lo, hi) = (line.along(run[0]), line.along(run[run.len() - 1]));
        let (lo, hi) = (lo.min(hi), hi.max(lo));

        // Is the run the side of a curve? Fit a parabola to its middle and
        // see how far it bows.
        let mut bow = [0.0; 3];
        let mut bend = Bend::Unknown;
        if middle.len() >= 6 {
            let mut s = [0.0f64; 5];
            let mut t = [0.0f64; 3];
            for &point in &middle {
                let (x, y) = (line.along(point), line.offset(point));
                let mut power = 1.0;
                for (index, sum) in s.iter_mut().enumerate() {
                    *sum += power;
                    if index < 3 {
                        t[index] += power * y;
                    }
                    power *= x;
                }
            }
            let fitted = solve3(
                [[s[0], s[1], s[2]], [s[1], s[2], s[3]], [s[2], s[3], s[4]]],
                t,
            );
            if let Some(parabola) = fitted {
                let half = (hi - lo) / 2.0;
                let sagitta = (parabola[2] * half * half).abs();
                if sagitta >= 0.5 * tolerance {
                    bow = parabola;
                    bend = Bend::Bowed;
                } else if sagitta <= 0.35 * tolerance {
                    bend = Bend::Straight;
                } else {
                    // Neither for certain; the parabola is still the best
                    // account there is of where the path runs.
                    bow = parabola;
                }
            }
        }
        Self {
            first,
            last,
            line,
            lo,
            hi,
            bow,
            trim,
            bend,
        }
    }

    fn length(&self) -> f64 {
        self.hi - self.lo
    }

    /// Where the path is, and which way it runs, at `x` along the run's
    /// line.
    fn path_at(&self, x: f64) -> (Point, Point) {
        let right = right_of(self.line.dir);
        let offset = self.bow[0] + self.bow[1] * x + self.bow[2] * x * x;
        let slope = self.bow[1] + 2.0 * self.bow[2] * x;
        (
            self.line.at(x) + right * offset,
            unit(self.line.dir + right * slope),
        )
    }
}

fn runs_of(points: &[Point], options: &FitOptions, closed: bool) -> Vec<Run> {
    let tolerance = options.tolerance;
    let spans = straight_runs(points, tolerance);
    let count = spans.len();
    let runs = spans
        .into_iter()
        .enumerate()
        .map(|(index, (first, last))| {
            // An open path's own two ends meet nothing.
            let ends = [closed || index > 0, closed || index + 1 < count];
            Run::new(points, first, last, tolerance, ends)
        })
        .collect();
    without_caps(points, runs, closed, options)
}

// ---- Corners

/// The smallest turn that can be a corner, in radians: ten degrees.
const LEAST_CORNER: f64 = 0.1745;

/// The turn between two straight sides that is a corner without more ado,
/// in radians: about seventeen degrees.
const PLAIN_CORNER: f64 = 0.3;

/// What lies between two runs that follow each other.
#[derive(Debug, Clone, Copy)]
struct Joint {
    /// Where the two runs' lines cross, or half-way between the runs where
    /// they do not usefully cross.
    at: Point,
    /// Whether the path turns a corner here.
    corner: bool,
}

/// What a corner turning by `angle` loses of its point in a picture, as far
/// as where the lines of its sides cross: to rounding, where the corner is
/// rounded off at `FitOptions::corner_radius`, or to the picture fading out
/// where the shape is narrower than a pixel. These are two accounts of one
/// loss, and the picture loses what the larger says: a point rounded off at
/// a pixel's radius is two pixels across where it ends, and has not faded.
/// Both grow as the corner gets sharper, until it is a needle.
fn lost_point(angle: f64, options: &FitOptions) -> f64 {
    let sharpness = 1.0 / libm::cos(angle / 2.0).max(0.05);
    let rounded = options.corner_radius * (sharpness - 1.0);
    let faded = 0.5 * libm::tan(angle / 2.0).min(20.0);
    rounded.max(faded)
}

/// How far the crossing of two sides' lines may be from where the sides
/// meet in the points, for a turn of `angle`, for the joint to be a corner:
/// a few tolerances, since the sides' directions are not known exactly, and
/// what a corner of that angle loses of its point. The allowance stops
/// growing at twelve.
fn corner_allowance(angle: f64, options: &FitOptions) -> f64 {
    ((4.0 * options.tolerance).max(2.5) + lost_point(angle, options)).min(12.0)
}

/// Where to put a corner turning by `angle`, between run `a` and run `b`,
/// which follows it, whose sides' lines cross at `crossing`.
///
/// That is where the lines cross, unless the points are an edge
/// (`FitOptions::on_edge`) and it lies further from the points between the
/// two runs than the tolerance and what the corner can have lost of its
/// point. Then the crossing is no lost point but a guess from sides that
/// run nearly side by side, as at the round end of a pen stroke, where a
/// stroke a few pixels wide would end in a spike a millimetre long. The
/// corner is brought back towards the nearest point, to as far from it as
/// it may be.
fn corner_at(
    points: &[Point],
    a: &Run,
    b: &Run,
    crossing: Point,
    angle: f64,
    options: &FitOptions,
) -> Point {
    let mut nearest = points[a.last];
    let mut index = a.last;
    while index != b.first {
        index = (index + 1) % points.len();
        if points[index].distance(crossing) < nearest.distance(crossing) {
            nearest = points[index];
        }
    }
    let reach = options.tolerance + lost_point(angle, options);
    let away = crossing.distance(nearest);
    if !options.on_edge || away <= reach {
        crossing
    } else {
        nearest + (crossing - nearest) * (reach / away)
    }
}

/// The joint between run `a` and run `b`, which follows it.
fn joint(points: &[Point], a: &Run, b: &Run, options: &FitOptions) -> Joint {
    let gap = (points[a.last] + points[b.first]) * 0.5;
    // Where each run says the path is, and which way it runs, at the end
    // that faces the other. For the side of a curve that is the curve's
    // own direction there, not the side's: two sides of one smooth curve
    // then agree, and two that meet at a corner do not.
    let (end_a, dir_a) = a.path_at(a.hi);
    let (start_b, dir_b) = b.path_at(b.lo);
    let line_a = Line {
        origin: end_a,
        dir: dir_a,
    };
    let line_b = Line {
        origin: start_b,
        dir: dir_b,
    };
    let angle = turn(dir_a, dir_b).abs();
    let smooth = Joint {
        at: gap,
        corner: false,
    };
    if angle < LEAST_CORNER {
        return smooth;
    }
    let Some(crossing) = line_a.meet(&line_b) else {
        return smooth;
    };
    // The lines must cross about where the runs meet.
    if crossing.distance(gap) > corner_allowance(angle, options) {
        return smooth;
    }

    let corner = || Joint {
        at: corner_at(points, a, b, crossing, angle, options),
        corner: true,
    };
    // Two sides that are each long enough to be known straight, meeting at
    // a plain angle, make a corner. A curve gentle enough to have sides
    // that pass for straight turns less than this from one to the next.
    if a.bend == Bend::Straight && b.bend == Bend::Straight && angle >= PLAIN_CORNER {
        return corner();
    }
    // Otherwise the question is the one a person would ask: could a smooth
    // curve go round here? If one does, within the tolerance, there is no
    // corner.
    if smooth_curve_passes(points, a, b, options) {
        Joint {
            at: crossing,
            corner: false,
        }
    } else {
        corner()
    }
}

/// How far from a joint, at most, the smooth curve that would rule out a
/// corner there is asked to begin and end.
const SMOOTH_REACH: f64 = 6.0;

/// Whether one smooth curve from a point of run `a` a little way before its
/// end to a point of run `b` a little way after its start stays within
/// `tolerance` of the points between.
///
/// The curve is free at both ends: it is held to the points and to nothing
/// that was worked out about the runs, so that a run which is partly curve
/// and partly straight, and so is neither, does not mislead. To count as
/// smooth it must also turn no more tightly than a rounded corner is
/// allowed to (`FitOptions::corner_radius`).
fn smooth_curve_passes(points: &[Point], a: &Run, b: &Run, options: &FitOptions) -> bool {
    let tolerance = options.tolerance;
    let reach = |run: &Run| (run.length() / 2.0).min(SMOOTH_REACH);
    let (leave, join) = (a.hi - reach(a), b.lo + reach(b));
    let mut first = a.last;
    while first > a.first && a.line.along(points[first]) > leave {
        first -= 1;
    }
    let mut last = b.first;
    while last < b.last && b.line.along(points[last]) < join {
        last += 1;
    }
    // The points between the two, going round the end of the points if
    // the runs do.
    let mut data = Vec::new();
    let mut index = (first + 1) % points.len();
    while index != last && data.len() < points.len() {
        data.push(points[index]);
        index = (index + 1) % points.len();
    }
    if data.is_empty() || points[first].distance(points[last]) < 1e-9 {
        return true;
    }
    let (cubic, error) = fit_cubic(
        &data,
        points[first],
        None,
        points[last],
        None,
        tolerance,
        false,
    );
    if error > tolerance {
        return false;
    }
    // A cubic left free can still get round a corner, by doubling back on
    // itself almost to a point. That is no smooth curve: it is told by how
    // tightly it turns.
    let mut tightest = f64::INFINITY;
    for step in 1..TURN_SAMPLES {
        let u = step as f64 / TURN_SAMPLES as f64;
        let velocity = cubic_velocity(&cubic, u);
        let speed = velocity.length();
        let turning = velocity.cross(cubic_acceleration(&cubic, u)).abs();
        if turning > 0.0 {
            tightest = tightest.min(speed * speed * speed / turning);
        }
    }
    tightest >= SHARPEST_SMOOTH * options.corner_radius
}

/// At how many places along it a curve's tightness is measured.
const TURN_SAMPLES: usize = 32;

/// A curve that turns in less than this many times the corner rounding is
/// a corner.
const SHARPEST_SMOOTH: f64 = 3.5;

// ---- The tips of sharp corners

/// A run this short, in points and in length, may be the blunted tip of a
/// sharp corner.
const CAP_POINTS: usize = 4;
const CAP_LENGTH: f64 = 3.0;

/// The most points a blunted tip is made of.
const CAP_GROUP: usize = 6;

/// The smallest turn, in radians, whose tip is looked for: about 35 degrees.
const CAP_TURN: f64 = 0.6;

/// Leaves out the short runs that are the blunted tip of a sharp corner.
///
/// A picture cannot hold the point of a sharp corner: where the shape gets
/// narrower than a pixel it fades out, and the outline turns back a pixel
/// or two short of the point. Those few points make a run or two of their
/// own between the two sides. Where the sides' own lines cross close by,
/// the corner is there, and the runs between say nothing about it.
fn without_caps(points: &[Point], runs: Vec<Run>, closed: bool, options: &FitOptions) -> Vec<Run> {
    let count = runs.len();
    let is_cap = |run: &Run| run.last - run.first < CAP_POINTS && run.length() <= CAP_LENGTH;
    let Some(start) = runs.iter().position(|run| !is_cap(run)) else {
        return runs;
    };
    // Go through the runs from one that is not a tip: all the way round a
    // closed path, to the end of an open one.
    let steps = if closed { count } else { count - start };
    let at = |step: usize| (start + step) % count;
    let mut dropped = vec![false; count];
    let mut step = 1;
    while step < steps {
        if !is_cap(&runs[at(step)]) {
            step += 1;
            continue;
        }
        let mut after = step;
        let mut size = 0;
        while after < steps && is_cap(&runs[at(after)]) {
            size += runs[at(after)].last - runs[at(after)].first + 1;
            after += 1;
        }
        // The sides either side of the short runs. Round a closed path the
        // side after the last run is the one the search began from.
        if (after < steps || closed) && size <= CAP_GROUP && at(after) != at(step - 1) {
            let (a, b) = (&runs[at(step - 1)], &runs[at(after)]);
            let middle = (points[runs[at(step)].first] + points[runs[at(after - 1)].last]) * 0.5;
            if is_tip(a, b, middle, options) {
                for inside in step..after {
                    dropped[at(inside)] = true;
                }
            }
        }
        step = after;
    }
    runs.into_iter()
        .zip(dropped)
        .filter(|(_, dropped)| !dropped)
        .map(|(run, _)| run)
        .collect()
}

/// Whether sides `a` and `b` turn sharply and their lines cross near
/// `middle`, as close as the tip of such a corner can be to where the
/// picture loses it.
fn is_tip(a: &Run, b: &Run, middle: Point, options: &FitOptions) -> bool {
    let (end_a, dir_a) = a.path_at(a.hi);
    let (start_b, dir_b) = b.path_at(b.lo);
    let angle = turn(dir_a, dir_b).abs();
    if angle < CAP_TURN {
        return false;
    }
    let line_a = Line {
        origin: end_a,
        dir: dir_a,
    };
    let line_b = Line {
        origin: start_b,
        dir: dir_b,
    };
    let Some(crossing) = line_a.meet(&line_b) else {
        return false;
    };
    crossing.distance(middle) <= corner_allowance(angle, options)
}

// ---- Joints between corners

/// A place the path may be cut: an end of a piece, or a candidate joint on
/// a run.
#[derive(Debug, Clone, Copy)]
struct Node {
    at: Point,
    /// The direction of the path here, or `None` at a corner or a free end,
    /// where the pieces either side need not agree.
    tangent: Option<Point>,
    /// The way the path is heading hereabouts, for adding up how far a
    /// piece turns.
    heading: Point,
    /// The points before this index come before the node.
    cut: usize,
    /// Whether the node lies on the side of a curve, where no straight piece
    /// may begin or end.
    curved: bool,
}

/// A line or curve between two nodes.
#[derive(Debug, Clone, Copy)]
struct Piece {
    segment: Segment,
    error: f64,
    cubic: bool,
    /// Whether it had to be accepted outside the tolerance, because nothing
    /// else joined its two nodes.
    forced: bool,
}

/// How good a path from the start to a node is: fewest forced pieces, then
/// fewest pieces, then fewest curves, then closest.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Cost {
    forced: u32,
    pieces: u32,
    cubics: u32,
    error: f64,
}

impl Cost {
    const ZERO: Cost = Cost {
        forced: 0,
        pieces: 0,
        cubics: 0,
        error: 0.0,
    };

    fn plus(self, piece: &Piece) -> Cost {
        Cost {
            forced: self.forced + u32::from(piece.forced),
            pieces: self.pieces + 1,
            cubics: self.cubics + u32::from(piece.cubic),
            error: self.error + piece.error * piece.error,
        }
    }

    fn better_than(&self, other: &Cost) -> bool {
        (self.forced, self.pieces, self.cubics)
            .cmp(&(other.forced, other.pieces, other.cubics))
            .then(self.error.total_cmp(&other.error))
            .is_lt()
    }
}

/// The most points a trial fit looks at; a longer stretch is sampled.
const SAMPLE: usize = 40;

/// The share of the tolerance a curve may use; see `piece_between`.
const CURVE_SHARE: f64 = 0.85;

/// How many joints near each end of a straight run are a pixel apart.
const FINE_JOINTS: usize = 8;

/// A straight piece may leave a joint this far off the path's direction
/// there: the cosine of three degrees.
const LINE_ALIGNED: f64 = 0.998_63;

/// The most a single curve may turn, in radians: about 200 degrees.
const MOST_TURN: f64 = 3.5;

/// How many joints in a row may fail to be reached before the search stops
/// looking further from one node.
const PATIENCE: usize = 8;

/// The points of a path that may be closed, by an index that runs on past
/// the end and round again.
struct Ring<'a> {
    points: &'a [Point],
}

impl Ring<'_> {
    fn get(&self, index: usize) -> Point {
        self.points[index % self.points.len()]
    }

    /// Up to [`SAMPLE`] of the points from `from` up to but not including
    /// `to`, evenly spread.
    fn sample(&self, from: usize, to: usize, out: &mut Vec<Point>) {
        out.clear();
        let count = to.saturating_sub(from);
        if count <= SAMPLE {
            out.extend((from..to).map(|index| self.get(index)));
        } else {
            for step in 0..SAMPLE {
                // The first and the last are always among them.
                let offset = step * (count - 1) / (SAMPLE - 1);
                out.push(self.get(from + offset));
            }
        }
    }
}

/// The line or curve from node `a` to node `b`, if one stays within the
/// tolerance of the points between them.
fn piece_between(
    ring: &Ring,
    a: &Node,
    b: &Node,
    tolerance: f64,
    scratch: &mut Vec<Point>,
) -> Option<Piece> {
    let chord = b.at - a.at;
    let length = chord.length();
    if length <= 1e-9 {
        return None;
    }
    ring.sample(a.cut, b.cut, scratch);

    // A straight line, if it lies along the path at both joints.
    let dir = chord * (1.0 / length);
    let aligned = |tangent: Option<Point>| tangent.is_none_or(|t| t.dot(dir) >= LINE_ALIGNED);
    // Not from or to the side of a curve: a short chord of a large circle
    // passes every test of straightness there is, and is still not what
    // is wanted.
    if !a.curved && !b.curved && aligned(a.tangent) && aligned(b.tangent) {
        let error = scratch
            .iter()
            .map(|&point| distance_to_segment(point, a.at, b.at))
            .fold(0.0, f64::max);
        if error <= tolerance {
            return Some(Piece {
                segment: Segment::Line { to: b.at },
                error,
                cubic: false,
                forced: false,
            });
        }
    }

    // A curve is held to a little less than the tolerance: its distance
    // from the points is measured at a sample of them, and where each was
    // timed to fall, both of which can flatter it slightly.
    let allowed = CURVE_SHARE * tolerance;
    let (cubic, error) = fit_cubic(scratch, a.at, a.tangent, b.at, b.tangent, allowed, false);
    (error <= allowed && well_behaved(ring, a, b, &cubic, tolerance)).then_some(Piece {
        segment: Segment::Cubic {
            ctrl1: cubic[1],
            ctrl2: cubic[2],
            to: cubic[3],
        },
        error,
        cubic: true,
        forced: false,
    })
}

/// Whether a cubic fitted from node `a` to node `b` keeps to the path the
/// points between them describe: it sets off from a corner, and arrives at
/// one, going the way the path does there, and no part of it strays further
/// than `tolerance` from the path.
///
/// The fit itself only asks the other question, how far each point is from
/// the curve. A curve can answer that well and still swing out in a loop
/// between two points, or reach a corner turned back on itself, and either
/// makes the outline cross itself: a speck of ink outside the shape, and a
/// place covered twice.
fn well_behaved(ring: &Ring, a: &Node, b: &Node, cubic: &[Point; 4], tolerance: f64) -> bool {
    // A free end leaves or arrives along its first control point that is
    // not on it. At a corner, or the end of an open path, that has to be
    // about the way of the side it belongs to: a curve that arrives at a
    // corner from across it, or from beyond it, makes a hook there, and
    // the curve on the other side of the corner can cross it.
    let leaves = [cubic[1], cubic[2], cubic[3]]
        .into_iter()
        .map(|point| point - cubic[0])
        .find(|v| v.length() > 1e-9);
    let arrives = [cubic[2], cubic[1], cubic[0]]
        .into_iter()
        .map(|point| cubic[3] - point)
        .find(|v| v.length() > 1e-9);
    let along = |direction: Option<Point>, heading: Point| {
        direction.is_some_and(|direction| unit(direction).dot(heading) >= CORNER_LEAN)
    };
    if (a.tangent.is_none() && !along(leaves, a.heading))
        || (b.tangent.is_none() && !along(arrives, b.heading))
    {
        return false;
    }

    // The path: from `a`, through the points, to `b`. The curve is looked
    // at every so often along it, closely enough that a loop big enough
    // to matter cannot fall between two looks.
    let mut path = Vec::with_capacity(b.cut.saturating_sub(a.cut) + 2);
    path.push(a.at);
    path.extend((a.cut..b.cut).map(|index| ring.get(index)));
    path.push(b.at);
    let sides = path.len() - 1;
    let reach: f64 = cubic.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
    let looks = ((reach / STRAY_STEP).ceil() as usize).clamp(8, MOST_LOOKS);
    (1..looks).all(|step| {
        let u = step as f64 / looks as f64;
        let point = cubic_at(cubic, u);
        // A curve that keeps to the path is near the same share of it as
        // of the curve: look there first, and further off after.
        let guess = ((u * sides as f64) as usize).min(sides - 1);
        (0..sides).any(|offset| {
            [guess + offset, guess.wrapping_sub(offset)]
                .into_iter()
                .take(if offset == 0 { 1 } else { 2 })
                .filter(|&side| side < sides)
                .any(|side| distance_to_segment(point, path[side], path[side + 1]) <= tolerance)
        })
    })
}

/// How far a curve may set off from a corner, or arrive at one, from the
/// way of the side it belongs to: the cosine of thirty degrees. Within it
/// a curve can follow the rounding a picture gives every corner; past it,
/// the curves either side of a right angle can both set off along the
/// diagonal and cross there.
const CORNER_LEAN: f64 = 0.866;

/// The longest step, in the points' units, between two looks at a curve
/// for whether it strays from its points.
const STRAY_STEP: f64 = 0.5;

/// The most looks at one curve for whether it strays.
const MOST_LOOKS: usize = 96;

/// The fewest lines and curves that lead from the first of `nodes` to the
/// last through some of the others, each within the tolerance of the points
/// it passes.
fn fewest_pieces(ring: &Ring, nodes: &[Node], tolerance: f64) -> Vec<Piece> {
    let count = nodes.len();
    // How far the path has turned by each node.
    let mut turned = vec![0.0; count];
    for index in 1..count {
        turned[index] =
            turned[index - 1] + turn(nodes[index - 1].heading, nodes[index].heading).abs();
    }

    let mut best: Vec<Option<(Cost, usize, Piece)>> = vec![None; count];
    let mut scratch = Vec::with_capacity(SAMPLE);
    for from in 0..count - 1 {
        let so_far = match (from, &best[from]) {
            (0, _) => Cost::ZERO,
            (_, Some((cost, _, _))) => *cost,
            // Every node is reached from the one before it at least.
            (_, None) => unreachable!("node {from} was not reached"),
        };
        let mut failures = 0;
        for to in from + 1..count {
            if to > from + 1 && turned[to] - turned[from] > MOST_TURN {
                break;
            }
            let piece = piece_between(ring, &nodes[from], &nodes[to], tolerance, &mut scratch)
                .or_else(|| {
                    // Nothing fits between two neighbours: join them with a
                    // straight line all the same, so that the path is whole.
                    (to == from + 1).then(|| Piece {
                        segment: Segment::Line { to: nodes[to].at },
                        error: tolerance,
                        cubic: false,
                        forced: true,
                    })
                });
            match piece {
                Some(piece) => {
                    failures = 0;
                    let cost = so_far.plus(&piece);
                    if best[to]
                        .as_ref()
                        .is_none_or(|(least, _, _)| cost.better_than(least))
                    {
                        best[to] = Some((cost, from, piece));
                    }
                }
                None => {
                    failures += 1;
                    if failures > PATIENCE {
                        break;
                    }
                }
            }
        }
    }

    // Walk back from the last node.
    let mut pieces = Vec::new();
    let mut at = count - 1;
    while at > 0 {
        let (_, from, mut piece) = best[at].expect("every node is reached");
        if piece.cubic {
            // Now that it is chosen, bring it as close as it will come.
            let (a, b) = (&nodes[from], &nodes[at]);
            ring.sample(a.cut, b.cut, &mut scratch);
            let (cubic, error) =
                fit_cubic(&scratch, a.at, a.tangent, b.at, b.tangent, tolerance, true);
            if error < piece.error && well_behaved(ring, a, b, &cubic, tolerance) {
                piece.segment = Segment::Cubic {
                    ctrl1: cubic[1],
                    ctrl2: cubic[2],
                    to: cubic[3],
                };
                piece.error = error;
            }
        }
        pieces.push(piece);
        at = from;
    }
    pieces.reverse();
    pieces
}

/// How many times the tolerance is halved in looking for a closer path of
/// the same number of pieces.
const TIGHTENINGS: usize = 3;

/// The fewest pieces that lead through `nodes` within the tolerance, and of
/// the ways of doing it in that many pieces, a close one.
///
/// The search for the fewest pieces takes the first fit of each piece that
/// is good enough, so by itself it is content with a circle in four unequal
/// arcs that are each only just within the tolerance. Asking again for a
/// half, a quarter and an eighth of the tolerance, for as long as that
/// takes no more pieces, finds the four equal ones.
fn closest_pieces(ring: &Ring, nodes: &[Node], tolerance: f64) -> Vec<Piece> {
    let forced = |pieces: &[Piece]| pieces.iter().filter(|piece| piece.forced).count();
    let mut best = fewest_pieces(ring, nodes, tolerance);
    let mut tighter = tolerance;
    for _ in 0..TIGHTENINGS {
        tighter /= 2.0;
        let closer = fewest_pieces(ring, nodes, tighter);
        if closer.len() > best.len() || forced(&closer) > forced(&best) {
            break;
        }
        best = closer;
    }
    best
}

/// The candidate joints along `run`, whose points' indices are to be
/// counted on by `shift`.
fn candidates(ring: &Ring, run: &Run, shift: usize, tolerance: f64, nodes: &mut Vec<Node>) {
    let length = run.length();
    if run.first == run.last || length <= 0.0 {
        return;
    }
    // The middle, where the run's line is surest of the path; and towards
    // each end, so that a straight edge can end and a curve begin where it
    // really does. That matters: a curve made to take in even two pixels
    // of the straight beside it fits many times worse. So a run that is not
    // itself the side of a curve has joints a pixel apart near its ends,
    // and further apart after that.
    let mut places = vec![(run.lo + run.hi) / 2.0];
    for (end, trim) in run.trim.into_iter().enumerate() {
        // The side of a curve is not trusted near its ends, where it may
        // have run on into something else. A straight run is: its line was
        // fitted to its middle, and a joint too near its end, where the
        // path has already left the line, simply fits nothing.
        let mut inset = if run.bend == Bend::Bowed {
            (2.0 * tolerance).max(1.5).max(trim)
        } else {
            1.0
        };
        let mut fine = 0;
        while inset < length / 2.0 - 0.75 {
            places.push(if end == 0 {
                run.lo + inset
            } else {
                run.hi - inset
            });
            fine += 1;
            if run.bend != Bend::Bowed && fine <= FINE_JOINTS {
                inset += 1.0;
            } else {
                inset *= 2.0;
            }
        }
    }
    places.sort_by(f64::total_cmp);

    let mut index = run.first;
    for place in places {
        while index <= run.last && run.line.along(ring.get(index)) <= place {
            index += 1;
        }
        let (at, tangent) = run.path_at(place);
        nodes.push(Node {
            at,
            tangent: Some(tangent),
            curved: run.bend == Bend::Bowed,
            heading: tangent,
            cut: index + shift,
        });
    }
}

// ---- Whole paths

/// The path as a polygon through `points`, thinned to the tolerance: what
/// is left when the points are too few, or too close to one line, for
/// anything better.
fn polygon(points: &[Point], closed: bool, options: &FitOptions) -> Contour {
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    // For a closed path, also keep the point furthest from the first, so
    // that the two halves each have two ends.
    if closed {
        let far = (0..points.len())
            .max_by(|&a, &b| {
                points[0]
                    .distance(points[a])
                    .total_cmp(&points[0].distance(points[b]))
            })
            .expect("there are points");
        keep[far] = true;
    }
    // Douglas and Peucker's thinning: between two kept points, keep the
    // point furthest from the line between them if it is too far, and look
    // again either side of it.
    let mut pending: Vec<(usize, usize)> = Vec::new();
    let mut previous = 0;
    for (index, &kept) in keep.iter().enumerate().skip(1) {
        if kept {
            pending.push((previous, index));
            previous = index;
        }
    }
    while let Some((from, to)) = pending.pop() {
        let mut furthest = (0.0, from);
        for index in from + 1..to {
            let distance = distance_to_segment(points[index], points[from], points[to]);
            if distance > furthest.0 {
                furthest = (distance, index);
            }
        }
        if furthest.0 > options.tolerance / 2.0 {
            keep[furthest.1] = true;
            pending.push((from, furthest.1));
            pending.push((furthest.1, to));
        }
    }
    let mut kept = points
        .iter()
        .zip(&keep)
        .filter(|&(_, &keep)| keep)
        .map(|(&point, _)| point);
    let start = kept.next().expect("the first point is kept");
    let mut contour = Contour::new(start);
    for point in kept {
        contour = contour.line_to(point);
    }
    if closed {
        if contour.segments.len() < 2 {
            // Two points enclose nothing; keep every point there is.
            contour = Contour::new(points[0]);
            for &point in &points[1..] {
                contour = contour.line_to(point);
            }
        }
        contour = contour.close();
    }
    contour
}

/// Adds `pieces` to `contour`.
fn extend(mut contour: Contour, pieces: &[Piece]) -> Contour {
    for piece in pieces {
        contour.segments.push(piece.segment);
    }
    contour
}

fn open_path(points: &[Point], options: &FitOptions) -> Option<Contour> {
    let tolerance = options.tolerance;
    let runs = runs_of(points, options, false);
    let ring = Ring { points };
    let last_run = runs.last()?;

    // The path's own two ends, drawn onto the runs' lines.
    let (start, start_heading) = runs[0].path_at(runs[0].lo);
    let (end, end_heading) = last_run.path_at(last_run.hi);
    if runs.len() == 1 {
        return Some(Contour::new(start).line_to(end));
    }

    let joints: Vec<Joint> = runs
        .windows(2)
        .map(|pair| joint(points, &pair[0], &pair[1], options))
        .collect();

    let mut contour = Contour::new(start);
    let mut nodes = vec![Node {
        at: start,
        tangent: None,
        curved: false,
        heading: start_heading,
        cut: 0,
    }];
    for (index, run) in runs.iter().enumerate() {
        candidates(&ring, run, 0, tolerance, &mut nodes);
        // What ends this stretch: a corner after the run, or the path's end.
        let stop = match joints.get(index) {
            Some(joint) if joint.corner => Some((joint.at, run.last + 1)),
            Some(_) => None,
            None => Some((end, points.len())),
        };
        if let Some((at, cut)) = stop {
            nodes.push(Node {
                at,
                tangent: None,
                curved: false,
                heading: if index + 1 == runs.len() {
                    end_heading
                } else {
                    run.line.dir
                },
                cut,
            });
            contour = extend(contour, &stretch(&ring, &nodes, tolerance));
            nodes.clear();
            nodes.push(Node {
                at,
                tangent: None,
                curved: false,
                heading: runs
                    .get(index + 1)
                    .map_or(end_heading, |next| next.line.dir),
                // Past any blunted tip that was left out.
                cut: runs.get(index + 1).map_or(cut, |next| next.first),
            });
        }
    }
    Some(contour)
}

/// The pieces of one stretch of path between two corners or ends, given its
/// nodes. A stretch with no candidate joints is a single straight run.
fn stretch(ring: &Ring, nodes: &[Node], tolerance: f64) -> Vec<Piece> {
    if nodes.len() == 2 {
        return vec![Piece {
            segment: Segment::Line { to: nodes[1].at },
            error: 0.0,
            cubic: false,
            forced: false,
        }];
    }
    closest_pieces(ring, nodes, tolerance)
}

fn closed_path(points: &mut Vec<Point>, options: &FitOptions) -> Option<Contour> {
    let tolerance = options.tolerance;
    if points.len() < 6 {
        return None;
    }

    // Begin where the path turns most sharply, so that no straight edge is
    // cut in two by where the points happen to start.
    let first_cut = straight_runs(points, tolerance);
    if first_cut.len() < 2 {
        return None;
    }
    let lines: Vec<Option<Line>> = first_cut
        .iter()
        .map(|&(first, last)| {
            (last > first)
                .then(|| best_line(&points[first..=last]))
                .flatten()
        })
        .collect();
    let mut sharpest = (-1.0, 0);
    for index in 0..first_cut.len() {
        let before = lines[(index + first_cut.len() - 1) % first_cut.len()];
        if let (Some(before), Some(after)) = (before, lines[index]) {
            let angle = turn(before.dir, after.dir).abs();
            if angle > sharpest.0 {
                sharpest = (angle, first_cut[index].0);
            }
        }
    }
    points.rotate_left(sharpest.1);
    let points: &[Point] = points;
    let count = points.len();

    let runs = runs_of(points, options, true);
    if runs.len() < 2 {
        return None;
    }
    let ring = Ring { points };
    // joints[k] lies before run k: between it and the run before it.
    let joints: Vec<Joint> = (0..runs.len())
        .map(|index| {
            let before = &runs[(index + runs.len() - 1) % runs.len()];
            joint(points, before, &runs[index], options)
        })
        .collect();

    let Some(first_corner) = joints.iter().position(|joint| joint.corner) else {
        return Some(loop_path(&ring, &runs, tolerance));
    };

    // Go round from the first corner, a stretch at a time.
    let start = joints[first_corner].at;
    let corner_node = |at: Point, heading: Point, cut: usize| Node {
        at,
        tangent: None,
        curved: false,
        heading,
        cut,
    };
    let mut nodes = vec![corner_node(
        start,
        runs[first_corner].line.dir,
        runs[first_corner].first,
    )];
    let mut stretches = Vec::new();
    for step in 0..runs.len() {
        let index = (first_corner + step) % runs.len();
        // Runs met after going round the end of the points count on.
        let shift = if index < first_corner { count } else { 0 };
        let run = &runs[index];
        candidates(&ring, run, shift, tolerance, &mut nodes);
        let next = (index + 1) % runs.len();
        if joints[next].corner {
            let at = joints[next].at;
            let cut = run.last + 1 + shift;
            nodes.push(corner_node(at, run.line.dir, cut));
            stretches.push(Stretch {
                from: nodes[0],
                to: nodes[nodes.len() - 1],
                pieces: stretch(&ring, &nodes, tolerance),
                plain: Plain::Fitted,
            });
            nodes.clear();
            // The next stretch begins past any blunted tip that was left
            // out, which may be round the end of the points.
            let mut resume = runs[next].first + shift;
            if resume < cut {
                resume += count;
            }
            nodes.push(corner_node(at, runs[next].line.dir, resume));
        }
    }
    Some(uncrossed(&ring, stretches, tolerance))
}

/// How plainly a contour, or a stretch of one, is drawn: each is plainer
/// than the one before, and closer to its points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Plain {
    /// Fitted with lines and curves.
    Fitted,
    /// Straight lines that keep closer to the points than the tolerance.
    Thinned,
    /// A straight line from each point to the next.
    Every,
}

impl Plain {
    /// The next plainer way, or this one if there is none.
    pub(crate) fn plainer(self) -> Self {
        match self {
            Plain::Fitted => Plain::Thinned,
            Plain::Thinned | Plain::Every => Plain::Every,
        }
    }
}

/// The path between two corners: where it begins and ends, the pieces
/// fitted to it, and how plainly they are drawn.
struct Stretch {
    from: Node,
    to: Node,
    pieces: Vec<Piece>,
    plain: Plain,
}

/// Where segment `index` of `contour` begins and ends; the closing line of
/// a contour that does not end where it began is segment
/// `contour.segments.len()`.
fn segment_ends(contour: &Contour, index: usize) -> (Point, Point) {
    let begin = if index == 0 {
        contour.start
    } else {
        contour.segments[index - 1].end()
    };
    let end = contour
        .segments
        .get(index)
        .map_or(contour.start, Segment::end);
    (begin, end)
}

/// The closed contour the stretches make, beginning with the first, with
/// no part of it crossing another, as far as that can be had by drawing
/// stretches as straight lines through their points.
///
/// Every piece is held to the points it was fitted to, and the points do
/// not cross. But two pieces can each keep to their own points and still
/// cross each other where the shape is narrower than the tolerance; the
/// check of a curve at so many places can miss a small loop; and the lines
/// of two sides can cross inside the tip of a spike, so that the corner
/// put there lies behind the points that lead to it. So the contour is
/// checked as a whole, and mended a stretch at a time, as little as will
/// do:
///
/// 1. A stretch that takes part in a crossing is drawn as straight lines
///    through its points (see [`plain_stretch`]), first thinned, then, if it
///    still crosses, through every one of them. Lines through every point
///    of two stretches cannot cross each other, since the points do not;
///    only the lines that lead to a corner can.
/// 2. If two such stretches still cross, the trouble is a corner: of the
///    corners at the ends of the two, the one nearest where they cross. The
///    stretches either side of it are joined, and the lines run through the
///    points round the corner instead. Every other corner stays, and so do
///    the curves of every stretch that crosses nothing.
///
/// That goes on until nothing crosses, or one stretch is left that still
/// does, which is for [`simple`].
fn uncrossed(ring: &Ring, mut stretches: Vec<Stretch>, tolerance: f64) -> Contour {
    let count = ring.points.len();
    let flatness = crossing::flatness(tolerance);
    loop {
        // Which stretch each segment of the contour comes from.
        let mut contour = Contour::new(stretches[0].from.at);
        let mut owner = Vec::new();
        for (index, stretch) in stretches.iter().enumerate() {
            contour = extend(contour, &stretch.pieces);
            owner.extend(std::iter::repeat_n(index, stretch.pieces.len()));
        }
        let contour = contour.close();
        let total = stretches.len();
        // The closing line, if there is one, is the last stretch's.
        let of = |segment: usize| owner.get(segment).copied().unwrap_or(total - 1);
        let crossed = crossing::crossings(&contour, flatness);
        let Some(&(one, other)) = crossed.first() else {
            return contour;
        };
        let mut plainer: Vec<usize> = crossed
            .iter()
            .flat_map(|&(one, other)| [of(one), of(other)])
            .filter(|&index| stretches[index].plain != Plain::Every)
            .collect();
        if !plainer.is_empty() {
            plainer.sort_unstable();
            plainer.dedup();
            for index in plainer {
                stretches[index].plain = stretches[index].plain.plainer();
                stretches[index].pieces = plain_stretch(ring, &stretches[index], tolerance);
            }
            continue;
        }
        if total == 1 {
            return contour;
        }
        // The corner to give up: of those at the ends of the two stretches
        // (corner `k` ends stretch `k`), the nearest to both segments that
        // cross.
        let (first, second) = (of(one), of(other));
        let (a, b) = (segment_ends(&contour, one), segment_ends(&contour, other));
        let before = |index: usize| (index + total - 1) % total;
        let mut nearest = (f64::INFINITY, first);
        for corner in [before(first), first, before(second), second] {
            let at = stretches[corner].to.at;
            let away = distance_to_segment(at, a.0, a.1) + distance_to_segment(at, b.0, b.1);
            if away < nearest.0 {
                nearest = (away, corner);
            }
        }
        let index = nearest.1;
        let next = (index + 1) % total;
        let mut to = stretches[next].to;
        if next == 0 {
            to.cut += count;
        }
        stretches[index].to = to;
        stretches.remove(next);
        let index = if next == 0 { index - 1 } else { index };
        stretches[index].plain = Plain::Every;
        stretches[index].pieces = plain_stretch(ring, &stretches[index], tolerance);
    }
}

/// `stretch` as straight lines from its first corner through its points to
/// its last, as plainly as it says: thinned as [`polygon`] thins them, or
/// through every one.
///
/// A stretch's points can reach a little way round the corner at either
/// end: the runs of points either side of a corner each take in some of
/// its rounding, and which run a point falls in says little about which
/// side of the corner it is on. Lines through those points and then to
/// the corner would double back. So the points at the start that are not
/// yet past the first corner, along the side that leaves it, are left out,
/// and so are the points at the end that are already past the last corner,
/// along the side that arrives there.
fn plain_stretch(ring: &Ring, stretch: &Stretch, tolerance: f64) -> Vec<Piece> {
    let (a, b) = (&stretch.from, &stretch.to);
    let mut first = a.cut;
    while first < b.cut && (ring.get(first) - a.at).dot(a.heading) <= 0.0 {
        first += 1;
    }
    let mut last = b.cut;
    while last > first && (ring.get(last - 1) - b.at).dot(b.heading) >= 0.0 {
        last -= 1;
    }
    let mut points = vec![a.at];
    points.extend((first..last).map(|index| ring.get(index)));
    points.push(b.at);
    let tolerance = if stretch.plain == Plain::Every {
        0.0
    } else {
        tolerance
    };
    let line = polygon(&points, false, &FitOptions::new(tolerance));
    line.segments
        .into_iter()
        .map(|segment| Piece {
            segment,
            error: 0.0,
            cubic: false,
            forced: false,
        })
        .collect()
}

/// `contour`, fitted to the closed string `points`, if it does not cross
/// itself; otherwise the polygon through the points, thinned, or failing
/// that every one of them.
///
/// The points do not cross themselves: a traced outline follows the edge
/// of a shape, which does not. So this always ends in a contour that does
/// not cross itself, unless it was given points that do, when it gives the
/// contour back as it is: there is nothing better to be had.
fn simple(contour: Contour, points: &[Point], options: &FitOptions) -> Contour {
    let flatness = crossing::flatness(options.tolerance);
    if crossing::crossings(&contour, flatness).is_empty() {
        return contour;
    }
    let thinned = polygon(points, true, options);
    if crossing::crossings(&thinned, flatness).is_empty() {
        return thinned;
    }
    let every = polygon(
        points,
        true,
        &FitOptions {
            tolerance: 0.0,
            ..*options
        },
    );
    if crossing::crossings(&every, flatness).is_empty() {
        every
    } else {
        contour
    }
}

/// A closed path with no corners in it: smooth all the way round.
fn loop_path(ring: &Ring, runs: &[Run], tolerance: f64) -> Contour {
    let count = ring.points.len();
    let mut all = Vec::new();
    for run in runs {
        candidates(ring, run, 0, tolerance, &mut all);
    }
    if all.len() < 2 {
        // Runs too short to say where the path is: fall back on the points.
        return polygon(ring.points, true, &FitOptions::new(tolerance));
    }

    // Start at the middle of the longest run, where the path is surest.
    let longest = runs
        .iter()
        .max_by(|a, b| a.length().total_cmp(&b.length()))
        .expect("there are runs");
    let middle = (longest.lo + longest.hi) / 2.0;
    let (anchor, _) = longest.path_at(middle);
    let start = (0..all.len())
        .min_by(|&a, &b| {
            all[a]
                .at
                .distance(anchor)
                .total_cmp(&all[b].at.distance(anchor))
        })
        .expect("there are candidates");

    // The candidates from there all the way round and back to it.
    let mut nodes: Vec<Node> = Vec::with_capacity(all.len() + 1);
    nodes.extend_from_slice(&all[start..]);
    for node in &all[..start] {
        nodes.push(Node {
            cut: node.cut + count,
            ..*node
        });
    }
    nodes.push(Node {
        cut: all[start].cut + count,
        ..all[start]
    });
    let pieces = closest_pieces(ring, &nodes, tolerance);
    // The search has to begin somewhere, and where it begins it cuts. If
    // that cut a straight edge in two, make it one again.
    if let (
        [
            Piece {
                segment: Segment::Line { to: first },
                ..
            },
            middle @ ..,
        ],
        Some(Piece {
            segment: Segment::Line { .. },
            ..
        }),
    ) = (pieces.as_slice(), pieces.last())
        && let [middle @ .., _] = middle
        && middle.len() >= 2
    {
        let before = middle[middle.len() - 1].segment.end();
        let start = nodes[0].at;
        if unit(start - before).dot(unit(*first - start)) >= LINE_ALIGNED {
            let whole = Piece {
                segment: Segment::Line { to: *first },
                error: 0.0,
                cubic: false,
                forced: false,
            };
            return extend(extend(Contour::new(*first), middle), &[whole]).close();
        }
    }
    extend(Contour::new(nodes[0].at), &pieces).close()
}

/// The turn the path makes at each of its joints, in radians, for a contour
/// made of lines and cubics: how sharp each corner is. For a closed contour
/// the first entry is the joint at its start; for an open one the two ends
/// are left out.
pub fn joint_turns(contour: &Contour) -> Vec<(Point, f64)> {
    // The direction a segment leaves its start and arrives at its end.
    let mut directions: Vec<(Point, Point)> = Vec::with_capacity(contour.segments.len());
    let mut from = contour.start;
    for segment in &contour.segments {
        let (leave, arrive, to) = match *segment {
            Segment::Line { to } => (to - from, to - from, to),
            Segment::Cubic { ctrl1, ctrl2, to } => {
                // A control point on its end says nothing of the direction;
                // look to the next.
                let leave = [ctrl1, ctrl2, to]
                    .into_iter()
                    .map(|point| point - from)
                    .find(|v| v.length() > 1e-9)
                    .unwrap_or(Point::ZERO);
                let arrive = [ctrl2, ctrl1, from]
                    .into_iter()
                    .map(|point| to - point)
                    .find(|v| v.length() > 1e-9)
                    .unwrap_or(Point::ZERO);
                (leave, arrive, to)
            }
        };
        directions.push((unit_or(leave, Point::ZERO), unit_or(arrive, Point::ZERO)));
        from = to;
    }
    let mut turns = Vec::new();
    let count = directions.len();
    let ends: Vec<Point> = contour.segments.iter().map(Segment::end).collect();
    for index in 0..count {
        let previous = if index > 0 {
            index - 1
        } else if contour.closed {
            count - 1
        } else {
            continue;
        };
        let at = if index > 0 {
            ends[index - 1]
        } else {
            contour.start
        };
        turns.push((at, turn(directions[previous].1, directions[index].0)));
    }
    turns
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    /// The flatness the tests look for crossings with.
    const FLAT: f64 = 0.005;

    const SOFT: FitOptions = FitOptions {
        tolerance: 0.25,
        corner_radius: 1.0,
        on_edge: true,
    };

    /// Points about one unit apart along the closed polygon through
    /// `corners`.
    fn along_polygon(corners: &[Point]) -> Vec<Point> {
        let mut points = Vec::new();
        for (index, &from) in corners.iter().enumerate() {
            let to = corners[(index + 1) % corners.len()];
            let steps = from.distance(to).round().max(1.0) as usize;
            for step in 0..steps {
                points.push(from.lerp(to, step as f64 / steps as f64));
            }
        }
        points
    }

    /// Points about one unit apart round a circle.
    fn round_circle(centre: Point, radius: f64) -> Vec<Point> {
        let count = (std::f64::consts::TAU * radius).round() as usize;
        (0..count)
            .map(|index| {
                let angle = std::f64::consts::TAU * index as f64 / count as f64;
                pt(
                    centre.x + radius * libm::cos(angle),
                    centre.y + radius * libm::sin(angle),
                )
            })
            .collect()
    }

    /// The greatest distance of any of `points` from `contour`.
    fn worst_distance(points: &[Point], contour: &Contour) -> f64 {
        let mut outline = contour.flatten(0.005);
        if contour.closed {
            outline.push(outline[0]);
        }
        points
            .iter()
            .map(|&point| {
                outline
                    .windows(2)
                    .map(|edge| distance_to_segment(point, edge[0], edge[1]))
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(0.0, f64::max)
    }

    fn corners_of(contour: &Contour) -> Vec<Point> {
        joint_turns(contour)
            .into_iter()
            .filter(|(_, angle)| angle.abs() > 0.3)
            .map(|(at, _)| at)
            .collect()
    }

    fn lines_and_cubics(contour: &Contour) -> (usize, usize) {
        let cubics = contour
            .segments
            .iter()
            .filter(|segment| matches!(segment, Segment::Cubic { .. }))
            .count();
        (contour.segments.len() - cubics, cubics)
    }

    #[test]
    fn a_square_is_four_lines_and_four_exact_corners() {
        let square = [
            pt(10.0, 10.0),
            pt(90.0, 10.0),
            pt(90.0, 70.0),
            pt(10.0, 70.0),
        ];
        // Begin part of the way along a side: the start must not matter.
        let mut points = along_polygon(&square);
        points.rotate_left(17);
        let contour = fit_closed(&points, &SOFT).unwrap();
        assert!(contour.closed);
        assert_eq!(lines_and_cubics(&contour), (4, 0));
        let found = corners_of(&contour);
        assert_eq!(found.len(), 4);
        for corner in square {
            let nearest = found
                .iter()
                .map(|found| found.distance(corner))
                .fold(f64::INFINITY, f64::min);
            assert!(nearest < 1e-6, "{corner:?} is {nearest} away");
        }
        assert!(contour.signed_area() > 0.0, "the direction is kept");
    }

    #[test]
    fn a_circle_is_a_few_smooth_curves() {
        let centre = pt(100.0, 100.0);
        let points = round_circle(centre, 90.0);
        let contour = fit_closed(&points, &SOFT).unwrap();
        let (lines, cubics) = lines_and_cubics(&contour);
        assert_eq!(lines, 0);
        assert!((3..=4).contains(&cubics), "{cubics} curves");
        assert!(corners_of(&contour).is_empty());
        assert!(worst_distance(&points, &contour) <= SOFT.tolerance);
        // No kink at any joint: the direction carries through.
        for (at, angle) in joint_turns(&contour) {
            assert!(angle.abs() < 0.02, "a kink of {angle} at {at:?}");
        }
        let area = std::f64::consts::PI * 90.0 * 90.0;
        assert!((contour.signed_area() - area).abs() < area * 2e-3);
    }

    #[test]
    fn a_star_keeps_its_ten_corners() {
        let centre = pt(128.0, 128.0);
        let corners: Vec<Point> = (0..10)
            .map(|index| {
                let radius = if index % 2 == 0 { 110.0 } else { 46.0 };
                let angle =
                    std::f64::consts::TAU * index as f64 / 10.0 - std::f64::consts::FRAC_PI_2;
                pt(
                    centre.x + radius * libm::cos(angle),
                    centre.y + radius * libm::sin(angle),
                )
            })
            .collect();
        let contour = fit_closed(&along_polygon(&corners), &SOFT).unwrap();
        assert_eq!(lines_and_cubics(&contour), (10, 0));
        let found = corners_of(&contour);
        for corner in &corners {
            let nearest = found
                .iter()
                .map(|found| found.distance(*corner))
                .fold(f64::INFINITY, f64::min);
            assert!(nearest < 0.05, "{corner:?} is {nearest} away");
        }
    }

    /// Points along a rectangle with rounded corners, from its true shape.
    fn rounded_rectangle(width: f64, height: f64, radius: f64) -> Vec<Point> {
        let mut points = Vec::new();
        let arc = |points: &mut Vec<Point>, cx: f64, cy: f64, from: f64| {
            let steps = (std::f64::consts::FRAC_PI_2 * radius).round() as usize;
            for step in 0..steps {
                let angle = from + std::f64::consts::FRAC_PI_2 * step as f64 / steps as f64;
                points.push(pt(
                    cx + radius * libm::cos(angle),
                    cy + radius * libm::sin(angle),
                ));
            }
        };
        let line = |points: &mut Vec<Point>, from: Point, to: Point| {
            let steps = from.distance(to).round() as usize;
            for step in 0..steps {
                points.push(from.lerp(to, step as f64 / steps as f64));
            }
        };
        let (r, w, h) = (radius, width, height);
        line(&mut points, pt(r, 0.0), pt(w - r, 0.0));
        arc(&mut points, w - r, r, -std::f64::consts::FRAC_PI_2);
        line(&mut points, pt(w, r), pt(w, h - r));
        arc(&mut points, w - r, h - r, 0.0);
        line(&mut points, pt(w - r, h), pt(r, h));
        arc(&mut points, r, h - r, std::f64::consts::FRAC_PI_2);
        line(&mut points, pt(0.0, h - r), pt(0.0, r));
        arc(&mut points, r, r, std::f64::consts::PI);
        points
    }

    #[test]
    fn a_rounded_rectangle_is_four_lines_and_four_curves() {
        let points = rounded_rectangle(180.0, 120.0, 30.0);
        let contour = fit_closed(&points, &SOFT).unwrap();
        assert_eq!(lines_and_cubics(&contour), (4, 4), "{contour:?}");
        assert!(corners_of(&contour).is_empty(), "the corners are round");
        assert!(
            worst_distance(&points, &contour) <= SOFT.tolerance,
            "{} {contour:?}",
            worst_distance(&points, &contour)
        );
        for (at, angle) in joint_turns(&contour) {
            assert!(angle.abs() < 0.06, "a kink of {angle} at {at:?}");
        }
    }

    #[test]
    fn an_open_path_runs_from_its_first_point_to_its_last() {
        // An L: along, then up, with a sharp corner.
        let mut points: Vec<Point> = (0..=40).map(|x| pt(f64::from(x), 0.0)).collect();
        points.extend((1..=30).map(|y| pt(40.0, f64::from(y))));
        let contour = fit_open(&points, &SOFT).unwrap();
        assert!(!contour.closed);
        assert_eq!(lines_and_cubics(&contour), (2, 0));
        assert!(contour.start.distance(pt(0.0, 0.0)) < 1e-9);
        assert!(contour.end().distance(pt(40.0, 30.0)) < 1e-9);
        assert!(contour.segments[0].end().distance(pt(40.0, 0.0)) < 1e-9);

        // A straight line is one line.
        let straight: Vec<Point> = (0..=25)
            .map(|i| pt(f64::from(i), 0.5 * f64::from(i)))
            .collect();
        let contour = fit_open(&straight, &SOFT).unwrap();
        assert_eq!(lines_and_cubics(&contour), (1, 0));
    }

    #[test]
    fn an_open_arc_is_one_curve() {
        // A quarter circle of radius 50.
        let points: Vec<Point> = (0..=78)
            .map(|index| {
                let angle = f64::from(index) / 50.0;
                pt(50.0 * libm::cos(angle), 50.0 * libm::sin(angle))
            })
            .collect();
        let contour = fit_open(&points, &SOFT).unwrap();
        assert_eq!(lines_and_cubics(&contour), (0, 1), "{contour:?}");
        assert!(worst_distance(&points, &contour) <= SOFT.tolerance);
    }

    #[test]
    fn too_few_points_are_refused_or_kept_as_they_are() {
        assert!(fit_closed(&[pt(0.0, 0.0), pt(1.0, 0.0)], &SOFT).is_none());
        assert!(fit_open(&[pt(0.0, 0.0)], &SOFT).is_none());
        assert!(fit_open(&[pt(0.0, 0.0), pt(0.0, 0.0)], &SOFT).is_none());
        // A triangle of three points is a triangle.
        let triangle = [pt(0.0, 0.0), pt(4.0, 0.0), pt(0.0, 3.0)];
        let contour = fit_closed(&triangle, &SOFT).unwrap();
        assert!(contour.closed);
        assert_eq!(contour.segments.len(), 2);
        assert_eq!(contour.signed_area(), 6.0);
        // Two points are a line.
        let contour = fit_open(&[pt(0.0, 0.0), pt(5.0, 5.0)], &SOFT).unwrap();
        assert_eq!(contour.segments.len(), 1);
        // Points that are not numbers are left out.
        let broken = [pt(0.0, 0.0), pt(f64::NAN, 1.0), pt(4.0, 0.0), pt(0.0, 3.0)];
        assert_eq!(fit_closed(&broken, &SOFT).unwrap().signed_area(), 6.0);
    }

    #[test]
    fn options_that_make_no_sense_are_put_right() {
        let square = along_polygon(&[pt(0.0, 0.0), pt(40.0, 0.0), pt(40.0, 40.0), pt(0.0, 40.0)]);
        for tolerance in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let options = FitOptions {
                tolerance,
                corner_radius: f64::NAN,
                on_edge: true,
            };
            let contour = fit_closed(&square, &options).unwrap();
            assert_eq!(contour.segments.len(), 4, "tolerance {tolerance}");
        }
    }

    #[test]
    fn one_cubic_fits_a_quarter_circle_closely() {
        let data: Vec<Point> = (1..20)
            .map(|index| {
                let angle = std::f64::consts::FRAC_PI_2 * f64::from(index) / 20.0;
                pt(libm::cos(angle), libm::sin(angle))
            })
            .collect();
        let (cubic, error) = fit_cubic(
            &data,
            pt(1.0, 0.0),
            Some(pt(0.0, 1.0)),
            pt(0.0, 1.0),
            Some(pt(-1.0, 0.0)),
            1e-3,
            true,
        );
        assert!(error < 1e-3, "{error}");
        // The control points lie where the well-known constant puts them.
        assert!((cubic[1].y - 0.5523).abs() < 6e-3, "{:?}", cubic[1]);
        assert!((cubic[2].x - 0.5523).abs() < 6e-3, "{:?}", cubic[2]);
        // And with its ends free, the fit finds the same curve.
        let (free, error) = fit_cubic(&data, pt(1.0, 0.0), None, pt(0.0, 1.0), None, 1e-3, true);
        assert!(error < 2.5e-3, "{error}");
        assert!(free[1].distance(cubic[1]) < 0.03 && free[2].distance(cubic[2]) < 0.03);
    }

    /// A node with no direction of its own, as a corner is, heading the
    /// way given.
    fn corner(at: Point, heading: Point, cut: usize) -> Node {
        Node {
            at,
            tangent: None,
            heading,
            cut,
            curved: false,
        }
    }

    #[test]
    fn a_curve_must_keep_to_its_points_both_ways() {
        // Points along a straight line from (0, 0) to (10, 0), between two
        // corners.
        let points: Vec<Point> = (0..=10).map(|x| pt(f64::from(x), 0.0)).collect();
        let ring = Ring { points: &points };
        let right = pt(1.0, 0.0);
        let (a, b) = (
            corner(pt(0.0, 0.0), right, 1),
            corner(pt(10.0, 0.0), right, 10),
        );
        // A curve that follows them is accepted.
        let follows = [pt(0.0, 0.0), pt(3.0, 0.1), pt(7.0, 0.1), pt(10.0, 0.0)];
        assert!(well_behaved(&ring, &a, &b, &follows, 0.25));
        // One that swings out in a loop between them is not, though each
        // point is near some part of it: the loop passes over them all.
        let looped = [pt(0.0, 0.0), pt(16.0, 6.0), pt(-6.0, 6.0), pt(10.0, 0.0)];
        assert!(!well_behaved(&ring, &a, &b, &looped, 0.25));
        // Nor is one that reaches its corner from beyond it, a hook too
        // small to stray from the points.
        let hooked = [pt(0.0, 0.0), pt(6.0, 0.0), pt(10.1, -0.1), pt(10.0, 0.0)];
        assert!(!well_behaved(&ring, &a, &b, &hooked, 0.25));
        // Or one that leaves its corner across the side it belongs to.
        let across = [pt(0.0, 0.0), pt(0.1, 0.2), pt(7.0, 0.0), pt(10.0, 0.0)];
        assert!(!well_behaved(&ring, &a, &b, &across, 0.25));
    }

    #[test]
    fn a_path_that_would_cross_itself_is_drawn_through_its_points() {
        // A square of points, and a contour fitted to it that crosses
        // itself: the last two corners swapped over.
        let points = along_polygon(&[pt(0.0, 0.0), pt(20.0, 0.0), pt(20.0, 20.0), pt(0.0, 20.0)]);
        let bow = Contour::new(pt(0.0, 0.0))
            .line_to(pt(20.0, 0.0))
            .line_to(pt(0.0, 20.0))
            .line_to(pt(20.0, 20.0))
            .close();
        assert!(!crossing::crossings(&bow, FLAT).is_empty());
        let mended = simple(bow, &points, &SOFT);
        assert!(crossing::crossings(&mended, FLAT).is_empty());
        assert!((mended.signed_area() - 400.0).abs() < 1e-9, "{mended:?}");
        // One that does not cross is left as it is.
        let square = fit_closed(&points, &SOFT).unwrap();
        assert_eq!(simple(square.clone(), &points, &SOFT), square);
        // Drawn plainly, the square is its four sides, or every point.
        let plain = plain_closed(&points, &SOFT, false).unwrap();
        assert_eq!(lines_and_cubics(&plain), (4, 0));
        assert!((plain.signed_area() - 400.0).abs() < 1e-9);
        let every = plain_closed(&points, &SOFT, true).unwrap();
        assert!((every.signed_area() - 400.0).abs() < 1e-9);
        assert!(plain_closed(&points[..2], &SOFT, true).is_none());
    }

    #[test]
    fn a_crossing_gives_up_the_corner_nearest_it_and_no_other() {
        // A square of points 20 across, with stretches between corners at
        // its own corners but for the fourth, put at (24, 10), beyond the
        // side opposite. The line from it to the left side crosses the
        // right side, two stretches away.
        let points = along_polygon(&[pt(0.0, 0.0), pt(20.0, 0.0), pt(20.0, 20.0), pt(0.0, 20.0)]);
        let ring = Ring { points: &points };
        let (right, down, left, up) = (pt(1.0, 0.0), pt(0.0, 1.0), pt(-1.0, 0.0), pt(0.0, -1.0));
        let astray = pt(24.0, 10.0);
        let ends = [
            (
                corner(pt(0.0, 0.0), right, 0),
                corner(pt(20.0, 0.0), right, 20),
            ),
            (
                corner(pt(20.0, 0.0), down, 20),
                corner(pt(20.0, 20.0), down, 40),
            ),
            (corner(pt(20.0, 20.0), left, 40), corner(astray, left, 60)),
            (corner(astray, up, 60), corner(pt(0.0, 0.0), up, 80)),
        ];
        let stretches: Vec<Stretch> = ends
            .into_iter()
            .map(|(from, to)| {
                let mut stretch = Stretch {
                    from,
                    to,
                    pieces: Vec::new(),
                    plain: Plain::Every,
                };
                stretch.pieces = plain_stretch(&ring, &stretch, 0.25);
                stretch
            })
            .collect();
        let mended = uncrossed(&ring, stretches, 0.25);
        assert!(crossing::crossings(&mended, FLAT).is_empty(), "{mended:?}");
        // The corner astray is given up, and the other three are kept.
        let found = corners_of(&mended);
        for kept in [pt(0.0, 0.0), pt(20.0, 0.0), pt(20.0, 20.0)] {
            assert!(
                found.iter().any(|at| at.distance(kept) < 1e-9),
                "{kept:?} was lost: {found:?}"
            );
        }
        assert!(found.iter().all(|at| at.distance(astray) > 1.0));
    }

    #[test]
    fn thin_bars_and_sharp_spikes_never_cross_themselves() {
        // A bar a pixel and a half wide, and a spike ten degrees across,
        // each turned off the axes, at every tolerance a person can reach:
        // where the old fitting left hooks and loops.
        let turn_by = |points: &[Point], degrees: f64| {
            let (sin, cos) = (
                libm::sin(degrees.to_radians()),
                libm::cos(degrees.to_radians()),
            );
            points
                .iter()
                .map(|p| pt(50.0 + p.x * cos - p.y * sin, 50.0 + p.x * sin + p.y * cos))
                .collect::<Vec<_>>()
        };
        let bar = along_polygon(&[pt(-30.0, 0.0), pt(30.0, 0.0), pt(30.0, 1.5), pt(-30.0, 1.5)]);
        let spike = along_polygon(&[pt(-30.0, -6.0), pt(40.0, 0.0), pt(-30.0, 6.0)]);
        for shape in [&bar, &spike] {
            for degrees in [0.0, 7.0, 33.0] {
                let points = turn_by(shape, degrees);
                for tolerance in [0.1, 0.25, 0.65, 1.0, 1.5] {
                    let options = FitOptions::new(tolerance);
                    let contour = fit_closed(&points, &options).unwrap();
                    assert!(
                        crossing::crossings(&contour, crossing::flatness(tolerance)).is_empty(),
                        "{degrees} degrees, tolerance {tolerance}: {contour:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn straight_runs_are_as_long_as_they_can_be() {
        let points = along_polygon(&[pt(0.0, 0.0), pt(50.0, 0.0), pt(50.0, 30.0)]);
        // 0..=50 along the first side, then down the second; the third side
        // closes the triangle.
        let runs = straight_runs(&points[..80], 0.25);
        assert_eq!(runs, [(0, 50), (51, 79)]);
        assert_eq!(longest_run(&points, 0, 0.25), 50);
        assert!(is_straight(&points[..51], 0.01));
        assert!(!is_straight(&points[..53], 0.25));
    }
}
