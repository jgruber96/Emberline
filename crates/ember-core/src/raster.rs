//! Raster containers: a generic pixel grid, and the raster that goes to the
//! machine.
//!
//! [`Raster`] is a plain row-major grid with no opinion about what its
//! samples mean; the aliases name the common cases. [`BurnRaster`] is the one
//! raster with fixed semantics: it is what `ember-photo` produces and what
//! `ember-sim` and `ember-export` consume, and it carries its pixel pitch so
//! that nothing downstream ever has to resample it.
//!
//! Coordinates are `(x, y)` with `x` the column and `y` the row, origin at
//! the top-left pixel.

use std::ops::{Index, IndexMut};
use std::slice::{ChunksExact, ChunksExactMut};

use crate::error::{Error, Result};
use crate::geometry::{PixelSize, Size};
use crate::job::Operation;
use crate::units::LineInterval;

/// An 8-bit grey image. Samples are gamma-encoded as they come from a file
/// (0 black, 255 white) unless a function says otherwise.
pub type GrayImage = Raster<u8>;

/// An 8-bit RGB image, gamma-encoded.
pub type RgbImage = Raster<[u8; 3]>;

/// An 8-bit RGBA image, gamma-encoded, with straight (not premultiplied)
/// alpha.
pub type RgbaImage = Raster<[u8; 4]>;

/// A 1-bit image. What `true` means is up to the function that produces it
/// (ink in a thresholded drawing, laser-on in a [`BurnRaster`]).
pub type BitImage = Raster<bool>;

/// A rectangular grid of pixels of type `P`, stored row by row.
///
/// A raster always has at least one pixel: constructors reject a zero width
/// or height, so image code never has to special-case an empty image.
///
/// ```
/// use ember_core::raster::Raster;
///
/// let mut image = Raster::new(4, 2, 0u8)?;
/// image[(3, 1)] = 255;
/// assert_eq!(image.row(1), &[0, 0, 0, 255]);
/// assert_eq!(image.get(4, 0), None);
/// # Ok::<(), ember_core::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Raster<P> {
    width: u32,
    height: u32,
    pixels: Vec<P>,
}

/// The number of pixels in a `width` by `height` raster, checked: neither
/// dimension may be zero and the product must be addressable.
fn checked_len(width: u32, height: u32) -> Result<usize> {
    if width == 0 || height == 0 {
        return Err(Error::invalid(
            "raster",
            "",
            format!("{width} x {height} px has no pixels; both dimensions must be 1 or more"),
        ));
    }
    usize::try_from(u64::from(width) * u64::from(height)).map_err(|_| {
        Error::invalid(
            "raster",
            "",
            format!("{width} x {height} px is too large to address"),
        )
    })
}

impl<P> Raster<P> {
    /// A raster of `width` by `height` pixels taken from `pixels`, row by
    /// row. Fails if either dimension is zero or `pixels` has the wrong
    /// length.
    pub fn from_vec(width: u32, height: u32, pixels: Vec<P>) -> Result<Self> {
        let expected = checked_len(width, height)?;
        if pixels.len() != expected {
            return Err(Error::invalid(
                "raster",
                "",
                format!(
                    "{width} x {height} px needs {expected} pixels but {} were given",
                    pixels.len()
                ),
            ));
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    /// A raster whose pixel at `(x, y)` is `pixel(x, y)`. The function is
    /// called once per pixel, row by row.
    pub fn from_fn(width: u32, height: u32, mut pixel: impl FnMut(u32, u32) -> P) -> Result<Self> {
        let len = checked_len(width, height)?;
        let mut pixels = Vec::with_capacity(len);
        for y in 0..height {
            for x in 0..width {
                pixels.push(pixel(x, y));
            }
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    /// Pixels per row.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Number of rows.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Both dimensions.
    pub fn size(&self) -> PixelSize {
        PixelSize {
            width: self.width,
            height: self.height,
        }
    }

    fn offset(&self, x: u32, y: u32) -> Option<usize> {
        (x < self.width && y < self.height).then(|| y as usize * self.width as usize + x as usize)
    }

    /// The pixel at `(x, y)`, or `None` outside the raster.
    pub fn get(&self, x: u32, y: u32) -> Option<&P> {
        self.offset(x, y).map(|offset| &self.pixels[offset])
    }

    /// The pixel at `(x, y)` for writing, or `None` outside the raster.
    pub fn get_mut(&mut self, x: u32, y: u32) -> Option<&mut P> {
        self.offset(x, y).map(|offset| &mut self.pixels[offset])
    }

    /// Row `y` as a slice.
    ///
    /// # Panics
    ///
    /// Panics if `y` is not less than the height.
    pub fn row(&self, y: u32) -> &[P] {
        assert!(
            y < self.height,
            "row {y} is outside a raster {} rows high",
            self.height
        );
        let start = y as usize * self.width as usize;
        &self.pixels[start..start + self.width as usize]
    }

    /// Row `y` as a slice for writing.
    ///
    /// # Panics
    ///
    /// Panics if `y` is not less than the height.
    pub fn row_mut(&mut self, y: u32) -> &mut [P] {
        assert!(
            y < self.height,
            "row {y} is outside a raster {} rows high",
            self.height
        );
        let start = y as usize * self.width as usize;
        &mut self.pixels[start..start + self.width as usize]
    }

    /// The rows from top to bottom.
    pub fn rows(&self) -> ChunksExact<'_, P> {
        self.pixels.chunks_exact(self.width as usize)
    }

    /// The rows from top to bottom, for writing.
    pub fn rows_mut(&mut self) -> ChunksExactMut<'_, P> {
        self.pixels.chunks_exact_mut(self.width as usize)
    }

    /// Every pixel, row by row.
    pub fn as_slice(&self) -> &[P] {
        &self.pixels
    }

    /// Every pixel, row by row, for writing.
    pub fn as_mut_slice(&mut self) -> &mut [P] {
        &mut self.pixels
    }

    /// The pixel storage, row by row.
    pub fn into_vec(self) -> Vec<P> {
        self.pixels
    }

    /// A raster of the same size with `convert` applied to every pixel.
    pub fn map<Q>(&self, convert: impl FnMut(&P) -> Q) -> Raster<Q> {
        Raster {
            width: self.width,
            height: self.height,
            pixels: self.pixels.iter().map(convert).collect(),
        }
    }
}

impl<P: Clone> Raster<P> {
    /// A raster of `width` by `height` pixels, all `fill`. Fails if either
    /// dimension is zero.
    pub fn new(width: u32, height: u32, fill: P) -> Result<Self> {
        let len = checked_len(width, height)?;
        Ok(Self {
            width,
            height,
            pixels: vec![fill; len],
        })
    }
}

/// `raster[(x, y)]`.
///
/// # Panics
///
/// Panics if `(x, y)` is outside the raster.
impl<P> Index<(u32, u32)> for Raster<P> {
    type Output = P;

    fn index(&self, (x, y): (u32, u32)) -> &P {
        match self.offset(x, y) {
            Some(offset) => &self.pixels[offset],
            None => panic!("pixel ({x}, {y}) is outside a {} raster", self.size()),
        }
    }
}

/// `raster[(x, y)] = value`.
///
/// # Panics
///
/// Panics if `(x, y)` is outside the raster.
impl<P> IndexMut<(u32, u32)> for Raster<P> {
    fn index_mut(&mut self, (x, y): (u32, u32)) -> &mut P {
        match self.offset(x, y) {
            Some(offset) => &mut self.pixels[offset],
            None => panic!("pixel ({x}, {y}) is outside a {} raster", self.size()),
        }
    }
}

/// The pixels of a [`BurnRaster`], in one of the two forms the laser can
/// engrave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BurnPixels {
    /// One bit per pixel: `true` fires the laser, `false` leaves the material
    /// alone.
    Dithered(BitImage),
    /// Power varied by pixel: 0 is laser off, 255 is the full power set for
    /// the layer. This is the amount of *burn*, so it runs the opposite way
    /// to a grey level in a picture.
    Grayscale(GrayImage),
}

/// A raster ready for the machine: one pixel per laser line, in terms of what
/// the laser does rather than what the picture looks like.
///
/// By the time artwork is in this form, inversion for light-burning materials
/// and tone correction have already been applied. `ember-export` writes it
/// out with black meaning laser on, and records `pitch` as the file's
/// resolution so the control software places it at exactly
/// [`BurnRaster::physical_size`].
#[derive(Debug, Clone, PartialEq)]
pub struct BurnRaster {
    /// What the laser does at each pixel.
    pub pixels: BurnPixels,
    /// The distance between pixel centres in both directions: the job's line
    /// interval.
    pub pitch: LineInterval,
}

impl BurnRaster {
    /// A 1-bit raster in which `true` fires the laser.
    pub fn dithered(pixels: BitImage, pitch: LineInterval) -> Self {
        Self {
            pixels: BurnPixels::Dithered(pixels),
            pitch,
        }
    }

    /// A power-modulated raster in which 255 is full power.
    pub fn grayscale(pixels: GrayImage, pitch: LineInterval) -> Self {
        Self {
            pixels: BurnPixels::Grayscale(pixels),
            pitch,
        }
    }

    /// The dimensions in pixels.
    pub fn size(&self) -> PixelSize {
        match &self.pixels {
            BurnPixels::Dithered(image) => image.size(),
            BurnPixels::Grayscale(image) => image.size(),
        }
    }

    /// The size this raster engraves at: its pixel dimensions times its
    /// pitch.
    pub fn physical_size(&self) -> Size {
        self.pitch.physical_size(self.size())
    }

    /// The operation that engraves this raster.
    pub fn operation(&self) -> Operation {
        match &self.pixels {
            BurnPixels::Dithered(_) => Operation::DitherEngrave,
            BurnPixels::Grayscale(_) => Operation::GrayscaleEngrave,
        }
    }

    /// The burn asked for at `(x, y)` as a fraction: 0 is laser off, 1 is
    /// fully on. `None` outside the raster.
    pub fn burn_at(&self, x: u32, y: u32) -> Option<f64> {
        match &self.pixels {
            BurnPixels::Dithered(image) => image.get(x, y).map(|&on| f64::from(u8::from(on))),
            BurnPixels::Grayscale(image) => image.get(x, y).map(|&level| f64::from(level) / 255.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    #[test]
    fn new_fills_every_pixel() {
        let image = Raster::new(3, 2, 7u8).unwrap();
        assert_eq!((image.width(), image.height()), (3, 2));
        assert_eq!(image.size(), PixelSize::new(3, 2));
        assert_eq!(image.as_slice(), &[7; 6]);
    }

    #[test]
    fn empty_rasters_are_rejected() {
        for (width, height) in [(0, 0), (0, 5), (5, 0)] {
            let error = Raster::new(width, height, 0u8).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Invalid);
            assert!(Raster::<u8>::from_vec(width, height, Vec::new()).is_err());
            assert!(Raster::from_fn(width, height, |_, _| 0u8).is_err());
        }
    }

    #[test]
    fn from_vec_checks_the_length() {
        assert!(Raster::from_vec(2, 2, vec![1u8, 2, 3, 4]).is_ok());
        let error = Raster::from_vec(2, 2, vec![1u8, 2, 3]).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("needs 4 pixels but 3 were given"),
            "{error}"
        );
        assert!(Raster::from_vec(2, 2, vec![0u8; 5]).is_err());
    }

    #[test]
    fn from_fn_is_row_major_and_called_once_per_pixel() {
        let mut calls = Vec::new();
        let image = Raster::from_fn(3, 2, |x, y| {
            calls.push((x, y));
            x + 10 * y
        })
        .unwrap();
        assert_eq!(calls, [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)]);
        assert_eq!(image.as_slice(), &[0, 1, 2, 10, 11, 12]);
        assert_eq!(image[(2, 1)], 12);
    }

    #[test]
    fn pixel_access() {
        let mut image = Raster::from_fn(4, 3, |x, y| (x, y)).unwrap();
        assert_eq!(image.get(3, 2), Some(&(3, 2)));
        assert_eq!(image.get(4, 2), None);
        assert_eq!(image.get(3, 3), None);
        *image.get_mut(1, 1).unwrap() = (9, 9);
        assert_eq!(image[(1, 1)], (9, 9));
        image[(0, 2)] = (7, 7);
        assert_eq!(image.row(2)[0], (7, 7));
        assert!(image.get_mut(4, 0).is_none());
    }

    #[test]
    #[should_panic(expected = "pixel (4, 0) is outside a 4 x 3 px raster")]
    fn indexing_outside_panics() {
        let image = Raster::new(4, 3, 0u8).unwrap();
        let _ = image[(4, 0)];
    }

    #[test]
    #[should_panic(expected = "row 3 is outside a raster 3 rows high")]
    fn row_outside_panics() {
        let image = Raster::new(4, 3, 0u8).unwrap();
        let _ = image.row(3);
    }

    #[test]
    fn rows() {
        let mut image = Raster::from_fn(3, 2, |x, y| x + 10 * y).unwrap();
        let rows: Vec<&[u32]> = image.rows().collect();
        assert_eq!(rows, [&[0, 1, 2][..], &[10, 11, 12][..]]);
        for row in image.rows_mut() {
            row.reverse();
        }
        assert_eq!(image.row(0), &[2, 1, 0]);
        image.row_mut(1)[0] = 99;
        image.as_mut_slice()[5] = 5;
        assert_eq!(image.into_vec(), [2, 1, 0, 99, 11, 5]);
    }

    #[test]
    fn map_keeps_the_size() {
        let image = Raster::from_fn(3, 2, |x, y| (x + y) as u8).unwrap();
        let mask: BitImage = image.map(|&value| value >= 2);
        assert_eq!(mask.size(), image.size());
        assert_eq!(mask.as_slice(), &[false, false, true, false, true, true]);
    }

    #[test]
    fn a_45_megapixel_raster_is_addressable() {
        // 8192 x 5464 is a typical 45-megapixel camera frame; only the
        // arithmetic is exercised here, not the allocation.
        assert_eq!(checked_len(8192, 5464).unwrap(), 44_761_088);
    }

    #[test]
    fn burn_raster_reports_size_and_operation() {
        let pitch = LineInterval::from_mm(0.1).unwrap();
        let dithered = BurnRaster::dithered(Raster::new(1000, 500, false).unwrap(), pitch);
        assert_eq!(dithered.size(), PixelSize::new(1000, 500));
        assert_eq!(dithered.operation(), Operation::DitherEngrave);
        let physical = dithered.physical_size();
        assert!((physical.width.get() - 100.0).abs() < 1e-9);
        assert!((physical.height.get() - 50.0).abs() < 1e-9);

        let grayscale = BurnRaster::grayscale(Raster::new(10, 20, 0u8).unwrap(), pitch);
        assert_eq!(grayscale.size(), PixelSize::new(10, 20));
        assert_eq!(grayscale.operation(), Operation::GrayscaleEngrave);
    }

    #[test]
    fn burn_is_laser_on_in_both_forms() {
        let pitch = LineInterval::from_mm(0.1).unwrap();
        let dithered =
            BurnRaster::dithered(Raster::from_vec(2, 1, vec![false, true]).unwrap(), pitch);
        assert_eq!(dithered.burn_at(0, 0), Some(0.0));
        assert_eq!(dithered.burn_at(1, 0), Some(1.0));
        assert_eq!(dithered.burn_at(2, 0), None);

        let grayscale =
            BurnRaster::grayscale(Raster::from_vec(3, 1, vec![0u8, 51, 255]).unwrap(), pitch);
        assert_eq!(grayscale.burn_at(0, 0), Some(0.0));
        assert_eq!(grayscale.burn_at(1, 0), Some(0.2));
        assert_eq!(grayscale.burn_at(2, 0), Some(1.0));
        assert_eq!(grayscale.burn_at(0, 1), None);
    }
}
