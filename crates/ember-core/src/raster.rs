//! Raster containers: a generic pixel grid, a picture as it is read from a
//! file, and the raster that goes to the machine.
//!
//! [`Raster`] is a plain row-major grid with no opinion about what its
//! samples mean; the aliases name the common cases. Two types have fixed
//! meaning:
//!
//! - [`Picture`] is what comes in: an image file's pixels in whichever of
//!   eight layouts the file had, as `ember-import` reads them, with the
//!   conversions every crate would otherwise write for itself (linear-light
//!   luminance, alpha, a copy for the screen).
//! - [`BurnRaster`] is what goes out: it is what `ember-photo` produces and
//!   what `ember-sim` and `ember-export` consume, and it carries its pixel
//!   pitch so that nothing downstream ever has to resample it.
//!
//! Coordinates are `(x, y)` with `x` the column and `y` the row, origin at
//! the top-left pixel.

use std::ops::{Index, IndexMut};
use std::slice::{ChunksExact, ChunksExactMut};

use crate::color;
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

/// One number from 0 to 1 for every pixel, in linear light: the luminance of
/// a picture (0 black, 1 white), or how much of a pixel is covered (0 clear,
/// 1 opaque). This is the form the tone chain of [`crate::tone`] works in.
///
/// The numbers are `f32`: finer than a 16-bit file can hold, at half the
/// memory of `f64`, which matters for a 45-megapixel photo.
pub type LinearImage = Raster<f32>;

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

/// A picture as it is read from a file: its pixels in whichever of the eight
/// layouts a PNG, a JPEG or a HEIC can hold.
///
/// - Values are **sRGB-encoded**, as in the file: [`crate::color`] is the
///   crossing to linear light, and [`Picture::luminance`] makes it for a
///   whole picture. They are taken as sRGB whatever profile the file
///   declared (`docs/decisions.md`, decision 18).
/// - Alpha is **straight**, not premultiplied, and linear: 0 is clear and
///   the largest value (255 or 65 535) is opaque.
/// - The picture is the right way up: the reader has applied the file's
///   orientation tag.
///
/// The conversions here are the ones several crates would otherwise each
/// write, differently: luminance in linear light, the alpha channel, the two
/// combined over a background, and an 8-bit copy for the screen.
///
/// ```
/// use ember_core::raster::{Picture, Raster};
///
/// // Mid-grey in a file is about a fifth of the light of white.
/// let picture = Picture::Gray8(Raster::new(2, 1, 128u8)?);
/// assert!((picture.luminance()[(0, 0)] - 0.2158).abs() < 1e-4);
/// assert!(picture.alpha().is_none());
/// # Ok::<(), ember_core::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    /// 8-bit grey.
    Gray8(GrayImage),
    /// 8-bit grey and alpha: `[grey, alpha]`.
    GrayAlpha8(Raster<[u8; 2]>),
    /// 8-bit red, green and blue.
    Rgb8(RgbImage),
    /// 8-bit red, green, blue and alpha.
    Rgba8(RgbaImage),
    /// 16-bit grey.
    Gray16(Raster<u16>),
    /// 16-bit grey and alpha: `[grey, alpha]`.
    GrayAlpha16(Raster<[u16; 2]>),
    /// 16-bit red, green and blue.
    Rgb16(Raster<[u16; 3]>),
    /// 16-bit red, green, blue and alpha.
    Rgba16(Raster<[u16; 4]>),
}

/// Runs `$body` with `$image` bound to the raster inside `$picture`,
/// whichever layout it is. Only for code that does not care about the pixel
/// type.
macro_rules! each_layout {
    ($picture:expr, $image:ident => $body:expr) => {
        match $picture {
            Picture::Gray8($image) => $body,
            Picture::GrayAlpha8($image) => $body,
            Picture::Rgb8($image) => $body,
            Picture::Rgba8($image) => $body,
            Picture::Gray16($image) => $body,
            Picture::GrayAlpha16($image) => $body,
            Picture::Rgb16($image) => $body,
            Picture::Rgba16($image) => $body,
        }
    };
}

/// A 16-bit value as the nearest 8-bit one: `value / 257`, rounded.
const fn to_8_bits(value: u16) -> u8 {
    // 65 535 is 255 * 257, so the quotient is at most 255.
    ((value as u32 + 128) / 257) as u8
}

impl Picture {
    /// The dimensions in pixels.
    pub fn size(&self) -> PixelSize {
        each_layout!(self, image => image.size())
    }

    /// Pixels per row.
    pub fn width(&self) -> u32 {
        self.size().width
    }

    /// Number of rows.
    pub fn height(&self) -> u32 {
        self.size().height
    }

    /// Bits per sample: 8 or 16.
    pub const fn bit_depth(&self) -> u8 {
        match self {
            Picture::Gray8(_) | Picture::GrayAlpha8(_) | Picture::Rgb8(_) | Picture::Rgba8(_) => 8,
            Picture::Gray16(_)
            | Picture::GrayAlpha16(_)
            | Picture::Rgb16(_)
            | Picture::Rgba16(_) => 16,
        }
    }

    /// Whether the picture has red, green and blue rather than grey alone.
    pub const fn is_color(&self) -> bool {
        matches!(
            self,
            Picture::Rgb8(_) | Picture::Rgba8(_) | Picture::Rgb16(_) | Picture::Rgba16(_)
        )
    }

    /// Whether the picture has an alpha channel. One that has may still be
    /// opaque everywhere; see [`Picture::is_opaque`].
    pub const fn has_alpha(&self) -> bool {
        matches!(
            self,
            Picture::GrayAlpha8(_)
                | Picture::Rgba8(_)
                | Picture::GrayAlpha16(_)
                | Picture::Rgba16(_)
        )
    }

    /// The layout in words, such as `16-bit RGB with alpha`.
    pub const fn label(&self) -> &'static str {
        match self {
            Picture::Gray8(_) => "8-bit grey",
            Picture::GrayAlpha8(_) => "8-bit grey with alpha",
            Picture::Rgb8(_) => "8-bit RGB",
            Picture::Rgba8(_) => "8-bit RGB with alpha",
            Picture::Gray16(_) => "16-bit grey",
            Picture::GrayAlpha16(_) => "16-bit grey with alpha",
            Picture::Rgb16(_) => "16-bit RGB",
            Picture::Rgba16(_) => "16-bit RGB with alpha",
        }
    }

    /// Whether every pixel is fully opaque: always so without an alpha
    /// channel, and so with one whose every value is the largest.
    pub fn is_opaque(&self) -> bool {
        match self {
            Picture::Gray8(_) | Picture::Rgb8(_) | Picture::Gray16(_) | Picture::Rgb16(_) => true,
            Picture::GrayAlpha8(image) => image.as_slice().iter().all(|p| p[1] == u8::MAX),
            Picture::Rgba8(image) => image.as_slice().iter().all(|p| p[3] == u8::MAX),
            Picture::GrayAlpha16(image) => image.as_slice().iter().all(|p| p[1] == u16::MAX),
            Picture::Rgba16(image) => image.as_slice().iter().all(|p| p[3] == u16::MAX),
        }
    }

    /// The luminance of every pixel in linear light, 0 black to 1 white:
    /// "the picture" of the tone chain in [`crate::tone`]. Colour is weighed
    /// as [`color::luminance`] does. Alpha is left out of it: a clear pixel
    /// still has the luminance of whatever colour it holds; see
    /// [`Picture::luminance_over`].
    pub fn luminance(&self) -> LinearImage {
        // `as f32` rounds to the nearest value, the same on every platform.
        match self {
            Picture::Gray8(image) => image.map(|&v| color::srgb_to_linear(v) as f32),
            Picture::GrayAlpha8(image) => image.map(|p| color::srgb_to_linear(p[0]) as f32),
            Picture::Rgb8(image) => image.map(|&p| color::luminance(p) as f32),
            Picture::Rgba8(image) => image.map(|p| color::luminance([p[0], p[1], p[2]]) as f32),
            Picture::Gray16(image) => image.map(|&v| color::srgb16_to_linear(v) as f32),
            Picture::GrayAlpha16(image) => image.map(|p| color::srgb16_to_linear(p[0]) as f32),
            Picture::Rgb16(image) => image.map(|&p| color::luminance16(p) as f32),
            Picture::Rgba16(image) => image.map(|p| color::luminance16([p[0], p[1], p[2]]) as f32),
        }
    }

    /// How opaque every pixel is, 0 clear to 1 opaque, or `None` for a
    /// picture with no alpha channel.
    pub fn alpha(&self) -> Option<LinearImage> {
        let from_8 = |alpha: u8| f32::from(alpha) / 255.0;
        let from_16 = |alpha: u16| f32::from(alpha) / 65_535.0;
        match self {
            Picture::Gray8(_) | Picture::Rgb8(_) | Picture::Gray16(_) | Picture::Rgb16(_) => None,
            Picture::GrayAlpha8(image) => Some(image.map(|p| from_8(p[1]))),
            Picture::Rgba8(image) => Some(image.map(|p| from_8(p[3]))),
            Picture::GrayAlpha16(image) => Some(image.map(|p| from_16(p[1]))),
            Picture::Rgba16(image) => Some(image.map(|p| from_16(p[3]))),
        }
    }

    /// The luminance of the picture laid over a plain background of
    /// luminance `background` (0 black to 1 white, clamped; a background
    /// that is not a number counts as black), mixed in linear light:
    /// `alpha * picture + (1 - alpha) * background`.
    ///
    /// For engraving, the background that makes a clear pixel mean "leave
    /// the material alone" is the luminance of the untouched material:
    /// [`crate::material::BurnResult::luminance_for_mark`] of 0, which is
    /// white for a dark-burning material and black for a light-burning one.
    pub fn luminance_over(&self, background: f64) -> LinearImage {
        let mut luminance = self.luminance();
        if let Some(alpha) = self.alpha() {
            // `clamp` passes a NaN on, into every pixel.
            let background = if background.is_nan() {
                0.0
            } else {
                background.clamp(0.0, 1.0) as f32
            };
            for (value, &alpha) in luminance.as_mut_slice().iter_mut().zip(alpha.as_slice()) {
                *value = alpha * *value + (1.0 - alpha) * background;
            }
        }
        luminance
    }

    /// The picture as 8-bit RGBA, for showing on a screen or writing a
    /// preview: grey spread over the three channels, 16 bits rounded to 8,
    /// and full alpha where the picture has none.
    pub fn to_rgba8(&self) -> RgbaImage {
        let n = to_8_bits;
        match self {
            Picture::Gray8(image) => image.map(|&v| [v, v, v, u8::MAX]),
            Picture::GrayAlpha8(image) => image.map(|p| [p[0], p[0], p[0], p[1]]),
            Picture::Rgb8(image) => image.map(|p| [p[0], p[1], p[2], u8::MAX]),
            Picture::Rgba8(image) => image.clone(),
            Picture::Gray16(image) => image.map(|&v| [n(v), n(v), n(v), u8::MAX]),
            Picture::GrayAlpha16(image) => image.map(|p| [n(p[0]), n(p[0]), n(p[0]), n(p[1])]),
            Picture::Rgb16(image) => image.map(|p| [n(p[0]), n(p[1]), n(p[2]), u8::MAX]),
            Picture::Rgba16(image) => image.map(|p| [n(p[0]), n(p[1]), n(p[2]), n(p[3])]),
        }
    }
}

macro_rules! picture_from {
    ($($pixel:ty => $variant:ident),* $(,)?) => {
        $(
            impl From<Raster<$pixel>> for Picture {
                fn from(image: Raster<$pixel>) -> Self {
                    Picture::$variant(image)
                }
            }
        )*
    };
}

picture_from! {
    u8 => Gray8,
    [u8; 2] => GrayAlpha8,
    [u8; 3] => Rgb8,
    [u8; 4] => Rgba8,
    u16 => Gray16,
    [u16; 2] => GrayAlpha16,
    [u16; 3] => Rgb16,
    [u16; 4] => Rgba16,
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

    /// One small picture in each of the eight layouts, all of the same
    /// 2 x 1 content: a mid-grey or orange pixel, half clear where there is
    /// alpha, and a white opaque one.
    fn each_layout() -> [Picture; 8] {
        fn two<P>(first: P, second: P) -> Raster<P> {
            Raster::from_vec(2, 1, vec![first, second]).unwrap()
        }
        let (half, full) = (128u8, u8::MAX);
        let (half16, full16) = (128u16 * 257, u16::MAX);
        [
            Picture::Gray8(two(128, full)),
            Picture::GrayAlpha8(two([128, half], [full, full])),
            Picture::Rgb8(two([255, 128, 0], [full; 3])),
            Picture::Rgba8(two([255, 128, 0, half], [full; 4])),
            Picture::Gray16(two(128 * 257, full16)),
            Picture::GrayAlpha16(two([128 * 257, half16], [full16, full16])),
            Picture::Rgb16(two([full16, 128 * 257, 0], [full16; 3])),
            Picture::Rgba16(two([full16, 128 * 257, 0, half16], [full16; 4])),
        ]
    }

    #[test]
    fn a_picture_describes_its_layout() {
        let expected = [
            ("8-bit grey", 8, false, false),
            ("8-bit grey with alpha", 8, false, true),
            ("8-bit RGB", 8, true, false),
            ("8-bit RGB with alpha", 8, true, true),
            ("16-bit grey", 16, false, false),
            ("16-bit grey with alpha", 16, false, true),
            ("16-bit RGB", 16, true, false),
            ("16-bit RGB with alpha", 16, true, true),
        ];
        for (picture, (label, depth, color, alpha)) in each_layout().iter().zip(expected) {
            assert_eq!(picture.label(), label);
            assert_eq!(picture.bit_depth(), depth, "{label}");
            assert_eq!(picture.is_color(), color, "{label}");
            assert_eq!(picture.has_alpha(), alpha, "{label}");
            assert_eq!(picture.size(), PixelSize::new(2, 1), "{label}");
            assert_eq!((picture.width(), picture.height()), (2, 1), "{label}");
            assert_eq!(picture.alpha().is_some(), alpha, "{label}");
            // The first pixel is half clear wherever there is alpha.
            assert_eq!(picture.is_opaque(), !alpha, "{label}");
        }
    }

    #[test]
    fn luminance_is_the_shared_crossing_to_linear_light() {
        let grey = color::srgb_to_linear(128) as f32;
        let orange = color::luminance([255, 128, 0]) as f32;
        for picture in each_layout() {
            let luminance = picture.luminance();
            let expected = if picture.is_color() { orange } else { grey };
            // The same picture at 8 and at 16 bits, with or without alpha,
            // has exactly the same luminance.
            assert_eq!(
                luminance.as_slice(),
                &[expected, 1.0],
                "{}",
                picture.label()
            );
        }
    }

    #[test]
    fn alpha_runs_from_clear_to_opaque() {
        for picture in each_layout() {
            let Some(alpha) = picture.alpha() else {
                assert!(!picture.has_alpha());
                continue;
            };
            assert_eq!(alpha[(1, 0)], 1.0, "{}", picture.label());
            assert!(
                (alpha[(0, 0)] - 128.0 / 255.0).abs() < 1e-6,
                "{}: {}",
                picture.label(),
                alpha[(0, 0)]
            );
        }
        let clear = Picture::Rgba8(Raster::new(1, 1, [9, 9, 9, 0]).unwrap());
        assert_eq!(clear.alpha().unwrap()[(0, 0)], 0.0);
        let opaque = Picture::GrayAlpha16(Raster::new(3, 2, [7, u16::MAX]).unwrap());
        assert!(opaque.has_alpha() && opaque.is_opaque());
    }

    #[test]
    fn laying_a_picture_over_a_background_mixes_in_linear_light() {
        // A black pixel, clear, half and opaque, over white and over black.
        let picture =
            Picture::GrayAlpha8(Raster::from_vec(3, 1, vec![[0, 0], [0, 128], [0, 255]]).unwrap());
        let over_white = picture.luminance_over(1.0);
        assert_eq!(over_white[(0, 0)], 1.0);
        assert!((over_white[(1, 0)] - (1.0 - 128.0 / 255.0)).abs() < 1e-6);
        assert_eq!(over_white[(2, 0)], 0.0);
        assert_eq!(picture.luminance_over(0.0).as_slice(), &[0.0, 0.0, 0.0]);
        // The background is a luminance, so it is kept within 0 to 1.
        assert_eq!(picture.luminance_over(7.0)[(0, 0)], 1.0);
        assert_eq!(picture.luminance_over(-7.0)[(0, 0)], 0.0);

        // Without alpha there is nothing to mix.
        let plain = Picture::Rgb8(Raster::new(2, 2, [10, 200, 30]).unwrap());
        assert_eq!(plain.luminance_over(1.0), plain.luminance());

        // The untouched material is the background that makes a clear pixel
        // mean "no burn" on either kind of material.
        use crate::material::BurnResult;
        for burn in BurnResult::ALL {
            let untouched = burn.luminance_for_mark(0.0);
            let luminance = picture.luminance_over(untouched);
            assert_eq!(
                burn.mark_for_luminance(f64::from(luminance[(0, 0)])),
                0.0,
                "{burn}"
            );
        }
    }

    #[test]
    fn a_background_that_is_not_a_number_counts_as_black() {
        let picture = Picture::GrayAlpha8(
            Raster::from_vec(3, 1, vec![[255, 255], [255, 0], [128, 128]]).unwrap(),
        );
        let over = picture.luminance_over(f64::NAN);
        assert_eq!(over.as_slice(), picture.luminance_over(0.0).as_slice());
        assert!(over.as_slice().iter().all(|value| value.is_finite()));
        assert_eq!(over[(0, 0)], 1.0);
        assert_eq!(over[(1, 0)], 0.0);
        // Out of range is clamped.
        assert_eq!(
            picture.luminance_over(f64::INFINITY).as_slice(),
            picture.luminance_over(1.0).as_slice()
        );
    }

    #[test]
    fn the_screen_copy_is_8_bit_rgba() {
        let expected_color = [[255, 128, 0], [255, 255, 255]];
        let expected_grey = [[128, 128, 128], [255, 255, 255]];
        for picture in each_layout() {
            let screen = picture.to_rgba8();
            assert_eq!(screen.size(), picture.size());
            let rgb = if picture.is_color() {
                expected_color
            } else {
                expected_grey
            };
            let first_alpha = if picture.has_alpha() { 128 } else { 255 };
            assert_eq!(
                screen.as_slice(),
                &[
                    [rgb[0][0], rgb[0][1], rgb[0][2], first_alpha],
                    [rgb[1][0], rgb[1][1], rgb[1][2], 255],
                ],
                "{}",
                picture.label()
            );
        }
    }

    #[test]
    fn sixteen_bits_round_to_the_nearest_of_eight() {
        for value in 0..=u16::MAX {
            let exact = (f64::from(value) / 257.0).round();
            assert_eq!(f64::from(to_8_bits(value)), exact, "{value}");
        }
        // An 8-bit value written as 16 bits comes back as itself.
        for value in 0..=u8::MAX {
            assert_eq!(to_8_bits(u16::from(value) * 257), value);
        }
    }

    #[test]
    fn a_raster_becomes_the_picture_of_its_layout() {
        assert_eq!(
            Picture::from(Raster::new(1, 1, 0u8).unwrap()).label(),
            "8-bit grey"
        );
        assert_eq!(
            Picture::from(Raster::new(1, 1, [0u8; 2]).unwrap()).label(),
            "8-bit grey with alpha"
        );
        assert_eq!(
            Picture::from(Raster::new(1, 1, [0u8; 3]).unwrap()).label(),
            "8-bit RGB"
        );
        assert_eq!(
            Picture::from(Raster::new(1, 1, [0u8; 4]).unwrap()).label(),
            "8-bit RGB with alpha"
        );
        assert_eq!(
            Picture::from(Raster::new(1, 1, 0u16).unwrap()).label(),
            "16-bit grey"
        );
        assert_eq!(
            Picture::from(Raster::new(1, 1, [0u16; 2]).unwrap()).label(),
            "16-bit grey with alpha"
        );
        assert_eq!(
            Picture::from(Raster::new(1, 1, [0u16; 3]).unwrap()).label(),
            "16-bit RGB"
        );
        assert_eq!(
            Picture::from(Raster::new(1, 1, [0u16; 4]).unwrap()).label(),
            "16-bit RGB with alpha"
        );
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
