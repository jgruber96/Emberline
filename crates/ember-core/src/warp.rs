//! The warp: how artwork has to be redrawn so that it engraves undistorted on
//! an object that is not flat.
//!
//! # Two pages
//!
//! - The **design** is the artwork as it should look on the object: flat and
//!   undistorted, in millimetres on the object's surface. Its page is the
//!   job's design size.
//! - The **output** is the artwork as the machine is given it: the raster or
//!   the paths in the file that xTool Studio opens, in that file's
//!   millimetres.
//!
//! On a flat job the two are the same thing. On a tapered tumbler turned by
//! the chuck they are not: every row turns through the same angle, so where
//! the tumbler is wider the laser's travel covers more of the surface, and
//! the output has to be drawn with each row scaled the other way (brief
//! section 4.4).
//!
//! # The function
//!
//! A [`Warp`] is the function **from a point of the output to the point of
//! the design that lands there**, both in millimetres, with the inverse
//! beside it. (Decision 16.8 called the output "the engraved result".)
//!
//! - A raster is made by asking, for the centre of each output pixel, which
//!   point of the design lands there, and sampling the picture at that
//!   point: [`Warp::design_point`]. That is `ember-photo`'s one resample, so
//!   a photo for a tapered tumbler is corrected in the same step that puts
//!   it on the machine grid, and nothing is resampled twice.
//! - Vector artwork is moved the other way, each point of the design to
//!   where it is drawn in the output: [`Warp::output_point`].
//!
//! `ember-geom` implements the trait for each correction it works out.
//! Nothing here knows about tumblers: this module pins the shape of the
//! function, so that the crate that makes a warp and the crates that apply
//! one need not know each other.
//!
//! ```
//! use ember_core::geometry::Size;
//! use ember_core::vector::Point;
//! use ember_core::warp::{Identity, Warp};
//!
//! // A flat job: the output is the design.
//! let flat = Identity::new(Size::new(100.0, 60.0));
//! assert_eq!(flat.output_size(), flat.design_size());
//! assert_eq!(flat.design_point(Point::new(12.5, 40.0)), Point::new(12.5, 40.0));
//! ```

use crate::geometry::Size;
use crate::vector::Point;

/// A function from a point of the output to the point of the design that
/// lands there, with its inverse and the sizes of the two pages. See the
/// [module documentation](self) for what the two pages are.
///
/// # What an implementation promises
///
/// - Both pages have their origin at the top-left corner, `x` to the right
///   and `y` down, in millimetres, like everything else in Emberline.
/// - [`Warp::design_point`] and [`Warp::output_point`] are inverses of each
///   other for every point of their pages, to well within a tenth of a
///   pixel (brief section 7 asks exactly that of a round trip).
/// - Every point of the design page has its place on the output page:
///   `output_point` of a point within [`Warp::design_size`] lies within
///   [`Warp::output_size`]. The other way need not hold: where the output
///   page is wider than the warped design, `design_point` returns a point
///   outside the design page, and whoever applies the warp leaves that part
///   of the output blank.
/// - The results are the same on every platform, so no implementation uses
///   the standard library's trigonometry or powers (see decision 10 in
///   `docs/decisions.md`; `libm` is there for this).
///
/// - **Both functions answer for any point, not only for points of their
///   pages**, and never panic. A raster's last pixels can have their
///   centres up to half a pixel outside the output page, because its size
///   is rounded to whole lines, and a filter may sample a little outside
///   the design. Outside the pages the two need not be inverses.
/// - Where nothing of the design lands, [`Warp::design_point`] returns a
///   point outside the design page. It may be far outside, or not finite
///   (where a cone comes to its point, say). Whoever applies the warp
///   treats every point that is not within the design page, a point that is
///   not finite included, as blank.
///
/// The trait can be used as an object: a function that applies a warp takes
/// `&dyn Warp`, or is generic over `W: Warp + ?Sized` where a call for every
/// pixel should cost nothing. A warp is `Send` and `Sync`, so that rows can
/// be resampled on several threads and the app can keep one between
/// commands; a warp is plain numbers, so this costs an implementation
/// nothing.
pub trait Warp: Send + Sync {
    /// The size of the design's page: the job's design size.
    fn design_size(&self) -> Size;

    /// The size of the output's page: what the raster or the SVG that goes
    /// to the machine measures. A raster for the machine has
    /// `interval.grid_size(warp.output_size())` pixels.
    fn output_size(&self) -> Size;

    /// The point of the design that lands at `output`, a point of the
    /// output page. It lies outside the design page where nothing of the
    /// design lands there.
    fn design_point(&self, output: Point) -> Point;

    /// Where `design`, a point of the design page, is drawn in the output:
    /// the inverse of [`Warp::design_point`].
    fn output_point(&self, design: Point) -> Point;

    /// Whether the warp changes nothing: the output is the design, point
    /// for point, on a page of the same size. Code that applies a warp may
    /// use this to skip the work, and must give the same result either way.
    fn is_identity(&self) -> bool {
        false
    }
}

/// The warp of a flat job: none. The output is the design.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Identity {
    size: Size,
}

impl Identity {
    /// The identity on a page of `size`, the job's design size.
    pub const fn new(size: Size) -> Self {
        Self { size }
    }
}

impl Warp for Identity {
    fn design_size(&self) -> Size {
        self.size
    }

    fn output_size(&self) -> Size {
        self.size
    }

    fn design_point(&self, output: Point) -> Point {
        output
    }

    fn output_point(&self, design: Point) -> Point {
        design
    }

    fn is_identity(&self) -> bool {
        true
    }
}

impl<W: Warp + ?Sized> Warp for &W {
    fn design_size(&self) -> Size {
        (**self).design_size()
    }

    fn output_size(&self) -> Size {
        (**self).output_size()
    }

    fn design_point(&self, output: Point) -> Point {
        (**self).design_point(output)
    }

    fn output_point(&self, design: Point) -> Point {
        (**self).output_point(design)
    }

    fn is_identity(&self) -> bool {
        (**self).is_identity()
    }
}

impl<W: Warp + ?Sized> Warp for Box<W> {
    fn design_size(&self) -> Size {
        (**self).design_size()
    }

    fn output_size(&self) -> Size {
        (**self).output_size()
    }

    fn design_point(&self, output: Point) -> Point {
        (**self).design_point(output)
    }

    fn output_point(&self, design: Point) -> Point {
        (**self).output_point(design)
    }

    fn is_identity(&self) -> bool {
        (**self).is_identity()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A warp of the kind geometry will make, written here only to exercise
    /// the trait: each row of the design is drawn wider or narrower about
    /// the page's centre line, by a factor that changes steadily from the
    /// top row to the bottom one.
    struct RowScale {
        design: Size,
        top: f64,
        bottom: f64,
    }

    impl RowScale {
        fn factor(&self, y: f64) -> f64 {
            let along = y / self.design.height.get();
            self.top + (self.bottom - self.top) * along
        }

        fn widest(&self) -> f64 {
            self.top.max(self.bottom)
        }
    }

    impl Warp for RowScale {
        fn design_size(&self) -> Size {
            self.design
        }

        fn output_size(&self) -> Size {
            Size::new(
                self.design.width.get() * self.widest(),
                self.design.height.get(),
            )
        }

        fn design_point(&self, output: Point) -> Point {
            let centre_out = self.output_size().width.get() / 2.0;
            let centre_in = self.design.width.get() / 2.0;
            Point::new(
                centre_in + (output.x - centre_out) / self.factor(output.y),
                output.y,
            )
        }

        fn output_point(&self, design: Point) -> Point {
            let centre_out = self.output_size().width.get() / 2.0;
            let centre_in = self.design.width.get() / 2.0;
            Point::new(
                centre_out + (design.x - centre_in) * self.factor(design.y),
                design.y,
            )
        }
    }

    fn row_scale() -> RowScale {
        RowScale {
            design: Size::new(80.0, 50.0),
            top: 1.0,
            bottom: 1.25,
        }
    }

    #[test]
    fn the_identity_changes_nothing() {
        let size = Size::new(100.0, 62.5);
        let flat = Identity::new(size);
        assert!(flat.is_identity());
        assert_eq!(flat.design_size(), size);
        assert_eq!(flat.output_size(), size);
        for point in [
            Point::new(0.0, 0.0),
            Point::new(100.0, 62.5),
            Point::new(33.3, 0.01),
            // A point off the page is not the identity's business to refuse.
            Point::new(-5.0, 700.0),
        ] {
            // Bit for bit: a flat job must come out the same whether or not
            // the code that made it went by way of a warp.
            assert_eq!(flat.design_point(point), point);
            assert_eq!(flat.output_point(point), point);
        }
    }

    #[test]
    fn a_warp_is_not_the_identity_unless_it_says_so() {
        assert!(!row_scale().is_identity());
    }

    #[test]
    fn the_two_directions_undo_each_other() {
        let warp = row_scale();
        let design = warp.design_size();
        for step_y in 0..=10 {
            for step_x in 0..=10 {
                let point = Point::new(
                    design.width.get() * f64::from(step_x) / 10.0,
                    design.height.get() * f64::from(step_y) / 10.0,
                );
                let back = warp.design_point(warp.output_point(point));
                assert!(
                    point.distance(back) < 1e-9,
                    "{point:?} came back as {back:?}"
                );
            }
        }
    }

    #[test]
    fn every_point_of_the_design_has_its_place_in_the_output() {
        let warp = row_scale();
        let (design, output) = (warp.design_size(), warp.output_size());
        assert_eq!(output, Size::new(100.0, 50.0));
        for corner in [
            Point::new(0.0, 0.0),
            Point::new(design.width.get(), 0.0),
            Point::new(0.0, design.height.get()),
            Point::new(design.width.get(), design.height.get()),
        ] {
            let placed = warp.output_point(corner);
            assert!((0.0..=output.width.get()).contains(&placed.x), "{placed:?}");
            assert!(
                (0.0..=output.height.get()).contains(&placed.y),
                "{placed:?}"
            );
        }
        // The top row is drawn narrower than the output page, so the corner
        // of the output there holds nothing of the design.
        let blank = warp.design_point(Point::new(0.0, 0.0));
        assert!(blank.x < 0.0, "{blank:?}");
    }

    /// Whoever applies a warp takes it by reference, boxed, or as an object,
    /// and gets the same function each way.
    #[test]
    fn a_warp_can_be_passed_by_reference_boxed_or_as_an_object() {
        fn through_generic<W: Warp + ?Sized>(warp: &W, point: Point) -> Point {
            warp.design_point(point)
        }
        fn through_object(warp: &dyn Warp, point: Point) -> Point {
            warp.design_point(point)
        }

        let warp = row_scale();
        let point = Point::new(70.0, 30.0);
        let expected = warp.design_point(point);

        assert_eq!(through_generic(&warp, point), expected);
        assert_eq!(through_object(&warp, point), expected);
        assert_eq!(through_generic(&&warp, point), expected);

        let boxed: Box<dyn Warp> = Box::new(row_scale());
        assert_eq!(through_generic(&boxed, point), expected);
        assert_eq!(through_object(boxed.as_ref(), point), expected);
        assert_eq!(boxed.output_size(), warp.output_size());
        assert_eq!(boxed.design_size(), warp.design_size());
        assert_eq!(boxed.output_point(point), warp.output_point(point));
        assert!(!boxed.is_identity());

        let flat = Identity::new(Size::new(10.0, 10.0));
        let boxed_flat: Box<dyn Warp> = Box::new(flat);
        assert!(boxed_flat.is_identity());
        // A reference to a warp is a warp, and answers as the warp does.
        let (flat_by_reference, warp_by_reference) = (&flat, &warp);
        assert!(<&Identity as Warp>::is_identity(&flat_by_reference));
        assert!(!<&RowScale as Warp>::is_identity(&warp_by_reference));
        assert_eq!(
            <&RowScale as Warp>::output_size(&warp_by_reference),
            warp.output_size()
        );
    }
}
