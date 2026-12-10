//! Shared by this crate's tests: warps of the kind geometry will make, and
//! small helpers.

use ember_core::geometry::Size;
use ember_core::units::LineInterval;
use ember_core::vector::Point;
use ember_core::warp::{Identity, Warp};

/// One of the intervals Emberline offers.
pub(crate) fn interval(lines_per_cm: u32) -> LineInterval {
    LineInterval::offered(lines_per_cm).expect("the test asks for an offered interval")
}

/// A warp that changes nothing and does not say so: what a tumbler with no
/// taper would give. Whoever applies a warp must give the same result for it
/// as for the identity that owns up to being one.
pub(crate) struct Unsaid(pub Identity);

impl Warp for Unsaid {
    fn design_size(&self) -> Size {
        self.0.design_size()
    }

    fn output_size(&self) -> Size {
        self.0.output_size()
    }

    fn design_point(&self, output: Point) -> Point {
        self.0.design_point(output)
    }

    fn output_point(&self, design: Point) -> Point {
        self.0.output_point(design)
    }
}

/// A warp of the kind a tapered tumbler held by the chuck needs: each row of
/// the design is drawn wider or narrower about the page's centre line, by a
/// factor that changes steadily from the top row to the bottom one.
pub(crate) struct RowScale {
    pub design: Size,
    pub top: f64,
    pub bottom: f64,
}

impl RowScale {
    pub(crate) fn factor(&self, y: f64) -> f64 {
        let along = y / self.design.height.get();
        self.top + (self.bottom - self.top) * along
    }
}

impl Warp for RowScale {
    fn design_size(&self) -> Size {
        self.design
    }

    fn output_size(&self) -> Size {
        Size::new(
            self.design.width.get() * self.top.max(self.bottom),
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

/// A warp that runs wild: it has no answer for the left part of the page,
/// and sends the bottom rows nowhere near the design.
pub(crate) struct Wild(pub Size);

impl Warp for Wild {
    fn design_size(&self) -> Size {
        self.0
    }

    fn output_size(&self) -> Size {
        self.0
    }

    fn design_point(&self, output: Point) -> Point {
        if output.x < self.0.width.get() * 0.25 {
            Point::new(f64::NAN, f64::INFINITY)
        } else if output.y > self.0.height.get() * 0.75 {
            Point::new(output.x * 1e12, -output.y * 1e12)
        } else {
            output
        }
    }

    fn output_point(&self, design: Point) -> Point {
        design
    }
}
