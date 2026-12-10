//! Warping vector artwork: every path of a design, redrawn where a warp
//! puts it.
//!
//! A photo is warped by `ember-photo`, in its one resample. Paths are warped
//! here, by [`warp_art`], which works with any
//! [`ember_core::warp::Warp`] and not only this crate's.
//!
//! Moving the points that define a path is not enough. A straight line of
//! the design is, in general, a curve in the output, and a Bézier curve's
//! control points do not go where its curve goes. So each segment is
//! followed along its length and fitted with cubic curves that stay within
//! a tolerance of where the warp really puts it. `docs/geometry.md`,
//! "Vector artwork", sets out the method; in short:
//!
//! 1. where the warp carries straight lines to straight lines along the
//!    segment (a turn, an even scaling, a row of a tapered design), moving
//!    the defining points is exact, and that is what is done;
//! 2. otherwise the segment is cut into pieces, each replaced by the cubic
//!    with the same ends and the same direction and speed at both, halving
//!    any piece that strays further than the tolerance.
//!
//! ```
//! use ember_core::geometry::Size;
//! use ember_core::job::Operation;
//! use ember_core::units::Mm;
//! use ember_core::vector::{Contour, Path, Point, VectorArt, VectorLayer};
//! use ember_geom::vector::{WarpOptions, warp_art};
//! use ember_geom::{RotaryWarp, Turn, WarpParts};
//!
//! // A 60 x 29 mm design with a frame round its edge.
//! let frame = Contour::polygon(&[
//!     Point::new(0.0, 0.0),
//!     Point::new(60.0, 0.0),
//!     Point::new(60.0, 29.0),
//!     Point::new(0.0, 29.0),
//! ])
//! .unwrap();
//! let art = VectorArt {
//!     size_mm: Size::new(60.0, 29.0),
//!     layers: vec![VectorLayer {
//!         name: "Frame".to_owned(),
//!         operation: Operation::Score,
//!         paths: vec![Path::from(frame)],
//!     }],
//! };
//! // The cup of `docs/geometry.md`, worked example 3.
//! let warp = RotaryWarp::new(WarpParts {
//!     design: Size::new(60.0, 29.0),
//!     top_radius: Mm::new(41.8),
//!     bottom_radius: Mm::new(38.4),
//!     reference_radius: Mm::new(40.1),
//!     along_scale: 144.0 / 145.0,
//!     turn: Turn::None,
//! })?;
//! let warped = warp_art(&art, &warp, &WarpOptions::default())?;
//! // The frame is now a trapezium, on a page the size of the output.
//! assert!((warped.size_mm.width.get() - 62.65625).abs() < 1e-9);
//! warped.validate()?;
//! # Ok::<(), ember_core::Error>(())
//! ```

use ember_core::error::{Error, Result};
use ember_core::geometry::Size;
use ember_core::vector::{Bounds, Contour, Path, Point, Segment, VectorArt, VectorLayer};
use ember_core::warp::Warp;

/// How close the warped artwork is kept to where the warp really puts it,
/// unless another tolerance is asked for: half a micrometre.
///
/// That is far finer than a laser can show. It is chosen so that what is
/// fitted survives the four decimals of an SVG, and so that artwork
/// touching the edge of its page stays within the page as
/// [`VectorArt::validate`] measures it.
pub const DEFAULT_TOLERANCE_MM: f64 = 0.0005;

/// The coarsest tolerance that may be asked for: a tenth of a millimetre,
/// about the width of the laser's own line.
pub const MAX_TOLERANCE_MM: f64 = 0.1;

/// The finest tolerance that may be asked for. Below this the arithmetic
/// itself is the limit, and pieces would be halved without end.
pub const MIN_TOLERANCE_MM: f64 = 1e-6;

/// How [`warp_art`] is to work.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WarpOptions {
    /// How far, at most, the warped paths may lie from where the warp
    /// really puts them, in millimetres. From [`MIN_TOLERANCE_MM`] to
    /// [`MAX_TOLERANCE_MM`].
    pub tolerance_mm: f64,
}

impl Default for WarpOptions {
    fn default() -> Self {
        Self {
            tolerance_mm: DEFAULT_TOLERANCE_MM,
        }
    }
}

/// How nearly a segment's defining points, moved, must trace the warped
/// segment for moving them to count as exact: a millionth of a micrometre.
const EXACT_MM: f64 = 1e-9;

/// How far along the path the warp is tried either side of a point to find
/// which way the warped path runs there: a ten-thousandth of a millimetre.
const STEP_MM: f64 = 1e-4;

/// How many times a piece may be halved. A warp smooth enough to engrave by
/// needs three or four; a piece that still strays after this many is on a
/// warp that jumps.
const MAX_HALVINGS: u32 = 14;

/// How far outside the output page a fitted piece may reach before it is
/// halved again, whatever the tolerance: half of what
/// [`VectorArt::validate`] forgives, so that what is left survives a file's
/// rounding.
const PAGE_SLACK_MM: f64 = 0.0005;

/// How far the artwork's page and the warp's design page may differ and
/// still be taken as the same page: what a file's four decimals and
/// [`VectorArt::validate`] forgive.
const PAGE_MATCH_MM: f64 = 0.001;

/// Redraws `art`, a design, where `warp` puts it: the artwork for the file
/// the machine is given. Its page is the warp's output page; its layers,
/// their names and operations, and the make-up of its paths are kept.
///
/// The result lies within `options.tolerance_mm` of where the warp really
/// puts every point of every path, and is valid artwork
/// ([`VectorArt::validate`]).
///
/// Fails if `art` is not valid, if its page is not the warp's design page,
/// if the tolerance is out of range, or if the warp has no place for part
/// of the artwork (it returns a point that is not finite, or jumps).
pub fn warp_art<W: Warp + ?Sized>(
    art: &VectorArt,
    warp: &W,
    options: &WarpOptions,
) -> Result<VectorArt> {
    art.validate()?;
    let tolerance = options.tolerance_mm;
    if !(MIN_TOLERANCE_MM..=MAX_TOLERANCE_MM).contains(&tolerance) {
        return Err(Error::invalid(
            "warp options",
            "tolerance_mm",
            format!("must be from {MIN_TOLERANCE_MM} to {MAX_TOLERANCE_MM} mm"),
        ));
    }
    let design = warp.design_size();
    let differs = |a: f64, b: f64| (a - b).abs() > PAGE_MATCH_MM;
    if differs(art.size_mm.width.get(), design.width.get())
        || differs(art.size_mm.height.get(), design.height.get())
    {
        return Err(Error::invalid(
            "artwork",
            "size_mm",
            format!(
                "the artwork's page is {} and the warp is for a design of {design}",
                art.size_mm
            ),
        ));
    }
    let output = warp.output_size();
    if warp.is_identity() {
        // Nothing to do, and the same result as doing it: a segment whose
        // defining points are moved by the identity is itself.
        return Ok(VectorArt {
            size_mm: output,
            layers: art.layers.clone(),
        });
    }

    // Artwork may lie a hair outside its page (a file's rounding). A warp
    // promises a place in the output only for points of the design page,
    // and may stretch what is outside it further out, so such artwork is
    // first drawn in by that hair.
    let drawn_in = draw_into_page(art, design);
    let art = drawn_in.as_ref().unwrap_or(art);

    let fitter = Fitter {
        warp,
        design,
        output,
        // A cubic is compared with the true curve at seven places, which
        // can miss the worst place by a little; the margin covers it.
        tolerance: tolerance * 0.75,
    };
    let mut layers = Vec::with_capacity(art.layers.len());
    for (layer_index, layer) in art.layers.iter().enumerate() {
        let mut paths = Vec::with_capacity(layer.paths.len());
        for (path_index, path) in layer.paths.iter().enumerate() {
            let mut contours = Vec::with_capacity(path.contours.len());
            for (contour_index, contour) in path.contours.iter().enumerate() {
                let place = Place {
                    layer: layer_index,
                    path: path_index,
                    contour: contour_index,
                };
                contours.push(fitter.contour(contour, place)?);
            }
            paths.push(Path::new(contours));
        }
        layers.push(VectorLayer {
            name: layer.name.clone(),
            operation: layer.operation,
            paths,
        });
    }
    let warped = VectorArt {
        size_mm: output,
        layers,
    };
    warped.validate()?;
    Ok(warped)
}

/// `art` moved and scaled, by no more than it lies outside `page`, so that
/// it lies within it; `None` if it already does.
fn draw_into_page(art: &VectorArt, page: Size) -> Option<VectorArt> {
    let bounds = art.bounds()?;
    let (width, height) = (page.width.get(), page.height.get());
    let inside = bounds.min.x >= 0.0
        && bounds.min.y >= 0.0
        && bounds.max.x <= width
        && bounds.max.y <= height;
    if inside {
        return None;
    }
    // One axis: what lies from `low` to `high` is laid on the part of that
    // span that is within `0..=limit`.
    let fit = |low: f64, high: f64, limit: f64| -> (f64, f64) {
        let (new_low, new_high) = (low.max(0.0), high.min(limit));
        let scale = if high > low {
            (new_high - new_low) / (high - low)
        } else {
            1.0
        };
        // value -> new_low + (value - low) * scale
        (scale, new_low - low * scale)
    };
    let (scale_x, shift_x) = fit(bounds.min.x, bounds.max.x, width);
    let (scale_y, shift_y) = fit(bounds.min.y, bounds.max.y, height);
    Some(
        art.map_points(|point| {
            Point::new(point.x * scale_x + shift_x, point.y * scale_y + shift_y)
        }),
    )
}

/// Which contour is being worked on, for an error to name.
#[derive(Debug, Clone, Copy)]
struct Place {
    layer: usize,
    path: usize,
    contour: usize,
}

impl Place {
    fn field(self) -> String {
        format!(
            "layers[{}].paths[{}].contours[{}]",
            self.layer, self.path, self.contour
        )
    }
}

/// One segment of the design as a curve: a point for every parameter from
/// 0 to 1, and how fast and which way the point moves.
#[derive(Debug, Clone, Copy)]
enum Curve {
    Line(Point, Point),
    Cubic(Point, Point, Point, Point),
}

impl Curve {
    fn at(&self, t: f64) -> Point {
        match *self {
            Curve::Line(from, to) => from.lerp(to, t),
            Curve::Cubic(p0, p1, p2, p3) => cubic_at(p0, p1, p2, p3, t),
        }
    }

    fn velocity(&self, t: f64) -> Point {
        match *self {
            Curve::Line(from, to) => to - from,
            Curve::Cubic(p0, p1, p2, p3) => {
                let u = 1.0 - t;
                (p1 - p0) * (3.0 * u * u) + (p2 - p1) * (6.0 * u * t) + (p3 - p2) * (3.0 * t * t)
            }
        }
    }
}

/// The point at parameter `t` of the cubic Bézier `p0 p1 p2 p3`.
fn cubic_at(p0: Point, p1: Point, p2: Point, p3: Point, t: f64) -> Point {
    let u = 1.0 - t;
    p0 * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + p3 * (t * t * t)
}

/// One end of a piece of the warped curve: where it is, and how fast and
/// which way the warped point moves there as the parameter runs.
#[derive(Debug, Clone, Copy)]
struct End {
    point: Point,
    velocity: Point,
}

/// The parameters at which a candidate is compared with the true curve:
/// seven places between its ends.
const CHECKS: [f64; 7] = [0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875];

struct Fitter<'a, W: ?Sized> {
    warp: &'a W,
    design: Size,
    output: Size,
    tolerance: f64,
}

impl<W: Warp + ?Sized> Fitter<'_, W> {
    /// Where the warp puts `design`, which must be somewhere.
    fn place(&self, design: Point, place: Place) -> Result<Point> {
        let placed = self.warp.output_point(design);
        if placed.is_finite() {
            Ok(placed)
        } else {
            Err(Error::invalid(
                "artwork",
                place.field(),
                format!(
                    "the warp has no place for the point ({}, {}) of the design",
                    design.x, design.y
                ),
            ))
        }
    }

    fn in_design(&self, point: Point) -> bool {
        point.x >= 0.0
            && point.y >= 0.0
            && point.x <= self.design.width.get()
            && point.y <= self.design.height.get()
    }

    /// How fast and which way the warped point moves at parameter `t` of
    /// `curve`: the curve's own velocity, carried through the warp.
    ///
    /// The warp is tried a small step either side of the point, along the
    /// path. Where one of the two steps would leave the design page, three
    /// points on the side that stays within it are used instead, since a
    /// warp need not be smooth, or even an inverse, off its page.
    fn velocity(&self, curve: &Curve, t: f64, place: Place) -> Result<Point> {
        let velocity = curve.velocity(t);
        let speed = velocity.length();
        if speed == 0.0 || !speed.is_finite() {
            return Ok(Point::ZERO);
        }
        let along = velocity * (1.0 / speed);
        let here = curve.at(t);
        let ahead = here + along * STEP_MM;
        let behind = here - along * STEP_MM;
        let rate = match (self.in_design(ahead), self.in_design(behind)) {
            (true, false) => {
                let further = here + along * (2.0 * STEP_MM);
                (self.place(ahead, place)? * 4.0
                    - self.place(here, place)? * 3.0
                    - self.place(further, place)?)
                    * (1.0 / (2.0 * STEP_MM))
            }
            (false, true) => {
                let further = here - along * (2.0 * STEP_MM);
                (self.place(here, place)? * 3.0 - self.place(behind, place)? * 4.0
                    + self.place(further, place)?)
                    * (1.0 / (2.0 * STEP_MM))
            }
            _ => (self.place(ahead, place)? - self.place(behind, place)?) * (1.0 / (2.0 * STEP_MM)),
        };
        Ok(rate * speed)
    }

    /// How far the cubic `p0 p1 p2 p3` lies from the warped `curve` between
    /// the parameters `t0` and `t1`, at the places checked.
    fn error(
        &self,
        cubic: [Point; 4],
        curve: &Curve,
        (t0, t1): (f64, f64),
        place: Place,
    ) -> Result<f64> {
        let mut worst: f64 = 0.0;
        for check in CHECKS {
            let truth = self.place(curve.at(t0 + (t1 - t0) * check), place)?;
            let fitted = cubic_at(cubic[0], cubic[1], cubic[2], cubic[3], check);
            worst = worst.max(truth.distance(fitted));
        }
        Ok(worst)
    }

    /// Whether the cubic stays within the output page, give or take what a
    /// file's rounding can absorb.
    fn on_page(&self, cubic: [Point; 4]) -> bool {
        let bounds: Bounds = Contour::new(cubic[0])
            .cubic_to(cubic[1], cubic[2], cubic[3])
            .bounds();
        bounds.min.x >= -PAGE_SLACK_MM
            && bounds.min.y >= -PAGE_SLACK_MM
            && bounds.max.x <= self.output.width.get() + PAGE_SLACK_MM
            && bounds.max.y <= self.output.height.get() + PAGE_SLACK_MM
    }

    /// One contour of the design, warped.
    fn contour(&self, contour: &Contour, place: Place) -> Result<Contour> {
        let mut segments = Vec::with_capacity(contour.segments.len());
        let mut from = contour.start;
        for segment in &contour.segments {
            let curve = match *segment {
                Segment::Line { to } => Curve::Line(from, to),
                Segment::Cubic { ctrl1, ctrl2, to } => Curve::Cubic(from, ctrl1, ctrl2, to),
            };
            self.segment(&curve, place, &mut segments)?;
            from = segment.end();
        }
        // A closed contour that does not end where it began is closed by a
        // straight line in the design. That line is warped like any other.
        // Where it stays straight, the warped contour closes itself the
        // same way and nothing is added; where it bends, it is drawn in.
        if contour.closed && from != contour.start {
            let closing = Curve::Line(from, contour.start);
            if self.moved(&closing, place)?.is_none() {
                self.segment(&closing, place, &mut segments)?;
            }
        }
        Ok(Contour {
            start: self.place(contour.start, place)?,
            segments,
            closed: contour.closed,
        })
    }

    /// One segment of the design, warped, added to `out`.
    fn segment(&self, curve: &Curve, place: Place, out: &mut Vec<Segment>) -> Result<()> {
        if let Some(exact) = self.moved(curve, place)? {
            out.push(exact);
            return Ok(());
        }
        let start = End {
            point: self.place(curve.at(0.0), place)?,
            velocity: self.velocity(curve, 0.0, place)?,
        };
        let end = End {
            point: self.place(curve.at(1.0), place)?,
            velocity: self.velocity(curve, 1.0, place)?,
        };
        self.fit(curve, (0.0, 1.0), (start, end), 0, place, out)
    }

    /// The segment with its defining points moved, if that traces the
    /// warped segment exactly: so it does wherever the warp carries
    /// straight lines to straight lines along it.
    fn moved(&self, curve: &Curve, place: Place) -> Result<Option<Segment>> {
        match *curve {
            Curve::Line(from, to) => {
                let (moved_from, moved_to) = (self.place(from, place)?, self.place(to, place)?);
                for check in CHECKS {
                    let truth = self.place(from.lerp(to, check), place)?;
                    if truth.distance(moved_from.lerp(moved_to, check)) > EXACT_MM {
                        return Ok(None);
                    }
                }
                Ok(Some(Segment::Line { to: moved_to }))
            }
            Curve::Cubic(p0, p1, p2, p3) => {
                // A control point may lie off the design page, where a warp
                // need not answer with a finite point; the curve is then
                // followed instead.
                let moved = [p0, p1, p2, p3].map(|point| self.warp.output_point(point));
                if !moved.iter().all(|point| point.is_finite()) {
                    return Ok(None);
                }
                if self.error(moved, curve, (0.0, 1.0), place)? > EXACT_MM {
                    return Ok(None);
                }
                Ok(Some(Segment::Cubic {
                    ctrl1: moved[1],
                    ctrl2: moved[2],
                    to: moved[3],
                }))
            }
        }
    }

    /// The warped `curve` from parameter `t0` to `t1`, whose ends are
    /// `start` and `end`, fitted with cubics and added to `out`.
    fn fit(
        &self,
        curve: &Curve,
        (t0, t1): (f64, f64),
        (start, end): (End, End),
        halvings: u32,
        place: Place,
        out: &mut Vec<Segment>,
    ) -> Result<()> {
        // The cubic with the same ends and the same velocity at both: its
        // control points lie a third of the way along each velocity.
        let third = (t1 - t0) / 3.0;
        let cubic = [
            start.point,
            start.point + start.velocity * third,
            end.point - end.velocity * third,
            end.point,
        ];
        let error = self.error(cubic, curve, (t0, t1), place)?;
        let fits = error <= self.tolerance;
        // A piece that fits but strays off the page is halved too, so long
        // as halving is left: the true curve is on the page, and finer
        // pieces follow it more closely.
        if fits && (halvings >= MAX_HALVINGS || self.on_page(cubic)) {
            out.push(Segment::Cubic {
                ctrl1: cubic[1],
                ctrl2: cubic[2],
                to: cubic[3],
            });
            return Ok(());
        }
        if halvings >= MAX_HALVINGS {
            let near = curve.at((t0 + t1) / 2.0);
            return Err(Error::invalid(
                "artwork",
                place.field(),
                format!(
                    "the warp is too uneven to follow near ({}, {}) of the design: after {} \
                     halvings a piece is still {error} mm from where the warp puts it",
                    near.x, near.y, MAX_HALVINGS
                ),
            ));
        }
        let middle_t = (t0 + t1) / 2.0;
        let middle = End {
            point: self.place(curve.at(middle_t), place)?,
            velocity: self.velocity(curve, middle_t, place)?,
        };
        self.fit(
            curve,
            (t0, middle_t),
            (start, middle),
            halvings + 1,
            place,
            out,
        )?;
        self.fit(
            curve,
            (middle_t, t1),
            (middle, end),
            halvings + 1,
            place,
            out,
        )
    }
}
