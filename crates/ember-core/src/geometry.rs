//! Sizes: physical ones in millimetres and raster ones in whole pixels.
//!
//! Path geometry (points, curves) lives in [`crate::vector`], which uses bare
//! `f64` millimetres for the bulk coordinate data.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::Problems;
use crate::units::Mm;

/// A physical width and height in millimetres.
///
/// In JSON it is `{ "width": 498.0, "height": 319.0 }`, under a key that ends
/// in `_mm`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size {
    /// Extent along X.
    pub width: Mm,
    /// Extent along Y.
    pub height: Mm,
}

impl Size {
    /// A size from bare millimetre values.
    pub const fn new(width_mm: f64, height_mm: f64) -> Self {
        Self {
            width: Mm::new(width_mm),
            height: Mm::new(height_mm),
        }
    }

    /// Whether both dimensions are finite and greater than zero.
    pub fn is_positive(self) -> bool {
        let ok = |length: Mm| length.is_finite() && length.get() > 0.0;
        ok(self.width) && ok(self.height)
    }

    /// Records a problem for each dimension that is not finite and positive.
    pub(crate) fn collect(self, problems: &mut Problems) {
        problems.require_positive("width", self.width.get());
        problems.require_positive("height", self.height.get());
    }
}

/// `498 x 319 mm`; the formatter's precision applies to both numbers.
impl fmt::Display for Size {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.width.get(), f)?;
        f.write_str(" x ")?;
        fmt::Display::fmt(&self.height.get(), f)?;
        f.write_str(" mm")
    }
}

/// The dimensions of a raster in whole pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PixelSize {
    /// Pixels per row.
    pub width: u32,
    /// Number of rows.
    pub height: u32,
}

impl PixelSize {
    /// A size of `width` by `height` pixels.
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// Total number of pixels. A `u64` because a 45-megapixel image is routine
    /// here and two `u32` dimensions can multiply past `u32::MAX`.
    pub const fn pixel_count(self) -> u64 {
        self.width as u64 * self.height as u64
    }
}

/// `1250 x 800 px`.
impl fmt::Display for PixelSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} x {} px", self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_basics() {
        let size = Size::new(498.0, 319.0);
        assert_eq!(size.width, Mm::new(498.0));
        assert!(size.is_positive());
        assert!(!Size::new(0.0, 10.0).is_positive());
        assert!(!Size::new(10.0, -1.0).is_positive());
        assert!(!Size::new(f64::NAN, 10.0).is_positive());
        assert!(!Size::new(10.0, f64::INFINITY).is_positive());
        assert_eq!(size.to_string(), "498 x 319 mm");
        assert_eq!(format!("{:.1}", Size::new(100.0, 62.48)), "100.0 x 62.5 mm");
    }

    #[test]
    fn size_json_shape() {
        let json = serde_json::to_string(&Size::new(498.0, 319.0)).unwrap();
        assert_eq!(json, r#"{"width":498.0,"height":319.0}"#);
        assert_eq!(
            serde_json::from_str::<Size>(&json).unwrap(),
            Size::new(498.0, 319.0)
        );
        assert!(serde_json::from_str::<Size>(r#"{"width":1.0,"height":2.0,"depth":3.0}"#).is_err());
    }

    #[test]
    fn collect_reports_each_bad_dimension() {
        let mut problems = Problems::new();
        Size::new(0.0, f64::NAN).collect(&mut problems);
        let error = problems.finish("size").unwrap_err();
        assert_eq!(error.problems().len(), 2);
    }

    #[test]
    fn pixel_size_counts_past_u32() {
        let size = PixelSize::new(100_000, 100_000);
        assert_eq!(size.pixel_count(), 10_000_000_000);
        assert_eq!(PixelSize::new(1250, 800).to_string(), "1250 x 800 px");
    }
}
