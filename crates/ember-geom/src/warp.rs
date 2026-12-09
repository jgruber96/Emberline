//! The warp of a job on the rotary: where each point of the design is drawn
//! in the file the machine is given, and back.
//!
//! [`RotaryWarp`] is this crate's implementation of
//! [`ember_core::warp::Warp`]. A flat job needs none of it: its warp is
//! [`ember_core::warp::Identity`].
//!
//! `docs/geometry.md` derives the three things it does, in this order:
//!
//! 1. **Each row is drawn wider or narrower** about the design's centre
//!    line, by the reference radius over the radius of the object under that
//!    row. The rotary turns the object through an angle, and an angle is
//!    more surface where the object is wide and less where it is narrow;
//!    drawing each row the other way makes the engraving come out true.
//! 2. **The length along the object is drawn shorter** by the cosine of the
//!    surface's tilt, where the surface under the laser is not level: the
//!    head travels level, and covers more of a sloping surface than it
//!    travels.
//! 3. **The whole is turned** to lie along the rotary on the canvas.
//!
//! The rotary plan (the `rotary` module) works out the numbers from an object
//! and a setup; [`RotaryWarp::new`] takes them as they are.

use ember_core::error::{Problems, Result};
use ember_core::geometry::Size;
use ember_core::units::Mm;
use ember_core::vector::Point;
use ember_core::warp::Warp;

use crate::turn::Turn;

/// The numbers a [`RotaryWarp`] is made from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WarpParts {
    /// The design's page: its width runs round the object, its height down
    /// the object's side.
    pub design: Size,
    /// The object's radius under the top row of the design.
    pub top_radius: Mm,
    /// The object's radius under the bottom row of the design. Equal to
    /// `top_radius` on a cylinder.
    pub bottom_radius: Mm,
    /// The radius at which a distance on the canvas is the same distance on
    /// the object: half the diameter typed into the control software for
    /// the chuck, or the radius at which the rollers drive the object.
    pub reference_radius: Mm,
    /// The cosine of the tilt of the surface under the laser: by how much
    /// the head's travel is shorter than the distance it covers on the
    /// surface. 1 where the surface is level.
    pub along_scale: f64,
    /// How the output is turned to lie along the rotary.
    pub turn: Turn,
}

/// The warp of a design on a cylinder or a tapered tumbler turned on the
/// rotary. See the [module documentation](self).
///
/// The output is as wide as its widest row, and every other row is centred
/// in it, so a design on a tapered tumbler is drawn as a symmetrical
/// trapezium. On a cylinder with the right diameter given, every row has a
/// scale of exactly 1 and the warp is a turn and nothing else.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotaryWarp {
    parts: WarpParts,
    /// The change of radius for each millimetre down the design.
    slope: f64,
    /// The scale of the top row; that of every row on a cylinder.
    top_scale: f64,
    /// The size of the output before it is turned.
    upright: Size,
}

impl RotaryWarp {
    /// A warp made from `parts`, which must all be finite and greater than
    /// zero, with `along_scale` no more than 1.
    pub fn new(parts: WarpParts) -> Result<Self> {
        let mut problems = Problems::new();
        problems.scope("design", |p| {
            p.require_positive("width", parts.design.width.get());
            p.require_positive("height", parts.design.height.get());
        });
        problems.require_positive("top_radius", parts.top_radius.get());
        problems.require_positive("bottom_radius", parts.bottom_radius.get());
        problems.require_positive("reference_radius", parts.reference_radius.get());
        problems.require(
            parts.along_scale > 0.0 && parts.along_scale <= 1.0,
            "along_scale",
            "must be greater than zero and no more than 1",
        );
        problems.finish("rotary warp")?;

        let (top, bottom) = (parts.top_radius.get(), parts.bottom_radius.get());
        let reference = parts.reference_radius.get();
        let slope = (bottom - top) / parts.design.height.get();
        // The widest row is the one over the smallest radius, and a radius
        // that changes steadily is smallest at one end or the other.
        let widest = reference / top.min(bottom);
        let upright = Size::new(
            parts.design.width.get() * widest,
            parts.design.height.get() * parts.along_scale,
        );
        Ok(Self {
            parts,
            slope,
            top_scale: reference / top,
            upright,
        })
    }

    /// The numbers this warp was made from.
    pub fn parts(&self) -> &WarpParts {
        &self.parts
    }

    /// The size of the output before it is turned: its width runs round the
    /// object and its height along it.
    pub fn upright_size(&self) -> Size {
        self.upright
    }

    /// The object's radius under the row `y` millimetres down the design.
    pub fn radius_at(&self, y: f64) -> f64 {
        self.parts.top_radius.get() + self.slope * y
    }

    /// How much wider (above 1) or narrower (below 1) than the design the
    /// row `y` millimetres down it is drawn: the reference radius over the
    /// radius under that row.
    pub fn scale_at(&self, y: f64) -> f64 {
        if self.slope == 0.0 {
            self.top_scale
        } else {
            self.parts.reference_radius.get() / self.radius_at(y)
        }
    }

    /// The largest scale of any row of the design.
    pub fn widest_scale(&self) -> f64 {
        self.scale_at(0.0)
            .max(self.scale_at(self.parts.design.height.get()))
    }

    /// The smallest scale of any row of the design.
    pub fn narrowest_scale(&self) -> f64 {
        self.scale_at(0.0)
            .min(self.scale_at(self.parts.design.height.get()))
    }

    /// A point that is nowhere: what is returned for a row where the object
    /// has no surface.
    const NOWHERE: Point = Point::new(f64::NAN, f64::NAN);

    /// From the design to the output before it is turned.
    fn upright_point(&self, design: Point) -> Point {
        let y = design.y * self.parts.along_scale;
        if self.slope == 0.0 {
            // One scale for every row. Measured from the left edge and not
            // from the centre line, so that a scale of 1 leaves `x` exactly
            // as it is.
            return Point::new(design.x * self.top_scale, y);
        }
        let radius = self.radius_at(design.y);
        if !(radius > 0.0 && radius.is_finite()) {
            return Self::NOWHERE;
        }
        let scale = self.parts.reference_radius.get() / radius;
        let centre_in = self.parts.design.width.get() / 2.0;
        let centre_out = self.upright.width.get() / 2.0;
        Point::new(centre_out + (design.x - centre_in) * scale, y)
    }

    /// From the output before it is turned to the design.
    fn design_of_upright(&self, upright: Point) -> Point {
        let y = upright.y / self.parts.along_scale;
        if self.slope == 0.0 {
            return Point::new(upright.x / self.top_scale, y);
        }
        let radius = self.radius_at(y);
        if !(radius > 0.0 && radius.is_finite()) {
            return Self::NOWHERE;
        }
        let scale = self.parts.reference_radius.get() / radius;
        let centre_in = self.parts.design.width.get() / 2.0;
        let centre_out = self.upright.width.get() / 2.0;
        Point::new(centre_in + (upright.x - centre_out) / scale, y)
    }
}

impl Warp for RotaryWarp {
    fn design_size(&self) -> Size {
        self.parts.design
    }

    fn output_size(&self) -> Size {
        self.parts.turn.turned(self.upright)
    }

    /// The point of the design that lands at `output`. Where the object has
    /// no surface (past the point where a taper would close) the result is
    /// not finite, which whoever applies the warp treats as blank.
    fn design_point(&self, output: Point) -> Point {
        self.design_of_upright(self.parts.turn.undo(output, self.upright))
    }

    fn output_point(&self, design: Point) -> Point {
        self.parts
            .turn
            .apply(self.upright_point(design), self.upright)
    }

    fn is_identity(&self) -> bool {
        self.parts.turn == Turn::None
            && self.slope == 0.0
            && self.top_scale == 1.0
            && self.parts.along_scale == 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::units::LineInterval;
    use ember_core::warp::Identity;

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() <= tolerance
    }

    fn near(a: Point, b: Point, tolerance: f64) -> bool {
        a.distance(b) <= tolerance
    }

    /// Worked example 3 of `docs/geometry.md`: the design 60 by 29 mm on the
    /// cup, 14.5 mm below its top, held in the chuck with its axis level.
    /// The diameters under its top, middle and bottom rows are 83.6, 80.2
    /// and 76.8 mm, and the cosine of the tilt is 144/145.
    fn cup(turn: Turn) -> RotaryWarp {
        RotaryWarp::new(WarpParts {
            design: Size::new(60.0, 29.0),
            top_radius: Mm::new(41.8),
            bottom_radius: Mm::new(38.4),
            reference_radius: Mm::new(40.1),
            along_scale: 144.0 / 145.0,
            turn,
        })
        .unwrap()
    }

    /// Worked example 2: the design 80 by 100 mm on the tumbler, 25 mm
    /// below its top, in the chuck with its axis level.
    fn tumbler(turn: Turn) -> RotaryWarp {
        RotaryWarp::new(WarpParts {
            design: Size::new(80.0, 100.0),
            top_radius: Mm::new(42.502_692_731_801_3),
            bottom_radius: Mm::new(36.513_463_659_006_7),
            reference_radius: Mm::new(39.508_078_195_404_0),
            along_scale: 0.998_204_845_465_779,
            turn,
        })
        .unwrap()
    }

    fn cylinder(turn: Turn) -> RotaryWarp {
        RotaryWarp::new(WarpParts {
            design: Size::new(100.0, 60.0),
            top_radius: Mm::new(44.0),
            bottom_radius: Mm::new(44.0),
            reference_radius: Mm::new(44.0),
            along_scale: 1.0,
            turn,
        })
        .unwrap()
    }

    /// A grid of points over `size`, edges included.
    fn grid(size: Size, steps: u32) -> impl Iterator<Item = Point> {
        let (w, h) = (size.width.get(), size.height.get());
        (0..=steps).flat_map(move |row| {
            (0..=steps).map(move |column| {
                Point::new(
                    w * f64::from(column) / f64::from(steps),
                    h * f64::from(row) / f64::from(steps),
                )
            })
        })
    }

    #[test]
    fn the_cup_of_the_worked_example() {
        let warp = cup(Turn::None);
        // 60 x 401/384 = 62.65625 by 29 x 144/145 = 28.8.
        let size = warp.upright_size();
        assert!(close(size.width.get(), 62.656_25, 1e-12), "{size}");
        assert!(close(size.height.get(), 28.8, 1e-12), "{size}");
        assert_eq!(warp.output_size(), size);
        assert_eq!(warp.design_size(), Size::new(60.0, 29.0));
        assert!(close(warp.scale_at(0.0), 401.0 / 418.0, 1e-15));
        assert!(close(warp.scale_at(14.5), 1.0, 1e-15));
        assert!(close(warp.scale_at(29.0), 401.0 / 384.0, 1e-15));
        assert!(close(warp.widest_scale(), 401.0 / 384.0, 1e-15));
        assert!(close(warp.narrowest_scale(), 401.0 / 418.0, 1e-15));

        // The bottom row is the widest and fills the output.
        assert!(near(
            warp.output_point(Point::new(0.0, 29.0)),
            Point::new(0.0, 28.8),
            1e-12
        ));
        assert!(near(
            warp.output_point(Point::new(60.0, 29.0)),
            Point::new(62.656_25, 28.8),
            1e-12
        ));
        // The top row is drawn 60 x 401/418 = 57.5598 mm wide, centred.
        let top_left = warp.output_point(Point::new(0.0, 0.0));
        let top_right = warp.output_point(Point::new(60.0, 0.0));
        assert!(near(top_left, Point::new(2.548_220_693_779_9, 0.0), 1e-12));
        assert!(close(top_right.x - top_left.x, 57.559_808_612_440_2, 1e-12));
        assert!(close(top_left.x, 62.656_25 - top_right.x, 1e-12));
        // The centre line stays the centre line, and the middle row is drawn
        // at its own width.
        for y in [0.0, 7.0, 14.5, 29.0] {
            let centre = warp.output_point(Point::new(30.0, y));
            assert!(close(centre.x, 31.328_125, 1e-12), "{y}: {centre:?}");
        }
        let middle = warp.output_point(Point::new(60.0, 14.5)).x
            - warp.output_point(Point::new(0.0, 14.5)).x;
        assert!(close(middle, 60.0, 1e-12), "{middle}");
    }

    #[test]
    fn the_tumbler_of_the_worked_example() {
        let warp = tumbler(Turn::None);
        let size = warp.upright_size();
        assert!(close(size.width.get(), 86.561_118_527_376_2, 1e-9));
        assert!(close(size.height.get(), 99.820_484_546_577_9, 1e-9));
        assert!(close(warp.scale_at(0.0), 0.929_542_945_542_443, 1e-12));
        assert!(close(warp.scale_at(100.0), 1.082_013_981_592_20, 1e-12));
        assert!(close(warp.scale_at(30.0), 0.970_573_182_068_886, 1e-12));
        // The point 10 mm from the left and 30 mm down the design.
        let upright = warp.output_point(Point::new(10.0, 30.0));
        assert!(near(
            upright,
            Point::new(14.163_363_801_621_5, 29.946_145_363_973_4),
            1e-9
        ));

        // Turned for a tumbler whose top is at the right of the rotary: the
        // page is as wide as the design is tall, and the point is as far
        // from the right edge as it was from the top.
        let turned = tumbler(Turn::Clockwise);
        let page = turned.output_size();
        assert!(close(page.width.get(), 99.820_484_546_577_9, 1e-9));
        assert!(close(page.height.get(), 86.561_118_527_376_2, 1e-9));
        let point = turned.output_point(Point::new(10.0, 30.0));
        assert!(near(
            point,
            Point::new(69.874_339_182_604_5, 14.163_363_801_621_5),
            1e-9
        ));
        // And for one whose top is at the left.
        let other = tumbler(Turn::Counterclockwise).output_point(Point::new(10.0, 30.0));
        assert!(near(
            other,
            Point::new(29.946_145_363_973_4, 72.397_754_725_754_7),
            1e-9
        ));
    }

    /// Brief section 7: "Forward warp followed by inverse warp returns the
    /// original within a tenth of a pixel." The finest pixel Emberline
    /// offers is a thirtieth of a millimetre; these come back a million
    /// times closer than a tenth of that.
    #[test]
    fn the_two_directions_undo_each_other() {
        let finest = LineInterval::offered(300).unwrap().mm();
        let mut worst: f64 = 0.0;
        for turn in Turn::ALL {
            for warp in [cup(turn), tumbler(turn), cylinder(turn)] {
                for point in grid(warp.design_size(), 40) {
                    let back = warp.design_point(warp.output_point(point));
                    worst = worst.max(point.distance(back));
                }
                for point in grid(warp.output_size(), 40) {
                    let back = warp.output_point(warp.design_point(point));
                    worst = worst.max(point.distance(back));
                }
            }
        }
        assert!(worst < 1e-9, "{worst}");
        assert!(worst < finest / 10.0 * 1e-6, "{worst}");
    }

    #[test]
    fn every_point_of_the_design_has_its_place_in_the_output() {
        for turn in Turn::ALL {
            for warp in [cup(turn), tumbler(turn), cylinder(turn)] {
                let page = warp.output_size();
                for point in grid(warp.design_size(), 25) {
                    let placed = warp.output_point(point);
                    assert!(
                        placed.x >= -1e-9
                            && placed.y >= -1e-9
                            && placed.x <= page.width.get() + 1e-9
                            && placed.y <= page.height.get() + 1e-9,
                        "{turn:?}: {point:?} is drawn at {placed:?}, off the {page} page"
                    );
                }
            }
        }
    }

    /// The output of a tapered design is a trapezium in a rectangle: the
    /// corners beside its narrow end hold nothing of the design.
    #[test]
    fn the_corners_beside_the_narrow_rows_are_blank() {
        let warp = cup(Turn::None);
        // The top row is the narrow one here.
        let blank = warp.design_point(Point::new(0.5, 0.0));
        assert!(blank.x < 0.0, "{blank:?}");
        let blank = warp.design_point(Point::new(62.0, 0.0));
        assert!(blank.x > 60.0, "{blank:?}");
        // The same corners of the bottom row are the design's own corners.
        let corner = warp.design_point(Point::new(0.0, 28.8));
        assert!(near(corner, Point::new(0.0, 29.0), 1e-12), "{corner:?}");
        // Turned, the blank corners are at the end the top went to.
        let turned = cup(Turn::Clockwise);
        let page = turned.output_size();
        assert!(close(page.width.get(), 28.8, 1e-12), "{page}");
        assert!(close(page.height.get(), 62.656_25, 1e-12), "{page}");
        let blank = turned.design_point(Point::new(page.width.get(), 0.5));
        assert!(blank.x < 0.0, "{blank:?}");
    }

    /// Nothing folds over: a point further right or further down in the
    /// design is further right or further down in the output before it is
    /// turned.
    #[test]
    fn the_order_of_points_is_kept() {
        for warp in [cup(Turn::None), tumbler(Turn::None)] {
            let design = warp.design_size();
            let (w, h) = (design.width.get(), design.height.get());
            for row in 0..=20 {
                let y = h * f64::from(row) / 20.0;
                let mut previous = f64::NEG_INFINITY;
                for column in 0..=20 {
                    let x = w * f64::from(column) / 20.0;
                    let placed = warp.output_point(Point::new(x, y));
                    assert!(placed.x > previous);
                    previous = placed.x;
                }
            }
            let top = warp.output_point(Point::new(w / 3.0, 0.0)).y;
            let bottom = warp.output_point(Point::new(w / 3.0, h)).y;
            assert!(bottom > top);
        }
    }

    /// On a cylinder with its own diameter as the reference there is nothing
    /// to correct: the warp is the turn, to the last bit.
    #[test]
    fn a_cylinder_is_only_turned() {
        let page = Size::new(100.0, 60.0);
        for turn in Turn::ALL {
            let warp = cylinder(turn);
            assert_eq!(warp.upright_size(), page);
            assert_eq!(warp.output_size(), turn.turned(page));
            for point in [
                Point::new(0.1, 0.2),
                Point::new(33.3, 59.99),
                Point::new(100.0, 60.0),
                Point::new(-4.0, 71.5),
            ] {
                assert_eq!(warp.output_point(point), turn.apply(point, page));
                assert_eq!(warp.design_point(point), turn.undo(point, page));
            }
            assert_eq!(warp.is_identity(), turn == Turn::None);
        }
        // Not turned, it is the identity, and says so.
        let flat = Identity::new(page);
        let warp = cylinder(Turn::None);
        assert!(warp.is_identity());
        for point in grid(page, 7) {
            assert_eq!(warp.output_point(point), flat.output_point(point));
            assert_eq!(warp.design_point(point), flat.design_point(point));
        }
    }

    /// A cylinder engraved with another diameter typed into the control
    /// software comes out stretched all over by the same amount, so the
    /// output is drawn smaller by that amount.
    #[test]
    fn a_cylinder_with_another_reference_is_scaled_evenly() {
        let warp = RotaryWarp::new(WarpParts {
            design: Size::new(100.0, 60.0),
            top_radius: Mm::new(44.0),
            bottom_radius: Mm::new(44.0),
            reference_radius: Mm::new(40.0),
            along_scale: 1.0,
            turn: Turn::None,
        })
        .unwrap();
        assert!(!warp.is_identity());
        assert_eq!(warp.scale_at(0.0), 40.0 / 44.0);
        assert_eq!(warp.scale_at(60.0), 40.0 / 44.0);
        let size = warp.output_size();
        assert!(close(size.width.get(), 100.0 * 40.0 / 44.0, 1e-12));
        assert_eq!(size.height.get(), 60.0);
        let placed = warp.output_point(Point::new(55.0, 12.0));
        assert!(near(placed, Point::new(50.0, 12.0), 1e-12));
        assert!(near(
            warp.design_point(placed),
            Point::new(55.0, 12.0),
            1e-12
        ));
    }

    /// The surface's tilt shortens only the length along the object.
    #[test]
    fn a_tilted_surface_shortens_the_length_along_the_object() {
        let level = RotaryWarp::new(WarpParts {
            along_scale: 1.0,
            ..*cup(Turn::None).parts()
        })
        .unwrap();
        let tilted = cup(Turn::None);
        assert_eq!(level.upright_size().height.get(), 29.0);
        assert!(close(tilted.upright_size().height.get(), 28.8, 1e-12));
        assert_eq!(level.upright_size().width, tilted.upright_size().width);
        let point = Point::new(12.0, 20.0);
        let (a, b) = (level.output_point(point), tilted.output_point(point));
        assert_eq!(a.x, b.x);
        assert!(close(b.y, a.y * 144.0 / 145.0, 1e-12));
    }

    /// Both functions answer for any point and never panic. Past the point
    /// where the taper would close there is no surface, and the answer is
    /// not finite, which the trait says to treat as blank.
    #[test]
    fn any_point_is_answered() {
        for turn in Turn::ALL {
            let warp = cup(turn);
            for point in [
                Point::new(-1e6, -1e6),
                Point::new(1e6, 1e6),
                Point::new(0.0, 1e9),
                Point::new(f64::NAN, 3.0),
                Point::new(f64::INFINITY, f64::NEG_INFINITY),
            ] {
                let _ = warp.output_point(point);
                let _ = warp.design_point(point);
            }
            // The cup's radius falls by 3.4 mm in 29 mm of design, so it
            // would close 41.8 / 3.4 x 29 = 356.5 mm down the design.
            let closed = warp.output_point(Point::new(30.0, 400.0));
            assert!(!closed.is_finite(), "{turn:?}: {closed:?}");
            // Half a pixel off the page, as the last pixel of a raster can
            // be, the two are still inverses.
            let page = warp.output_size();
            let beyond = Point::new(page.width.get() + 0.02, page.height.get() + 0.02);
            let back = warp.output_point(warp.design_point(beyond));
            assert!(near(back, beyond, 1e-9), "{turn:?}: {back:?}");
        }
    }

    #[test]
    fn parts_that_make_no_sense_are_refused() {
        let good = *cup(Turn::None).parts();
        let fields = |parts: WarpParts| -> Vec<String> {
            RotaryWarp::new(parts)
                .unwrap_err()
                .problems()
                .iter()
                .map(|problem| problem.field.clone())
                .collect()
        };
        assert_eq!(
            fields(WarpParts {
                design: Size::new(0.0, f64::NAN),
                top_radius: Mm::new(-1.0),
                bottom_radius: Mm::new(f64::INFINITY),
                reference_radius: Mm::new(0.0),
                along_scale: 1.5,
                turn: Turn::None,
            }),
            [
                "design.width",
                "design.height",
                "top_radius",
                "bottom_radius",
                "reference_radius",
                "along_scale"
            ]
        );
        for along_scale in [0.0, -0.5, f64::NAN, 1.000_001] {
            assert_eq!(
                fields(WarpParts {
                    along_scale,
                    ..good
                }),
                ["along_scale"],
                "{along_scale}"
            );
        }
    }

    #[test]
    fn a_warp_can_be_shared_boxed_and_used_as_an_object() {
        fn assert_bounds<T: Send + Sync + Copy>() {}
        assert_bounds::<RotaryWarp>();
        let warp = tumbler(Turn::Clockwise);
        let boxed: Box<dyn Warp> = Box::new(warp);
        let point = Point::new(70.0, 30.0);
        assert_eq!(boxed.design_point(point), warp.design_point(point));
        assert_eq!(boxed.output_size(), warp.output_size());
        assert!(!boxed.is_identity());
    }
}
