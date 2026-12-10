//! Text on an arc, and around a circle.
//!
//! # The picture
//!
//! There is a circle. Text can lie over its top, where it reads clockwise
//! with the heads of the letters pointing away from the centre, or under its
//! bottom, where it reads the other way round with the heads pointing in, so
//! that both are upright to someone looking at the piece
//! ([`Side`]). Either the baseline lies on the circle, or the middle of the
//! capitals does, or their tops do ([`On`]); with the middle on the circle,
//! text at the top and text at the bottom share one ring, which is how a
//! round badge is lettered ([`Circle`]).
//!
//! Angles are in degrees, clockwise from the top of the circle as the piece
//! is looked at: 0 is twelve o'clock, 90 is three o'clock, 180 is six.
//!
//! # Two ways of following the curve
//!
//! - [`Curve::Upright`]: each letter keeps its shape and is turned to stand
//!   on the curve where its middle falls. This is how type is set on a
//!   curve, and it is right for separate letters.
//! - [`Curve::Bent`]: the whole line is bent round the circle, letters and
//!   all, so that what joined on the straight still joins. A joined-up
//!   script set the first way comes apart at every join, because each
//!   letter is turned by a different angle; set this way it flows.
//! - [`Curve::Auto`], the default, looks at the letters: if they touch one
//!   another as set on the straight, the line is bent; if not, the letters
//!   stay upright.
//!
//! Distances along the text are measured on the baseline in both: a line
//! that is 60 mm long on the straight takes 60 mm of the baseline's circle.
//!
//! # The mathematics
//!
//! Bending is the map from the straight line to the circle: a point `x`
//! along the baseline and `y` below it goes to the angle `x / r` round a
//! circle of radius `r` and to the distance `r - y` from the centre (for
//! text over the top; under the bottom both signs turn). A Bézier curve
//! pushed through that map is no longer a Bézier curve, so each segment is
//! replaced by the cubic that agrees with the true image in position and in
//! direction at both ends, and is halved until it stays within
//! [`BEND_TOLERANCE_MM`] of the true image; lines and curves are treated
//! alike. An upright letter is the same map made straight at the letter's
//! middle, which is a rotation, and is exact.

use std::f64::consts::PI;

use ember_core::error::{Error, Problems, Result};
use ember_core::units::Mm;
use ember_core::vector::{Contour, Path, Point, Segment};

use crate::font::{Font, Metrics, Reader};
use crate::ink;
use crate::lettering::{Lettering, TextSize, nothing_to_engrave};
use crate::shape::{Line, Outlines, Replaced, Spacing, WHAT, shape_with};

/// Which part of the circle text lies on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Side {
    /// Over the top: the text reads clockwise, and the letters' heads point
    /// away from the centre.
    #[default]
    Top,
    /// Under the bottom: the text reads anticlockwise, and the letters'
    /// heads point towards the centre, so that it is upright at the bottom
    /// of the circle.
    Bottom,
}

/// Which line of the text lies on the circle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum On {
    /// The baseline: the letters stand on the circle.
    #[default]
    Baseline,
    /// Half-way up the capitals: the text is centred on the circle.
    Middle,
    /// The tops of the capitals: the letters hang from the circle.
    CapLine,
}

impl On {
    /// How many capital heights the baseline is from the circle.
    fn cap_heights(self) -> f64 {
        match self {
            On::Baseline => 0.0,
            On::Middle => 0.5,
            On::CapLine => 1.0,
        }
    }
}

/// How the letters follow the curve. See the module's introduction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Curve {
    /// Bent if the letters touch one another, upright if they do not.
    #[default]
    Auto,
    /// Each letter keeps its shape and is turned to stand on the curve.
    Upright,
    /// The whole line is bent round the circle.
    Bent,
}

/// How far a bent outline may stray from the true bent shape, in
/// millimetres: the precision an SVG file keeps.
pub const BEND_TOLERANCE_MM: f64 = 1e-4;

/// Text on an arc, to be set.
#[derive(Debug, Clone, PartialEq)]
pub struct Arc {
    /// The text: one line.
    pub text: String,
    /// The radius of the circle.
    pub radius: Mm,
    /// Whether the text lies over the top of the circle or under its
    /// bottom.
    pub side: Side,
    /// Which line of the text lies on the circle.
    pub on: On,
    /// Where the middle of the text falls, in degrees clockwise from the
    /// top of the circle. `None` is the middle of its side: 0 for the top,
    /// 180 for the bottom.
    pub at_deg: Option<f64>,
    /// How the letters follow the curve.
    pub curve: Curve,
    /// The spacing of letters and words.
    pub spacing: Spacing,
    /// The size of the letters, if one is asked for.
    pub size: Option<TextSize>,
    /// The text may take up no more of the circle than this, in degrees,
    /// measured along the baseline. With no size, the text is made as
    /// large as this allows; with a size, it is made smaller only if it
    /// would take more.
    pub max_span_deg: Option<f64>,
}

impl Arc {
    /// `text` over the top of a circle of `radius`, standing on it, in
    /// letters of `size`.
    pub fn new(text: &str, radius: Mm, size: TextSize) -> Arc {
        Arc {
            text: text.to_owned(),
            radius,
            side: Side::Top,
            on: On::Baseline,
            at_deg: None,
            curve: Curve::Auto,
            spacing: Spacing::default(),
            size: Some(size),
            max_span_deg: None,
        }
    }

    /// Sets the text in `font`. The lettering's origin is the centre of the
    /// circle.
    ///
    /// Fails with [`Error::Invalid`], listing every problem, for numbers
    /// that are not sensible, text the font cannot set, text with nothing
    /// visible in it, text too long to fit round the circle, and a circle
    /// too small for letters of the size asked for.
    pub fn set(&self, font: &Font) -> Result<Lettering> {
        let mut problems = Problems::new();
        self.collect(&mut problems);
        problems.finish(WHAT)?;

        let reader = font.reader();
        let metrics = font.metrics();
        let line = shape_with(&reader, font, &self.text, &self.spacing)?;
        let scale = self.scale(&metrics, &line);
        let set = self.place(&reader, &metrics, &line, scale)?;
        Ok(Lettering {
            paths: set.paths,
            font: font.label(),
            em_mm: scale * metrics.units_per_em,
            cap_height_mm: scale * metrics.cap_height,
            replaced: line.replaced,
        })
    }

    fn collect(&self, problems: &mut Problems) {
        problems.require_positive("radius_mm", self.radius.get());
        problems.scope("spacing", |p| self.spacing.collect(p));
        if let Some(size) = self.size {
            match size {
                TextSize::CapHeight(height) => {
                    problems.require_positive("cap_height_mm", height.get());
                }
                TextSize::Em(em) => problems.require_positive("em_mm", em.get()),
            }
        }
        if let Some(span) = self.max_span_deg {
            problems.require(
                span.is_finite() && span > 0.0 && span <= 360.0,
                "max_span_deg",
                format!("must be more than 0 and at most 360 degrees, not {span}"),
            );
        }
        if let Some(at) = self.at_deg {
            problems.require(at.is_finite(), "at_deg", "must be a number of degrees");
        }
        problems.require(
            self.size.is_some() || self.max_span_deg.is_some(),
            "",
            "give a size for the letters, or how much of the circle they may take",
        );
    }

    /// The millimetres to a font unit: the size asked for, unless the text
    /// would then take more of the circle than it may.
    fn scale(&self, metrics: &Metrics, line: &Line) -> f64 {
        let by_size = self
            .size
            .map(|size| size.em_mm(metrics) / metrics.units_per_em);
        let by_span = self.max_span_deg.and_then(|span| {
            // The line is `advance * scale` long and its baseline circle
            // has the radius `radius -/+ lift * scale`; the span is the one
            // divided by the other. Solved for the scale.
            let span = span.to_radians();
            let lift = self.on.cap_heights() * metrics.cap_height;
            let lift = match self.side {
                Side::Top => lift,
                Side::Bottom => -lift,
            };
            let divisor = line.advance + span * lift;
            (divisor > 0.0).then(|| span * self.radius.get() / divisor)
        });
        [by_size, by_span]
            .into_iter()
            .flatten()
            .fold(f64::INFINITY, f64::min)
    }

    /// The outlines of `line` at `scale`, on the circle.
    fn place(
        &self,
        reader: &Reader<'_>,
        metrics: &Metrics,
        line: &Line,
        scale: f64,
    ) -> Result<Set> {
        // A text of spaces alone has length and no ink; a text with no
        // length has nothing at all.
        if !scale.is_finite() {
            return Err(nothing_to_engrave());
        }
        let turn = match self.side {
            Side::Top => 1.0,
            Side::Bottom => -1.0,
        };
        let radius = self.radius.get() - turn * self.on.cap_heights() * metrics.cap_height * scale;
        let length = line.advance * scale;

        let mut outlines = Outlines::new(reader);
        // How far the ink reaches towards the centre: below the baseline
        // for text over the top, above it for text under the bottom.
        let mut inward: f64 = 0.0;
        for glyph in &line.glyphs {
            for contour in outlines.of(glyph.id) {
                let bounds = contour.bounds();
                inward = inward.max(match self.side {
                    Side::Top => bounds.max.y,
                    Side::Bottom => -bounds.min.y,
                });
            }
        }
        if radius <= inward * scale {
            return Err(Error::invalid(
                WHAT,
                "radius_mm",
                format!(
                    "a circle of radius {} mm is too small for letters {} mm tall: they would \
                     reach its centre",
                    tidy(self.radius.get()),
                    tidy(metrics.cap_height * scale)
                ),
            ));
        }
        let span = length / radius;
        if span > 2.0 * PI * (1.0 + 1e-12) {
            return Err(Error::invalid(
                WHAT,
                "",
                format!(
                    "the text is {} mm long, and the circle it lies on is {} mm round: make the \
                     letters smaller, the circle larger, or give the most of the circle the text \
                     may take",
                    tidy(length),
                    tidy(2.0 * PI * radius)
                ),
            ));
        }
        let middle = self.at_deg.unwrap_or(match self.side {
            Side::Top => 0.0,
            Side::Bottom => 180.0,
        });
        let polar = Polar {
            radius,
            start: middle.to_radians() - turn * span / 2.0,
            turn,
        };
        let bent = match self.curve {
            Curve::Bent => true,
            Curve::Upright => false,
            Curve::Auto => ink::is_joined(&mut outlines, line, metrics.units_per_em),
        };

        let mut paths = Vec::new();
        for glyph in &line.glyphs {
            let contours = outlines.of(glyph.id);
            if contours.is_empty() {
                continue;
            }
            let path = if bent {
                let at = Point::new(glyph.x, 0.0);
                Path::new(
                    contours
                        .iter()
                        .map(|contour| {
                            polar.bend(&contour.map_points(|point| (point + at) * scale))
                        })
                        .collect(),
                )
            } else {
                // Turned about the point of the baseline under the middle
                // of the glyph's own width.
                let middle = Point::new((glyph.x + glyph.advance / 2.0) * scale, 0.0);
                let foot = polar.map(middle);
                let half = Point::new(glyph.advance / 2.0, 0.0);
                Path::new(
                    contours
                        .iter()
                        .map(|contour| {
                            contour.map_points(|point| {
                                foot + polar.carry(middle, (point - half) * scale)
                            })
                        })
                        .collect(),
                )
            };
            paths.push(path);
        }
        if paths.is_empty() {
            return Err(nothing_to_engrave());
        }
        Ok(Set { paths, span })
    }
}

/// A line placed on its circle.
struct Set {
    paths: Vec<Path>,
    /// How much of the circle the line takes, in radians.
    span: f64,
}

/// A length in millimetres as it is said in a message: to a hundredth.
fn tidy(mm: f64) -> f64 {
    (mm * 100.0).round() / 100.0
}

/// The map from the straight line to the circle. A point `x` along the
/// baseline from the start of the line and `y` below it goes to the angle
/// `start + turn * x / radius`, clockwise from the top, and to the distance
/// `radius - turn * y` from the centre, which is the origin.
struct Polar {
    /// The radius of the circle the baseline lies on.
    radius: f64,
    /// The angle at which the line starts, in radians.
    start: f64,
    /// 1 for text over the top, which runs clockwise; -1 for text under
    /// the bottom.
    turn: f64,
}

impl Polar {
    fn angle(&self, point: Point) -> (f64, f64) {
        libm::sincos(self.start + self.turn * point.x / self.radius)
    }

    /// Where `point` of the straight line goes.
    fn map(&self, point: Point) -> Point {
        let (sin, cos) = self.angle(point);
        let distance = self.radius - self.turn * point.y;
        Point::new(distance * sin, -distance * cos)
    }

    /// Where a small step `step` from `point` goes: the map's derivative at
    /// `point`, applied to `step`. At a point of the baseline this is a
    /// rotation.
    fn carry(&self, point: Point, step: Point) -> Point {
        let (sin, cos) = self.angle(point);
        let distance = self.radius - self.turn * point.y;
        let along = Point::new(cos, sin) * (self.turn * distance / self.radius);
        let across = Point::new(sin, -cos) * -self.turn;
        along * step.x + across * step.y
    }

    /// `contour`, which is in millimetres on the straight line, bent round
    /// the circle.
    fn bend(&self, contour: &Contour) -> Contour {
        let mut bent = Contour::new(self.map(contour.start));
        let mut from = contour.start;
        let segments = contour.segments.iter().copied();
        // A closed contour that does not return to its start is closed by a
        // straight line, and that line bends like any other.
        let closing = (contour.closed && contour.end() != contour.start)
            .then_some(Segment::Line { to: contour.start });
        for segment in segments.chain(closing) {
            let to = segment.end();
            let controls = match segment {
                Segment::Line { .. } => {
                    [from, from.lerp(to, 1.0 / 3.0), from.lerp(to, 2.0 / 3.0), to]
                }
                Segment::Cubic { ctrl1, ctrl2, .. } => [from, ctrl1, ctrl2, to],
            };
            // A line that runs straight towards or away from the centre
            // stays a line.
            if matches!(segment, Segment::Line { .. }) && from.x == to.x {
                bent = bent.line_to(self.map(to));
            } else {
                bent = self.bend_cubic(bent, controls, 0);
            }
            from = to;
        }
        bent.closed = contour.closed;
        bent
    }

    /// Adds the image of the cubic `controls` to `bent`, as one cubic if
    /// that is close enough and as two halves if not.
    fn bend_cubic(&self, bent: Contour, controls: [Point; 4], depth: u32) -> Contour {
        /// Halving this many times cuts a segment into over a thousand
        /// pieces; no outline needs more.
        const MAX_DEPTH: u32 = 10;
        let [p0, p1, p2, p3] = controls;
        let (q0, q3) = (self.map(p0), self.map(p3));
        // The cubic that leaves and arrives as the true image does.
        let q1 = q0 + self.carry(p0, p1 - p0);
        let q2 = q3 - self.carry(p3, p3 - p2);
        let close_enough = depth >= MAX_DEPTH
            || [0.25, 0.5, 0.75].into_iter().all(|t| {
                let truth = self.map(cubic_at(p0, p1, p2, p3, t));
                truth.distance(cubic_at(q0, q1, q2, q3, t)) <= BEND_TOLERANCE_MM
            });
        if close_enough {
            return bent.cubic_to(q1, q2, q3);
        }
        let (first, second) = halve(controls);
        let bent = self.bend_cubic(bent, first, depth + 1);
        self.bend_cubic(bent, second, depth + 1)
    }
}

/// The point at parameter `t` of the cubic Bézier `p0 p1 p2 p3`.
fn cubic_at(p0: Point, p1: Point, p2: Point, p3: Point, t: f64) -> Point {
    let u = 1.0 - t;
    p0 * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + p3 * (t * t * t)
}

/// The two halves of a cubic Bézier, by de Casteljau's construction.
fn halve([p0, p1, p2, p3]: [Point; 4]) -> ([Point; 4], [Point; 4]) {
    let mid = |a: Point, b: Point| a.lerp(b, 0.5);
    let (a, b, c) = (mid(p0, p1), mid(p1, p2), mid(p2, p3));
    let (d, e) = (mid(a, b), mid(b, c));
    let middle = mid(d, e);
    ([p0, a, d, middle], [middle, e, c, p3])
}

/// Text round a circle: a line over the top, a line under the bottom, or
/// both, in letters of one size. With [`On::Middle`], which is what
/// [`Circle::new`] gives, the two share one ring.
#[derive(Debug, Clone, PartialEq)]
pub struct Circle {
    /// The diameter of the circle.
    pub diameter: Mm,
    /// The text over the top, if any.
    pub top: Option<String>,
    /// The text under the bottom, if any.
    pub bottom: Option<String>,
    /// Which line of the text lies on the circle.
    pub on: On,
    /// The whole design turned clockwise by this many degrees.
    pub turn_deg: f64,
    /// How the letters follow the curve.
    pub curve: Curve,
    /// The spacing of letters and words.
    pub spacing: Spacing,
    /// The size of the letters, if one is asked for. Both texts have it.
    pub size: Option<TextSize>,
    /// Neither text may take more of the circle than this, in degrees.
    /// With no size, the letters are as large as lets both texts fit.
    pub max_span_deg: Option<f64>,
    /// The least clear space to leave between the two texts at each side,
    /// in degrees.
    pub gap_deg: f64,
}

/// The gap [`Circle::new`] leaves between the two texts at each side, in
/// degrees.
pub const DEFAULT_GAP_DEG: f64 = 10.0;

impl Circle {
    /// Text centred on a circle of `diameter`: `top` over the top, in
    /// letters of `size`. Set `bottom` for a second text under the bottom.
    pub fn new(top: &str, diameter: Mm, size: TextSize) -> Circle {
        Circle {
            diameter,
            top: Some(top.to_owned()),
            bottom: None,
            on: On::Middle,
            turn_deg: 0.0,
            curve: Curve::Auto,
            spacing: Spacing::default(),
            size: Some(size),
            max_span_deg: None,
            gap_deg: DEFAULT_GAP_DEG,
        }
    }

    fn arc(&self, text: &str, side: Side) -> Arc {
        Arc {
            text: text.to_owned(),
            radius: self.diameter / 2.0,
            side,
            on: self.on,
            at_deg: Some(
                self.turn_deg
                    + match side {
                        Side::Top => 0.0,
                        Side::Bottom => 180.0,
                    },
            ),
            curve: self.curve,
            spacing: self.spacing,
            size: self.size,
            max_span_deg: self.max_span_deg,
        }
    }

    /// Sets the texts in `font`. The lettering's origin is the centre of
    /// the circle.
    ///
    /// Fails as [`Arc::set`] does, and if the two texts would run into each
    /// other.
    pub fn set(&self, font: &Font) -> Result<Lettering> {
        let mut problems = Problems::new();
        problems.require_positive("diameter_mm", self.diameter.get());
        problems.require(
            self.turn_deg.is_finite(),
            "turn_deg",
            "must be a number of degrees",
        );
        problems.require(
            self.gap_deg.is_finite() && (0.0..180.0).contains(&self.gap_deg),
            "gap_deg",
            format!(
                "must be 0 or more and less than 180 degrees, not {}",
                self.gap_deg
            ),
        );
        let texts: Vec<(&str, Side, &str)> = [
            (self.top.as_deref(), Side::Top, "top"),
            (self.bottom.as_deref(), Side::Bottom, "bottom"),
        ]
        .into_iter()
        .filter_map(|(text, side, name)| Some((text?, side, name)))
        .filter(|(text, _, _)| !text.trim().is_empty())
        .collect();
        problems.require(
            !texts.is_empty(),
            "",
            "there is nothing to engrave: give a text for the top, the bottom or both",
        );
        // The arcs check the rest; their problems are the same for both
        // texts, so the first is asked.
        if let Some(&(text, side, _)) = texts.first() {
            let mut of_arc = Problems::new();
            self.arc(text, side).collect(&mut of_arc);
            if let Err(error) = of_arc.finish(WHAT) {
                for problem in error.problems() {
                    // The radius and the place are this layout's diameter
                    // and turn, already checked under their own names.
                    if problem.field != "radius_mm" && problem.field != "at_deg" {
                        problems.add(&problem.field, problem.message.clone());
                    }
                }
            }
        }
        problems.finish(WHAT)?;

        let reader = font.reader();
        let metrics = font.metrics();
        let mut lines = Vec::new();
        for &(text, side, name) in &texts {
            let line = shape_with(&reader, font, text, &self.spacing).map_err(|error| {
                if texts.len() > 1 {
                    named(error, name)
                } else {
                    error
                }
            })?;
            lines.push((self.arc(text, side), line));
        }
        // One size for both: the smaller of what each would have alone.
        let scale = lines
            .iter()
            .map(|(arc, line)| arc.scale(&metrics, line))
            .fold(f64::INFINITY, f64::min);

        let mut paths = Vec::new();
        let mut spans = Vec::new();
        let mut replaced: Vec<Replaced> = Vec::new();
        for (arc, line) in &lines {
            let set = arc.place(&reader, &metrics, line, scale)?;
            paths.extend(set.paths);
            spans.push(set.span);
            for entry in &line.replaced {
                if !replaced.contains(entry) {
                    replaced.push(*entry);
                }
            }
        }
        // Two texts centred opposite each other leave two equal gaps.
        if let [top, bottom] = spans[..] {
            let clear = (2.0 * PI - top - bottom) / 2.0;
            if clear < self.gap_deg.to_radians() * (1.0 - 1e-12) {
                return Err(Error::invalid(
                    WHAT,
                    "",
                    format!(
                        "the two texts take {} and {} degrees of the circle, which leaves {} \
                         degrees between them at each side and not the {} asked for: make the \
                         letters smaller or the circle larger",
                        tidy(top.to_degrees()),
                        tidy(bottom.to_degrees()),
                        tidy(clear.to_degrees()),
                        tidy(self.gap_deg)
                    ),
                ));
            }
        }
        Ok(Lettering {
            paths,
            font: font.label(),
            em_mm: scale * metrics.units_per_em,
            cap_height_mm: scale * metrics.cap_height,
            replaced,
        })
    }
}

/// `error`, with its problems said to be in the text called `name`.
fn named(error: Error, name: &str) -> Error {
    match error {
        Error::Invalid { what, problems } => Error::Invalid {
            what,
            problems: problems
                .into_iter()
                .map(|mut problem| {
                    problem.field = if problem.field.is_empty() {
                        name.to_owned()
                    } else {
                        format!("{name}.{}", problem.field)
                    };
                    problem
                })
                .collect(),
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testfont::{blocks, blocks_font};
    use ember_core::error::ErrorKind;
    use ember_core::vector::Bounds;

    /// Capitals 7 mm tall in the test font: a 10 mm em, a hundredth of a
    /// millimetre to the font unit.
    fn seven() -> TextSize {
        TextSize::CapHeight(Mm::new(7.0))
    }

    fn arc(text: &str) -> Arc {
        Arc {
            curve: Curve::Upright,
            ..Arc::new(text, Mm::new(50.0), seven())
        }
    }

    fn near(a: Point, b: Point) -> bool {
        a.distance(b) < 1e-9
    }

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn points(path: &Path) -> Vec<Point> {
        path.contours.iter().flat_map(Contour::points).collect()
    }

    fn assert_points(path: &Path, expected: &[(f64, f64)]) {
        let got = points(path);
        assert_eq!(got.len(), expected.len(), "{got:?}");
        for (got, &(x, y)) in got.iter().zip(expected) {
            assert!(near(*got, pt(x, y)), "expected ({x}, {y}), got {got:?}");
        }
    }

    /// The point at `distance` from the centre, `degrees` clockwise from
    /// the top.
    fn polar(distance: f64, degrees: f64) -> Point {
        #[allow(clippy::disallowed_methods)]
        let (sin, cos) = degrees.to_radians().sin_cos();
        pt(distance * sin, -distance * cos)
    }

    #[test]
    fn a_letter_stands_on_top_of_the_circle() {
        let lettering = arc("H").set(&blocks_font()).unwrap();
        assert_eq!(lettering.paths.len(), 1);
        // H is a block 6 mm wide in a 7 mm advance, 7 mm tall, centred on
        // the top of a circle of radius 50: it stands from 50 to 57 mm
        // above the centre.
        assert_points(
            &lettering.paths[0],
            &[(-3.0, -50.0), (-3.0, -57.0), (3.0, -57.0), (3.0, -50.0)],
        );
        assert!((lettering.cap_height_mm - 7.0).abs() < 1e-12);
    }

    #[test]
    fn letters_stand_where_their_middles_fall_and_lean_with_the_curve() {
        // Two letters of 7 mm advance: 14 mm of a circle of radius 50,
        // centred on the top. Their middles are 3.5 mm either side of it.
        let lettering = arc("HH").set(&blocks_font()).unwrap();
        let lean: f64 = 3.5 / 50.0;
        for (path, side) in lettering.paths.iter().zip([-1.0, 1.0]) {
            let angle: f64 = side * lean;
            #[allow(clippy::disallowed_methods)]
            let (sin, cos) = angle.sin_cos();
            let foot = pt(50.0 * sin, -50.0 * cos);
            // Along the curve and away from the centre, at the letter.
            let (along, out) = (pt(cos, sin), pt(sin, -cos));
            let corner = |u: f64, up: f64| foot + along * u + out * up;
            let expected = [
                corner(-3.0, 0.0),
                corner(-3.0, 7.0),
                corner(3.0, 7.0),
                corner(3.0, 0.0),
            ];
            for (got, want) in points(path).iter().zip(expected) {
                assert!(near(*got, want), "{got:?} against {want:?}");
            }
        }
        // The letters keep their shape: a block of 6 by 7.
        for path in &lettering.paths {
            assert!((path.contours[0].signed_area() - 42.0).abs() < 1e-9);
        }
    }

    #[test]
    fn text_under_the_bottom_reads_upright_with_its_head_to_the_centre() {
        let mut under = arc("H");
        under.side = Side::Bottom;
        let lettering = under.set(&blocks_font()).unwrap();
        // The baseline is on the circle at the bottom, 50 mm below the
        // centre, and the letter rises towards the centre.
        assert_points(
            &lettering.paths[0],
            &[(-3.0, 50.0), (-3.0, 43.0), (3.0, 43.0), (3.0, 50.0)],
        );
        // It is not mirrored: it still runs clockwise as drawn.
        assert!(lettering.paths[0].contours[0].signed_area() > 0.0);

        // Two letters read left to right along the bottom.
        let mut under = arc("HI");
        under.side = Side::Bottom;
        let lettering = under.set(&blocks_font()).unwrap();
        let h = lettering.paths[0].bounds().unwrap();
        let i = lettering.paths[1].bounds().unwrap();
        assert!(h.max.x < i.min.x, "{h:?} then {i:?}");
    }

    #[test]
    fn the_baseline_the_middle_or_the_cap_line_lies_on_the_circle() {
        let reach = |side: Side, on: On| {
            let mut text = arc("H");
            text.side = side;
            text.on = on;
            let lettering = text.set(&blocks_font()).unwrap();
            // How far from the centre the letter's foot and head are.
            let distances: Vec<f64> = points(&lettering.paths[0])
                .iter()
                .filter(|point| point.x < 0.0)
                .map(|point| point.y.abs())
                .collect();
            (distances[0], distances[1])
        };
        let close = |got: (f64, f64), want: (f64, f64)| {
            assert!(
                (got.0 - want.0).abs() < 1e-9 && (got.1 - want.1).abs() < 1e-9,
                "{got:?} against {want:?}"
            );
        };
        // Over the top the letters stand outwards from the baseline.
        close(reach(Side::Top, On::Baseline), (50.0, 57.0));
        close(reach(Side::Top, On::Middle), (46.5, 53.5));
        close(reach(Side::Top, On::CapLine), (43.0, 50.0));
        // Under the bottom they stand inwards, so the baseline is the
        // further out. With the middle on the circle both take the same
        // ring.
        close(reach(Side::Bottom, On::Baseline), (50.0, 43.0));
        close(reach(Side::Bottom, On::Middle), (53.5, 46.5));
        close(reach(Side::Bottom, On::CapLine), (57.0, 50.0));
    }

    #[test]
    fn the_text_can_be_centred_anywhere_round_the_circle() {
        let mut text = arc("H");
        text.at_deg = Some(90.0);
        let lettering = text.set(&blocks_font()).unwrap();
        // At three o'clock: the letter lies on its side, its foot towards
        // the centre.
        assert_points(
            &lettering.paths[0],
            &[(50.0, -3.0), (57.0, -3.0), (57.0, 3.0), (50.0, 3.0)],
        );
        // A full turn further on is the same place.
        text.at_deg = Some(450.0);
        let again = text.set(&blocks_font()).unwrap();
        for (a, b) in points(&again.paths[0])
            .iter()
            .zip(points(&lettering.paths[0]))
        {
            assert!(a.distance(b) < 1e-9);
        }
    }

    #[test]
    fn a_span_alone_sizes_the_text_to_take_exactly_that_much() {
        // "HH" is 1400 units long.
        let mut text = arc("HH");
        text.size = None;
        text.max_span_deg = Some(90.0);
        let lettering = text.set(&blocks_font()).unwrap();
        // A quarter of a circle of radius 50 is 78.54 mm of baseline.
        let length = 50.0 * PI / 2.0;
        assert!((lettering.em_mm - length / 1.4).abs() < 1e-9);

        // With the middle on the circle, the baseline's own circle is
        // smaller by half a capital, and the span is measured on it.
        text.on = On::Middle;
        let lettering = text.set(&blocks_font()).unwrap();
        let baseline_radius = 50.0 - lettering.cap_height_mm / 2.0;
        let length = 1.4 * lettering.em_mm;
        assert!((length / baseline_radius - PI / 2.0).abs() < 1e-12);

        // Under the bottom the baseline's circle is larger instead.
        text.side = Side::Bottom;
        let lettering = text.set(&blocks_font()).unwrap();
        let baseline_radius = 50.0 + lettering.cap_height_mm / 2.0;
        assert!((1.4 * lettering.em_mm / baseline_radius - PI / 2.0).abs() < 1e-12);
    }

    #[test]
    fn a_size_is_kept_unless_the_text_would_take_too_much_of_the_circle() {
        // 14 mm on a radius of 50 is about 16 degrees.
        let mut text = arc("HH");
        text.max_span_deg = Some(90.0);
        assert!((text.set(&blocks_font()).unwrap().cap_height_mm - 7.0).abs() < 1e-12);
        text.max_span_deg = Some(8.0);
        let lettering = text.set(&blocks_font()).unwrap();
        assert!((1.4 * lettering.em_mm / 50.0 - 8.0_f64.to_radians()).abs() < 1e-12);
        assert!(lettering.cap_height_mm < 7.0);
    }

    /// Dense samples of a contour, for measuring where it runs: no two
    /// more than a fiftieth of a millimetre apart, straight edges included.
    fn samples(contour: &Contour) -> Vec<Point> {
        let mut corners = contour.flatten(1e-6);
        corners.push(corners[0]);
        let mut points = vec![corners[0]];
        for edge in corners.windows(2) {
            let pieces = (edge[0].distance(edge[1]) / 0.02).ceil().max(1.0) as usize;
            for piece in 1..=pieces {
                points.push(edge[0].lerp(edge[1], piece as f64 / pieces as f64));
            }
        }
        points
    }

    #[test]
    fn a_bent_letter_is_a_piece_of_a_ring() {
        let mut text = arc("H");
        text.curve = Curve::Bent;
        let lettering = text.set(&blocks_font()).unwrap();
        let block = &lettering.paths[0].contours[0];
        assert!(block.closed);
        // The block's foot lies on the circle and its head on the circle
        // 7 mm further out, between the angles 3 mm either side of the top
        // as measured on the baseline.
        let half_angle = 3.0 / 50.0;
        for point in samples(block) {
            let distance = point.length();
            #[allow(clippy::disallowed_methods)]
            let angle = point.x.atan2(-point.y);
            assert!(
                (50.0 - 1e-4..=57.0 + 1e-4).contains(&distance),
                "{point:?} is {distance} from the centre"
            );
            assert!(angle.abs() <= half_angle + 1e-6, "{point:?} is at {angle}");
        }
        // The area of that piece of ring: half the difference of the
        // squared radii, times the angle.
        let area = 0.5 * (57.0 * 57.0 - 50.0 * 50.0) * (2.0 * half_angle);
        assert!(
            (block.signed_area() - area).abs() < 2e-3,
            "{} against {area}",
            block.signed_area()
        );
        // Its sides run straight towards the centre, and stay lines; its
        // foot and head are curves.
        let lines = block
            .segments
            .iter()
            .filter(|segment| matches!(segment, Segment::Line { .. }))
            .count();
        assert_eq!(lines, 2);
        assert!(block.segments.len() >= 4);
        // The corners are where the straight block's corners go.
        assert!(near(block.start, polar(50.0, -half_angle.to_degrees())));
    }

    #[test]
    fn bending_stays_within_its_tolerance_of_the_true_shape() {
        // A long text on a tight circle, with curves and diagonals in it.
        let mut text = arc("AVocpT.");
        text.radius = Mm::new(12.0);
        text.curve = Curve::Bent;
        text.side = Side::Bottom;
        text.on = On::Middle;
        let font = blocks_font();
        let bent = text.set(&font).unwrap();

        // The same text on the straight, bent point by point from a very
        // fine flattening: the truth to compare with.
        let reader = font.reader();
        let line = shape_with(&reader, &font, &text.text, &text.spacing).unwrap();
        let scale = 0.01;
        let radius = 12.0 + 0.5 * 7.0;
        let span = line.advance * scale / radius;
        let map = Polar {
            radius,
            start: PI + span / 2.0,
            turn: -1.0,
        };
        let mut outlines = Outlines::new(&reader);
        let mut index = 0;
        for glyph in &line.glyphs {
            let contours = outlines.of(glyph.id).to_vec();
            if contours.is_empty() {
                continue;
            }
            for (contour, got) in contours.iter().zip(&bent.paths[index].contours) {
                let straight = contour.map_points(|p| (p + pt(glyph.x, 0.0)) * scale);
                let truth: Vec<Point> =
                    samples(&straight).into_iter().map(|p| map.map(p)).collect();
                let got = samples(got);
                // Every point of the truth is within the tolerance of the
                // bent outline, and the other way about.
                let far = |from: &[Point], to: &[Point]| {
                    from.iter()
                        .map(|&p| distance_to_polyline(p, to))
                        .fold(0.0, f64::max)
                };
                // The truth here is itself a polyline through bent points,
                // which cuts corners by a few millionths of a millimetre.
                let slack = BEND_TOLERANCE_MM + 1e-5;
                assert!(far(&truth, &got) <= slack, "{}", far(&truth, &got));
                assert!(far(&got, &truth) <= slack, "{}", far(&got, &truth));
            }
            index += 1;
        }
        assert_eq!(index, bent.paths.len());
    }

    fn distance_to_polyline(point: Point, polyline: &[Point]) -> f64 {
        polyline
            .windows(2)
            .map(|edge| {
                let along = edge[1] - edge[0];
                let length = along.dot(along);
                let t = if length == 0.0 {
                    0.0
                } else {
                    ((point - edge[0]).dot(along) / length).clamp(0.0, 1.0)
                };
                point.distance(edge[0] + along * t)
            })
            .fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn letters_that_touch_are_bent_and_letters_that_do_not_stay_upright() {
        let font = blocks_font();
        let is_bent = |lettering: &Lettering| {
            lettering.paths.iter().any(|path| {
                path.contours[0]
                    .segments
                    .iter()
                    .any(|segment| matches!(segment, Segment::Cubic { .. }))
            })
        };
        let mut text = Arc::new("HIH", Mm::new(50.0), seven());
        assert_eq!(text.curve, Curve::Auto);
        // Blocks apart from each other: upright, and still straight-sided.
        assert!(!is_bent(&text.set(&font).unwrap()));
        // Pulled together until they overlap: a joined hand, and bent.
        text.spacing.letter = -0.2;
        assert!(is_bent(&text.set(&font).unwrap()));
        // Asking outright overrules the letters.
        text.curve = Curve::Upright;
        assert!(!is_bent(&text.set(&font).unwrap()));
    }

    #[test]
    fn joined_letters_stay_joined_when_bent_and_part_when_upright() {
        // A font whose dash reaches right across its advance, so that
        // dashes in a row join into one stroke: the plainest joined hand.
        let mut joined = blocks();
        let dash = joined
            .glyphs
            .iter_mut()
            .find(|g| g.character == Some('-'))
            .unwrap();
        dash.contours = vec![crate::testfont::rect(0, 300, 400, 400)];
        let font = Font::from_bytes(joined.build(), 0).unwrap();

        let mut text = Arc::new("----", Mm::new(10.0), seven());
        // Bent, each dash ends exactly where the next begins: the two
        // corners they shared on the straight are still shared.
        text.curve = Curve::Bent;
        let bent = text.set(&font).unwrap();
        assert_eq!(bent.paths.len(), 4);
        for pair in bent.paths.windows(2) {
            assert_eq!(shared_points(&pair[0], &pair[1]), 2);
        }
        // Upright, each is turned about its own middle, by 0.4 of a radian
        // more than the one before, and the corners that met on the
        // straight, 3 and 4 mm above the baseline, are pulled apart.
        text.curve = Curve::Upright;
        let upright = text.set(&font).unwrap();
        for pair in upright.paths.windows(2) {
            assert_eq!(shared_points(&pair[0], &pair[1]), 0);
            let gap = least_gap(&pair[0], &pair[1]);
            assert!(gap > 1.0, "upright dashes are only {gap} mm apart");
        }
        // Left to choose, the layout bends them.
        text.curve = Curve::Auto;
        assert_eq!(text.set(&font).unwrap(), bent);
    }

    /// How many of the points that define `a` are also points of `b`.
    fn shared_points(a: &Path, b: &Path) -> usize {
        let of_b = points(b);
        points(a)
            .iter()
            .filter(|p| of_b.iter().any(|q| p.distance(*q) < 1e-9))
            .count()
    }

    /// The least distance between a defining point of `a` and one of `b`.
    fn least_gap(a: &Path, b: &Path) -> f64 {
        let of_b = points(b);
        points(a)
            .iter()
            .flat_map(|p| of_b.iter().map(move |q| p.distance(*q)))
            .fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn text_longer_than_its_circle_is_refused() {
        let mut text = arc("HHHHHHHHHH");
        text.radius = Mm::new(10.0);
        // 70 mm of text on a circle 62.8 mm round.
        let error = text.set(&blocks_font()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        assert!(
            error
                .to_string()
                .contains("the text is 70 mm long, and the circle it lies on is 62.83 mm round"),
            "{error}"
        );
        // Given the most of the circle it may take, it is made to fit.
        text.max_span_deg = Some(360.0);
        let lettering = text.set(&blocks_font()).unwrap();
        assert!((7.0 * lettering.em_mm - 2.0 * PI * 10.0).abs() < 1e-9);
    }

    #[test]
    fn a_circle_too_small_for_the_letters_is_refused() {
        // Text hanging inside a circle smaller than the letters are tall.
        let mut text = arc("H");
        text.radius = Mm::new(5.0);
        text.side = Side::Bottom;
        let error = text.set(&blocks_font()).unwrap_err();
        assert_eq!(error.problems()[0].field, "radius_mm");
        assert!(
            error
                .to_string()
                .contains("too small for letters 7 mm tall"),
            "{error}"
        );
        // Over the top the letters stand outwards, and only a descender
        // could reach the centre.
        text.side = Side::Top;
        text.set(&blocks_font()).unwrap();
        text.text = "p".to_owned();
        text.radius = Mm::new(1.5);
        assert!(text.set(&blocks_font()).is_err());
    }

    #[test]
    fn every_bad_number_is_reported_at_once() {
        let text = Arc {
            radius: Mm::new(0.0),
            size: Some(TextSize::Em(Mm::new(-1.0))),
            max_span_deg: Some(400.0),
            at_deg: Some(f64::NAN),
            ..arc("H")
        };
        let error = text.set(&blocks_font()).unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["radius_mm", "em_mm", "max_span_deg", "at_deg"]);

        let nothing = Arc {
            size: None,
            ..arc("H")
        };
        let error = nothing.set(&blocks_font()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("how much of the circle they may take"),
            "{error}"
        );
        // Spaces alone have a length and nothing to engrave.
        for text in ["", "   "] {
            let error = arc(text).set(&blocks_font()).unwrap_err();
            assert!(error.to_string().contains("nothing to engrave"), "{error}");
        }
        let sized_by_span = Arc {
            size: None,
            max_span_deg: Some(90.0),
            ..arc("")
        };
        assert!(sized_by_span.set(&blocks_font()).is_err());
    }

    fn circle(top: &str, bottom: Option<&str>) -> Circle {
        Circle {
            bottom: bottom.map(str::to_owned),
            curve: Curve::Upright,
            ..Circle::new(top, Mm::new(100.0), seven())
        }
    }

    fn ring(path: &Path) -> (f64, f64) {
        let distances = points(path).into_iter().map(Point::length);
        let nearest = distances.clone().fold(f64::INFINITY, f64::min);
        let furthest = distances.fold(0.0, f64::max);
        (nearest, furthest)
    }

    #[test]
    fn the_two_texts_of_a_circle_share_one_ring() {
        let lettering = circle("H", Some("H")).set(&blocks_font()).unwrap();
        assert_eq!(lettering.paths.len(), 2);
        let (top, bottom) = (&lettering.paths[0], &lettering.paths[1]);
        // The top text is above the centre and the bottom text below.
        assert!(top.bounds().unwrap().max.y < 0.0);
        assert!(bottom.bounds().unwrap().min.y > 0.0);
        // Both are centred on the circle of diameter 100: from 46.5 to
        // 53.5 mm out at their middles.
        for path in [top, bottom] {
            let feet: Vec<f64> = points(path).iter().map(|p| p.y.abs()).collect();
            let (low, high) = (
                feet.iter().copied().fold(f64::INFINITY, f64::min),
                feet.iter().copied().fold(0.0, f64::max),
            );
            assert!((low - 46.5).abs() < 1e-9 && (high - 53.5).abs() < 1e-9);
        }
        // And the one takes the place of the other turned half-way round.
        let (above, below) = (top.bounds().unwrap(), bottom.bounds().unwrap());
        assert!(near(above.min, pt(-below.max.x, -below.max.y)));
        assert!(near(above.max, pt(-below.min.x, -below.min.y)));
        let (nearest, furthest) = ring(top);
        assert!(nearest >= 46.5 - 1e-9 && furthest < 54.0);
    }

    #[test]
    fn a_circle_can_have_one_text_or_be_turned() {
        let top_only = circle("HH", None).set(&blocks_font()).unwrap();
        assert_eq!(top_only.paths.len(), 2);
        let bottom_only = Circle {
            top: None,
            ..circle("", Some("HH"))
        }
        .set(&blocks_font())
        .unwrap();
        assert!(bottom_only.ink().unwrap().min.y > 0.0);

        let turned = Circle {
            turn_deg: 90.0,
            ..circle("H", None)
        }
        .set(&blocks_font())
        .unwrap();
        // The top text now sits at three o'clock.
        let bounds: Bounds = turned.ink().unwrap();
        assert!(bounds.min.x > 46.0 && bounds.min.y < 0.0 && bounds.max.y > 0.0);
    }

    #[test]
    fn two_texts_have_one_size_and_must_leave_a_gap() {
        // By span alone, the longer text decides the size of both.
        let sized = Circle {
            size: None,
            max_span_deg: Some(120.0),
            ..circle("HHHH", Some("H"))
        };
        let lettering = sized.set(&blocks_font()).unwrap();
        let heights: Vec<f64> = lettering
            .paths
            .iter()
            .map(|path| {
                let (nearest, furthest) = ring(path);
                furthest - nearest
            })
            .collect();
        // Five blocks, all of a height (the corners of a turned block are
        // a little further out than its middle, alike for all).
        assert_eq!(heights.len(), 5);
        for height in &heights {
            assert!((height - heights[0]).abs() < 1e-9);
        }

        // Texts that would meet are refused, with the numbers.
        let crowded = Circle {
            diameter: Mm::new(30.0),
            ..circle("HHHHHHH", Some("HHHHHHH"))
        };
        let error = crowded.set(&blocks_font()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("degrees between them at each side"),
            "{error}"
        );
        // With no gap asked for they may come as close as they like, short
        // of overlapping.
        let touching = Circle {
            diameter: Mm::new(38.0),
            gap_deg: 0.0,
            ..circle("HHHHHHH", Some("HHHHHHH"))
        };
        touching.set(&blocks_font()).unwrap();
    }

    #[test]
    fn a_circle_with_no_text_or_bad_numbers_is_refused() {
        let empty = Circle {
            top: Some("  ".to_owned()),
            ..circle("", None)
        };
        let error = empty.set(&blocks_font()).unwrap_err();
        assert!(
            error.to_string().contains("give a text for the top"),
            "{error}"
        );

        let bad = Circle {
            diameter: Mm::new(-1.0),
            turn_deg: f64::INFINITY,
            gap_deg: 200.0,
            size: Some(TextSize::CapHeight(Mm::new(0.0))),
            ..circle("H", None)
        };
        let error = bad.set(&blocks_font()).unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(
            fields,
            ["diameter_mm", "turn_deg", "gap_deg", "cap_height_mm"]
        );

        // A character the font lacks is reported against its text.
        let error = circle("H", Some("HZ")).set(&blocks_font()).unwrap_err();
        assert_eq!(error.problems()[0].field, "bottom");
    }
}
