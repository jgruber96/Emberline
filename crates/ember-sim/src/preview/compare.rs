//! Two previews side by side: the data for comparing two dither methods or
//! two line intervals (brief section 4.5).
//!
//! The two outputs are previewed over the same part of the material at the
//! same scale, so that a point of one picture is the same point of the
//! other, whatever the pixel sizes of the two rasters.

use ember_core::error::Result;
use ember_core::geometry::Size;
use ember_core::raster::{BurnRaster, Raster, RgbImage};

use super::{BurnOptions, Preview, View, render_burn};

/// Two previews of the same area at the same scale.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    /// The preview of the first output.
    pub first: Preview,
    /// The preview of the second output.
    pub second: Preview,
}

impl Comparison {
    /// The share of the surface each output marks: first, then second.
    pub fn mean_marks(&self) -> [f64; 2] {
        [self.first.mean_mark(), self.second.mean_mark()]
    }

    /// How far apart the two are, pixel for pixel: the mean of the
    /// difference between their marks, without its sign. 0 for two
    /// pictures that are the same; 1 for a blank one and a solid one.
    pub fn mean_difference(&self) -> f64 {
        let (first, second) = (self.first.mark.as_slice(), self.second.mark.as_slice());
        let sum: f64 = first
            .iter()
            .zip(second)
            .map(|(a, b)| f64::from((a - b).abs()))
            .sum();
        sum / first.len() as f64
    }
}

/// Previews two rasters over the same area at the same scale: the larger of
/// the two sizes each way, from the top-left corner, `width_px` pixels
/// across.
///
/// The two may differ in anything: dither, line interval, size. Each is
/// drawn with its own options, since a tone curve belongs to the interval
/// it was measured at.
pub fn compare(
    first: &BurnRaster,
    first_options: &BurnOptions<'_>,
    second: &BurnRaster,
    second_options: &BurnOptions<'_>,
    width_px: u32,
) -> Result<Comparison> {
    let (a, b) = (first.physical_size(), second.physical_size());
    let page = Size {
        width: a.width.max(b.width),
        height: a.height.max(b.height),
    };
    let view = View::across(page, width_px)?;
    Ok(Comparison {
        first: render_burn(first, first_options, &view)?,
        second: render_burn(second, second_options, &view)?,
    })
}

/// The two pictures of a comparison in one, the first on the left, with a
/// gap of `gap_px` pixels in the colour `gap` between them.
pub fn side_by_side(comparison: &Comparison, gap_px: u32, gap: [u8; 3]) -> Result<RgbImage> {
    let (left, right) = (&comparison.first.image, &comparison.second.image);
    let (width, height) = (left.width(), left.height());
    let total = u64::from(width) * 2 + u64::from(gap_px);
    let total = u32::try_from(total).map_err(|_| {
        ember_core::error::Error::invalid("comparison", "gap", "the picture would be too wide")
    })?;
    Raster::from_fn(total, height, |x, y| {
        if x < width {
            left[(x, y)]
        } else if x < width + gap_px {
            gap
        } else {
            right[(x - width - gap_px, y)]
        }
    })
}
