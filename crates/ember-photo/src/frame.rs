//! The frame: which part of the picture is engraved, turned which way, and
//! how it sits on the design page (brief section 4.2, "crop, rotate").
//!
//! Nothing here touches a pixel. A [`Frame`] only says where each point of
//! the design page falls in the picture, and the one resample
//! ([`crate::resample`]) reads the picture there. So a photo is cropped,
//! turned, sized and warped in a single step, and is never resampled twice.
//!
//! # In what order
//!
//! 1. **Turn.** The picture is turned clockwise by [`Frame::rotate_deg`]
//!    about its centre. What is then in view is the upright box that just
//!    holds the turned picture: for a quarter turn that is the picture on
//!    its side, and for any other angle a larger box with blank corners.
//! 2. **Crop.** [`Frame::crop_px`] is a rectangle of that view, in the
//!    picture's own pixels, measured from the view's top-left corner. Without
//!    one the whole view is kept.
//! 3. **Fit.** What is kept is laid on the design page as [`Frame::fit`]
//!    says.
//!
//! Wherever the page shows something outside the picture, nothing is
//! engraved.

use serde::{Deserialize, Serialize};

use ember_core::error::{Error, Problems, Result};
use ember_core::geometry::{PixelSize, Size};
use ember_core::units::Mm;
use ember_core::vector::Point;

/// How what is kept of the picture is laid on the design page when the two
/// are not the same shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// The whole of it is shown, as large as the page allows, centred. What
    /// is left of the page at two sides is not engraved.
    #[default]
    Contain,
    /// The page is filled, and what does not fit at two sides is cut off.
    Cover,
    /// The page is filled by stretching the picture out of shape.
    Stretch,
}

impl Fit {
    /// Every way of fitting.
    pub const ALL: [Fit; 3] = [Fit::Contain, Fit::Cover, Fit::Stretch];

    /// The name used in files and on the command line.
    pub const fn label(self) -> &'static str {
        match self {
            Fit::Contain => "contain",
            Fit::Cover => "cover",
            Fit::Stretch => "stretch",
        }
    }
}

/// A rectangle of the picture, in its own pixels. Fractions of a pixel are
/// allowed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Crop {
    /// The left edge, from the left edge of the view.
    pub x: f64,
    /// The top edge, from the top edge of the view.
    pub y: f64,
    /// How wide it is.
    pub width: f64,
    /// How high it is.
    pub height: f64,
}

/// Which part of the picture is engraved, turned which way, and how it sits
/// on the design page. See the [module documentation](self).
///
/// The default keeps the whole picture, upright, as large as the page
/// allows.
///
/// ```
/// use ember_core::geometry::PixelSize;
/// use ember_core::units::Mm;
/// use ember_photo::Frame;
///
/// // A 6000 x 4000 photo engraved 150 mm wide is 100 mm high.
/// let frame = Frame::default();
/// let design = frame.design_size_for_width(PixelSize::new(6000, 4000), Mm::new(150.0))?;
/// assert_eq!(design.height, Mm::new(100.0));
///
/// // Turned a quarter turn it is the other way up.
/// let turned = Frame { rotate_deg: 90.0, ..Frame::default() };
/// let design = turned.design_size_for_width(PixelSize::new(6000, 4000), Mm::new(100.0))?;
/// assert_eq!(design.height, Mm::new(150.0));
/// # Ok::<(), ember_core::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Frame {
    /// How far the picture is turned, clockwise, in degrees. Any angle; a
    /// whole number of quarter turns is exact.
    pub rotate_deg: f64,
    /// The part of the turned picture that is kept; `None` for all of it.
    pub crop_px: Option<Crop>,
    /// How that part is laid on the design page.
    pub fit: Fit,
}

/// The sine and cosine of an angle in degrees. A whole number of quarter
/// turns gives exactly 0, 1 and -1, so that a picture turned on its side is
/// still read pixel for pixel, and a screen laid along the scan lines lies
/// exactly along them.
pub(crate) fn sin_cos(degrees: f64) -> (f64, f64) {
    let wrapped = degrees.rem_euclid(360.0);
    if wrapped == 0.0 {
        (0.0, 1.0)
    } else if wrapped == 90.0 {
        (1.0, 0.0)
    } else if wrapped == 180.0 {
        (0.0, -1.0)
    } else if wrapped == 270.0 {
        (-1.0, 0.0)
    } else {
        let radians = wrapped.to_radians();
        (libm::sin(radians), libm::cos(radians))
    }
}

impl Frame {
    /// The size, in picture pixels, of the view of a picture of `source`
    /// pixels once it is turned: the upright box that just holds it.
    fn view_size(&self, source: PixelSize) -> (f64, f64) {
        let (sin, cos) = sin_cos(self.rotate_deg);
        let (width, height) = (f64::from(source.width), f64::from(source.height));
        (
            width * cos.abs() + height * sin.abs(),
            width * sin.abs() + height * cos.abs(),
        )
    }

    /// The size, in picture pixels, of what is kept of a picture of `source`
    /// pixels: the crop if there is one, otherwise the whole turned picture.
    pub fn kept_size(&self, source: PixelSize) -> (f64, f64) {
        match self.crop_px {
            Some(crop) => (crop.width, crop.height),
            None => self.view_size(source),
        }
    }

    /// Checks the frame against a picture of `source` pixels, listing every
    /// problem found.
    pub fn validate(&self, source: PixelSize) -> Result<()> {
        let mut problems = Problems::new();
        self.collect(source, &mut problems);
        problems.finish("frame")
    }

    pub(crate) fn collect(&self, source: PixelSize, problems: &mut Problems) {
        problems.require(
            self.rotate_deg.is_finite(),
            "rotate_deg",
            "must be a number of degrees",
        );
        let Some(crop) = self.crop_px else { return };
        problems.scope("crop_px", |p| {
            let finite = crop.x.is_finite() && crop.y.is_finite();
            p.require(crop.x.is_finite(), "x", "must be a number of pixels");
            p.require(crop.y.is_finite(), "y", "must be a number of pixels");
            p.require_positive("width", crop.width);
            p.require_positive("height", crop.height);
            let sized = crop.width.is_finite()
                && crop.width > 0.0
                && crop.height.is_finite()
                && crop.height > 0.0;
            if finite && sized && self.rotate_deg.is_finite() {
                let (width, height) = self.view_size(source);
                let overlaps = crop.x < width
                    && crop.x + crop.width > 0.0
                    && crop.y < height
                    && crop.y + crop.height > 0.0;
                p.require(
                    overlaps,
                    "",
                    format!("lies outside the picture, which is {width} x {height} px once turned"),
                );
            }
        });
    }

    /// The design size that shows what is kept of a picture of `source`
    /// pixels undistorted at `width`: the height follows from its shape.
    pub fn design_size_for_width(&self, source: PixelSize, width: Mm) -> Result<Size> {
        self.validate(source)?;
        if !(width.is_finite() && width.get() > 0.0) {
            return Err(Error::invalid(
                "design size",
                "width",
                "must be greater than zero",
            ));
        }
        let (kept_width, kept_height) = self.kept_size(source);
        Ok(Size {
            width,
            height: width * (kept_height / kept_width),
        })
    }

    /// The design size that shows what is kept of a picture of `source`
    /// pixels undistorted at `height`: the width follows from its shape.
    pub fn design_size_for_height(&self, source: PixelSize, height: Mm) -> Result<Size> {
        self.validate(source)?;
        if !(height.is_finite() && height.get() > 0.0) {
            return Err(Error::invalid(
                "design size",
                "height",
                "must be greater than zero",
            ));
        }
        let (kept_width, kept_height) = self.kept_size(source);
        Ok(Size {
            width: height * (kept_width / kept_height),
            height,
        })
    }
}

/// Whether `value` lies from `low` to `high`, give or take the last bits of
/// the arithmetic that led to it: a pixel whose centre is on the very edge
/// of the page is on the page.
fn within(value: f64, low: f64, high: f64) -> bool {
    let give = 1e-9 * (high - low).abs().max(1.0);
    value >= low - give && value <= high + give
}

/// Where each point of the design page falls in the picture: a [`Frame`]
/// worked out for one picture and one page.
///
/// The way from the page to the picture is in two steps. From the page, in
/// millimetres, to the *view* (the turned picture, in picture pixels) is a
/// scale about the two centres. From the view to the picture is the turn
/// undone.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Placement {
    /// Picture pixels per millimetre of the page, across and down.
    scale: [f64; 2],
    /// The centre of the page, in millimetres.
    page_centre: [f64; 2],
    /// The size of the page, in millimetres.
    page: [f64; 2],
    /// The centre of what is kept, in the view.
    kept_centre: [f64; 2],
    /// What is kept, in the view: left, top, right, bottom.
    kept: [f64; 4],
    /// The centre of the view.
    view_centre: [f64; 2],
    /// The centre of the picture.
    picture_centre: [f64; 2],
    /// The size of the picture in pixels.
    picture: [f64; 2],
    /// The sine and cosine of the clockwise turn.
    sin: f64,
    cos: f64,
}

impl Placement {
    /// The placement of `frame` for a picture of `source` pixels on a page
    /// of `design` millimetres.
    pub(crate) fn new(frame: &Frame, source: PixelSize, design: Size) -> Result<Self> {
        frame.validate(source)?;
        if !design.is_positive() {
            return Err(Error::invalid(
                "design size",
                "",
                "both dimensions must be greater than zero",
            ));
        }
        let (sin, cos) = sin_cos(frame.rotate_deg);
        let (view_width, view_height) = frame.view_size(source);
        let kept = match frame.crop_px {
            Some(crop) => [crop.x, crop.y, crop.x + crop.width, crop.y + crop.height],
            None => [0.0, 0.0, view_width, view_height],
        };
        let (kept_width, kept_height) = (kept[2] - kept[0], kept[3] - kept[1]);
        let (page_width, page_height) = (design.width.get(), design.height.get());
        let (across, down) = (kept_width / page_width, kept_height / page_height);
        let scale = match frame.fit {
            Fit::Stretch => [across, down],
            Fit::Contain => [across.max(down); 2],
            Fit::Cover => [across.min(down); 2],
        };
        Ok(Self {
            scale,
            page_centre: [page_width / 2.0, page_height / 2.0],
            page: [page_width, page_height],
            kept_centre: [(kept[0] + kept[2]) / 2.0, (kept[1] + kept[3]) / 2.0],
            kept,
            view_centre: [view_width / 2.0, view_height / 2.0],
            picture_centre: [
                f64::from(source.width) / 2.0,
                f64::from(source.height) / 2.0,
            ],
            picture: [f64::from(source.width), f64::from(source.height)],
            sin,
            cos,
        })
    }

    /// Where coordinate `axis` (0 across, 1 down) of a point of the page
    /// falls in the view, or `None` if it is off the page or outside what is
    /// kept.
    fn view(&self, axis: usize, design: f64) -> Option<f64> {
        if !(design.is_finite() && within(design, 0.0, self.page[axis])) {
            return None;
        }
        let view = self.kept_centre[axis] + self.scale[axis] * (design - self.page_centre[axis]);
        within(view, self.kept[axis], self.kept[axis + 2]).then_some(view)
    }

    /// The point of the picture, in pixels from its top-left corner, that a
    /// point of the page shows; `None` where it shows nothing: off the page,
    /// outside what is kept, or outside the picture.
    pub(crate) fn locate(&self, design: Point) -> Option<(f64, f64)> {
        let across = self.view(0, design.x)? - self.view_centre[0];
        let down = self.view(1, design.y)? - self.view_centre[1];
        // The turn undone: the view is the picture turned clockwise.
        let x = self.picture_centre[0] + (self.cos * across + self.sin * down);
        let y = self.picture_centre[1] + (self.cos * down - self.sin * across);
        (within(x, 0.0, self.picture[0]) && within(y, 0.0, self.picture[1])).then_some((x, y))
    }

    /// How fast the point of the picture moves as the point of the page
    /// does, in pixels per millimetre: `[x by x, x by y, y by x, y by y]`.
    pub(crate) fn rate(&self) -> [f64; 4] {
        [
            self.cos * self.scale[0],
            self.sin * self.scale[1],
            -self.sin * self.scale[0],
            self.cos * self.scale[1],
        ]
    }

    /// Whether the picture is upright or on its side on the page, so that
    /// each of its two directions follows one direction of the page alone.
    /// If so, which direction of the picture (0 across, 1 down) the page's
    /// across direction moves along.
    pub(crate) fn straight(&self) -> Option<usize> {
        if self.sin == 0.0 {
            Some(0)
        } else if self.cos == 0.0 {
            Some(1)
        } else {
            None
        }
    }

    /// For a placement that is [`straight`](Self::straight): where
    /// coordinate `axis` of a point of the page falls along the one
    /// direction of the picture that it moves, exactly as
    /// [`locate`](Self::locate) would place it; `None` where it shows
    /// nothing.
    pub(crate) fn locate_along(&self, axis: usize, design: f64) -> Option<f64> {
        let offset = self.view(axis, design)? - self.view_centre[axis];
        // The same sums as in `locate`, with nothing from the other
        // direction: there its part is multiplied by a sine or cosine that
        // is exactly zero.
        let (along, position) = match (axis, self.sin == 0.0) {
            (0, true) => (
                0,
                self.picture_centre[0] + (self.cos * offset + self.sin * 0.0),
            ),
            (0, false) => (
                1,
                self.picture_centre[1] + (self.cos * 0.0 - self.sin * offset),
            ),
            (_, true) => (
                1,
                self.picture_centre[1] + (self.cos * offset - self.sin * 0.0),
            ),
            (_, false) => (
                0,
                self.picture_centre[0] + (self.cos * 0.0 + self.sin * offset),
            ),
        };
        within(position, 0.0, self.picture[along]).then_some(position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn located(placement: &Placement, x: f64, y: f64) -> (f64, f64) {
        placement
            .locate(Point::new(x, y))
            .unwrap_or_else(|| panic!("({x}, {y}) shows nothing"))
    }

    #[test]
    fn quarter_turns_are_exact() {
        assert_eq!(sin_cos(0.0), (0.0, 1.0));
        assert_eq!(sin_cos(90.0), (1.0, 0.0));
        assert_eq!(sin_cos(180.0), (0.0, -1.0));
        assert_eq!(sin_cos(270.0), (-1.0, 0.0));
        assert_eq!(sin_cos(-90.0), (-1.0, 0.0));
        assert_eq!(sin_cos(360.0), (0.0, 1.0));
        assert_eq!(sin_cos(-720.0), (0.0, 1.0));
        let (sin, cos) = sin_cos(30.0);
        assert!(close(sin, 0.5) && close(cos, 3.0_f64.sqrt() / 2.0));
    }

    #[test]
    fn the_whole_picture_fills_a_page_of_its_own_shape() {
        let placement = Placement::new(
            &Frame::default(),
            PixelSize::new(600, 400),
            Size::new(150.0, 100.0),
        )
        .unwrap();
        assert_eq!(located(&placement, 0.0, 0.0), (0.0, 0.0));
        assert_eq!(located(&placement, 150.0, 100.0), (600.0, 400.0));
        assert_eq!(located(&placement, 75.0, 50.0), (300.0, 200.0));
        assert_eq!(placement.rate(), [4.0, 0.0, -0.0, 4.0]);
        assert_eq!(placement.straight(), Some(0));
        // Off the page shows nothing; a point that is not a number neither.
        assert_eq!(placement.locate(Point::new(-0.1, 50.0)), None);
        assert_eq!(placement.locate(Point::new(75.0, 100.1)), None);
        assert_eq!(placement.locate(Point::new(f64::NAN, 50.0)), None);
        assert_eq!(placement.locate(Point::new(75.0, f64::INFINITY)), None);
    }

    #[test]
    fn the_edge_of_the_page_is_on_the_page() {
        let placement = Placement::new(
            &Frame::default(),
            PixelSize::new(1250, 782),
            Size::new(100.0, 62.56),
        )
        .unwrap();
        // The centre of the last row of a raster can land on the edge, a
        // last bit past it.
        let edge = 782.0 * 0.08;
        assert!(placement.locate(Point::new(50.0, edge)).is_some());
        assert!(placement.locate(Point::new(50.0, edge + 1e-12)).is_some());
        assert!(placement.locate(Point::new(50.0, edge + 1e-6)).is_none());
    }

    #[test]
    fn a_quarter_turn_puts_the_picture_on_its_side() {
        // 600 wide and 400 high; turned clockwise it is 400 wide and 600
        // high, and its left edge is the old bottom edge.
        let frame = Frame {
            rotate_deg: 90.0,
            ..Frame::default()
        };
        let source = PixelSize::new(600, 400);
        assert_eq!(frame.kept_size(source), (400.0, 600.0));
        let placement = Placement::new(&frame, source, Size::new(100.0, 150.0)).unwrap();
        assert_eq!(placement.straight(), Some(1));
        // Top-left of the page: bottom-left of the picture.
        assert_eq!(located(&placement, 0.0, 0.0), (0.0, 400.0));
        // Top-right of the page: top-left of the picture.
        assert_eq!(located(&placement, 100.0, 0.0), (0.0, 0.0));
        // Bottom-left of the page: bottom-right of the picture.
        assert_eq!(located(&placement, 0.0, 150.0), (600.0, 400.0));
        assert_eq!(located(&placement, 100.0, 150.0), (600.0, 0.0));

        // A half turn: upside down.
        let frame = Frame {
            rotate_deg: 180.0,
            ..Frame::default()
        };
        let placement = Placement::new(&frame, source, Size::new(150.0, 100.0)).unwrap();
        assert_eq!(located(&placement, 0.0, 0.0), (600.0, 400.0));
        assert_eq!(located(&placement, 150.0, 100.0), (0.0, 0.0));

        // Three quarters clockwise is a quarter anticlockwise.
        for degrees in [270.0, -90.0] {
            let frame = Frame {
                rotate_deg: degrees,
                ..Frame::default()
            };
            let placement = Placement::new(&frame, source, Size::new(100.0, 150.0)).unwrap();
            assert_eq!(located(&placement, 0.0, 0.0), (600.0, 0.0));
            assert_eq!(located(&placement, 100.0, 150.0), (0.0, 400.0));
        }
    }

    #[test]
    fn any_other_angle_leaves_blank_corners() {
        let frame = Frame {
            rotate_deg: 45.0,
            ..Frame::default()
        };
        let source = PixelSize::new(400, 400);
        let (width, height) = frame.kept_size(source);
        let diagonal = 400.0 * 2.0_f64.sqrt();
        assert!(close(width, diagonal) && close(height, diagonal));
        let placement = Placement::new(&frame, source, Size::new(100.0, 100.0)).unwrap();
        assert_eq!(placement.straight(), None);
        // The middle of the page is the middle of the picture.
        let (x, y) = located(&placement, 50.0, 50.0);
        assert!(close(x, 200.0) && close(y, 200.0));
        // The corners of the page show nothing.
        assert_eq!(placement.locate(Point::new(1.0, 1.0)), None);
        assert_eq!(placement.locate(Point::new(99.0, 99.0)), None);
        // The middle of the top edge is the picture's top-left corner
        // turned to the top... which a clockwise turn brings from the left.
        let (x, y) = located(&placement, 50.0, 0.0);
        assert!(close(x, 0.0) && close(y, 0.0), "({x}, {y})");
        // And the middle of the right edge is the old top-right corner.
        let (x, y) = located(&placement, 100.0, 50.0);
        assert!(close(x, 400.0) && close(y, 0.0), "({x}, {y})");
    }

    #[test]
    fn a_crop_is_a_rectangle_of_the_turned_picture() {
        let frame = Frame {
            crop_px: Some(Crop {
                x: 100.0,
                y: 50.0,
                width: 200.0,
                height: 100.0,
            }),
            ..Frame::default()
        };
        let source = PixelSize::new(600, 400);
        assert_eq!(frame.kept_size(source), (200.0, 100.0));
        let placement = Placement::new(&frame, source, Size::new(80.0, 40.0)).unwrap();
        assert_eq!(located(&placement, 0.0, 0.0), (100.0, 50.0));
        assert_eq!(located(&placement, 80.0, 40.0), (300.0, 150.0));

        // After a quarter turn the crop is measured in the turned picture.
        let turned = Frame {
            rotate_deg: 90.0,
            ..frame
        };
        let placement = Placement::new(&turned, source, Size::new(80.0, 40.0)).unwrap();
        // The view is 400 wide and 600 high. Its point (100, 50) is the
        // picture's point (50, 300): 50 from its left, 100 up from its
        // bottom edge.
        assert_eq!(located(&placement, 0.0, 0.0), (50.0, 300.0));
    }

    #[test]
    fn a_crop_may_reach_past_the_picture_and_shows_nothing_there() {
        let frame = Frame {
            crop_px: Some(Crop {
                x: -100.0,
                y: 0.0,
                width: 400.0,
                height: 200.0,
            }),
            ..Frame::default()
        };
        let placement =
            Placement::new(&frame, PixelSize::new(600, 400), Size::new(40.0, 20.0)).unwrap();
        assert_eq!(placement.locate(Point::new(5.0, 10.0)), None);
        assert_eq!(located(&placement, 10.0, 10.0), (0.0, 100.0));
    }

    #[test]
    fn the_three_fits() {
        let source = PixelSize::new(600, 400);
        let page = Size::new(100.0, 100.0);
        let fit = |fit| {
            Placement::new(
                &Frame {
                    fit,
                    ..Frame::default()
                },
                source,
                page,
            )
            .unwrap()
        };

        // Contain: the picture is 100 mm wide and 66.67 high, centred, with
        // a blank strip above and below.
        let contain = fit(Fit::Contain);
        assert_eq!(contain.rate()[0], 6.0);
        assert_eq!(contain.rate()[3], 6.0);
        assert_eq!(contain.locate(Point::new(50.0, 10.0)), None);
        assert_eq!(contain.locate(Point::new(50.0, 90.0)), None);
        let (x, y) = located(&contain, 0.0, 50.0);
        assert!(close(x, 0.0) && close(y, 200.0));
        let (_, y) = located(&contain, 0.0, 50.0 - 100.0 / 3.0);
        assert!(close(y, 0.0));

        // Cover: the page is filled, and 100 px are lost at each side.
        let cover = fit(Fit::Cover);
        assert_eq!(cover.rate()[0], 4.0);
        let (x, y) = located(&cover, 0.0, 0.0);
        assert!(close(x, 100.0) && close(y, 0.0));
        let (x, y) = located(&cover, 100.0, 100.0);
        assert!(close(x, 500.0) && close(y, 400.0));

        // Stretch: corner to corner, out of shape.
        let stretch = fit(Fit::Stretch);
        assert_eq!(stretch.rate(), [6.0, 0.0, -0.0, 4.0]);
        assert_eq!(located(&stretch, 100.0, 100.0), (600.0, 400.0));
    }

    #[test]
    fn a_straight_placement_places_each_direction_as_the_whole_does() {
        let source = PixelSize::new(613, 407);
        let page = Size::new(97.3, 64.6);
        let crop = Crop {
            x: 11.25,
            y: 7.5,
            width: 300.0,
            height: 199.0,
        };
        for degrees in [0.0, 90.0, 180.0, 270.0] {
            for fit in Fit::ALL {
                let frame = Frame {
                    rotate_deg: degrees,
                    crop_px: Some(crop),
                    fit,
                };
                let placement = Placement::new(&frame, source, page).unwrap();
                let along = placement.straight().expect("a quarter turn is straight");
                for step_x in 0..=40 {
                    for step_y in 0..=40 {
                        let (x, y) = (
                            page.width.get() * f64::from(step_x) / 40.0,
                            page.height.get() * f64::from(step_y) / 40.0,
                        );
                        let whole = placement.locate(Point::new(x, y));
                        let first = placement.locate_along(0, x);
                        let second = placement.locate_along(1, y);
                        let split = match (first, second) {
                            (Some(first), Some(second)) if along == 0 => Some((first, second)),
                            (Some(first), Some(second)) => Some((second, first)),
                            _ => None,
                        };
                        // Bit for bit: the resample relies on it.
                        assert_eq!(whole, split, "{degrees} degrees, {fit:?}, ({x}, {y})");
                    }
                }
            }
        }
    }

    #[test]
    fn the_design_size_follows_the_shape_of_what_is_kept() {
        let source = PixelSize::new(6000, 4000);
        let frame = Frame::default();
        let size = frame.design_size_for_width(source, Mm::new(150.0)).unwrap();
        assert_eq!(size, Size::new(150.0, 100.0));
        let size = frame
            .design_size_for_height(source, Mm::new(100.0))
            .unwrap();
        assert_eq!(size, Size::new(150.0, 100.0));

        let cropped = Frame {
            crop_px: Some(Crop {
                x: 0.0,
                y: 0.0,
                width: 1000.0,
                height: 1000.0,
            }),
            ..frame
        };
        let size = cropped
            .design_size_for_width(source, Mm::new(80.0))
            .unwrap();
        assert_eq!(size, Size::new(80.0, 80.0));

        for bad in [0.0, -5.0, f64::NAN, f64::INFINITY] {
            assert!(frame.design_size_for_width(source, Mm::new(bad)).is_err());
            assert!(frame.design_size_for_height(source, Mm::new(bad)).is_err());
        }
    }

    #[test]
    fn a_frame_that_cannot_be_used_is_refused_with_every_problem() {
        let source = PixelSize::new(600, 400);
        let frame = Frame {
            rotate_deg: f64::NAN,
            crop_px: Some(Crop {
                x: f64::INFINITY,
                y: 0.0,
                width: 0.0,
                height: -1.0,
            }),
            fit: Fit::Contain,
        };
        let error = frame.validate(source).unwrap_err();
        let fields: Vec<&str> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(
            fields,
            ["rotate_deg", "crop_px.x", "crop_px.width", "crop_px.height"]
        );

        // A crop that misses the picture altogether.
        let outside = Frame {
            crop_px: Some(Crop {
                x: 700.0,
                y: 0.0,
                width: 50.0,
                height: 50.0,
            }),
            ..Frame::default()
        };
        let error = outside.validate(source).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("crop_px: lies outside the picture, which is 600 x 400 px once turned"),
            "{error}"
        );
        assert!(Placement::new(&outside, source, Size::new(10.0, 10.0)).is_err());
        // A page with no size.
        assert!(Placement::new(&Frame::default(), source, Size::new(0.0, 10.0)).is_err());
    }

    #[test]
    fn json_shape_is_stable() {
        let frame = Frame {
            rotate_deg: 90.0,
            crop_px: Some(Crop {
                x: 1.0,
                y: 2.0,
                width: 30.0,
                height: 40.0,
            }),
            fit: Fit::Cover,
        };
        let text = serde_json::to_string(&frame).unwrap();
        assert_eq!(
            text,
            r#"{"rotate_deg":90.0,"crop_px":{"x":1.0,"y":2.0,"width":30.0,"height":40.0},"fit":"cover"}"#
        );
        assert_eq!(serde_json::from_str::<Frame>(&text).unwrap(), frame);
        // Everything has a default, and an unknown key is refused.
        assert_eq!(
            serde_json::from_str::<Frame>("{}").unwrap(),
            Frame::default()
        );
        assert_eq!(
            serde_json::to_string(&Frame::default()).unwrap(),
            r#"{"rotate_deg":0.0,"crop_px":null,"fit":"contain"}"#
        );
        assert!(serde_json::from_str::<Frame>(r#"{"rotate":90.0}"#).is_err());
        assert!(serde_json::from_str::<Frame>(r#"{"crop_px":{"x":0.0}}"#).is_err());
        for fit in Fit::ALL {
            let text = format!("\"{}\"", fit.label());
            assert_eq!(serde_json::from_str::<Fit>(&text).unwrap(), fit);
        }
    }
}
