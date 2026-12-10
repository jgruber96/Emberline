//! The picture in linear light, with how much of each point of it is kept.
//!
//! A [`Source`] is made once from the [`Picture`] that was read from a file
//! and is what everything else in this crate works from. Making it is the
//! crossing from the file's sRGB values to linear light, and it is made
//! through [`Picture::luminance`] and nowhere else, so this crate crosses
//! exactly as every other does.
//!
//! # What is kept
//!
//! Beside its luminance every point has a *coverage* from 0 to 1: how much
//! of it belongs to the picture. A point that is not covered is left alone
//! by the laser, whatever the material. Coverage comes from two places:
//!
//! - the picture's own alpha channel, if it has one (a subject already cut
//!   out in another program);
//! - a mask laid over it, which is how a subject is isolated by hand
//!   ([`Source::with_mask`], brief section 4.2).
//!
//! The luminance is stored multiplied by the coverage, which is what makes
//! it right to average: a clear pixel then adds nothing to its neighbours,
//! whatever colour happens to be stored in it.

use ember_core::error::{Error, Result};
use ember_core::geometry::PixelSize;
use ember_core::raster::{LinearImage, Picture, Raster};

/// A picture ready for the photo pipeline: its luminance in linear light and
/// the coverage of each pixel. See the [module documentation](self).
///
/// ```
/// use ember_core::raster::{Picture, Raster};
/// use ember_photo::Source;
///
/// // A white pixel, half clear, and a black opaque one.
/// let picture = Picture::GrayAlpha8(Raster::from_vec(2, 1, vec![[255, 128], [0, 255]])?);
/// let source = Source::new(&picture);
/// assert!(!source.is_opaque());
/// assert_eq!(source.size().width, 2);
/// # Ok::<(), ember_core::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    /// Luminance times coverage, 0 to 1.
    premultiplied: LinearImage,
    /// Coverage, 0 clear to 1 kept; `None` where every pixel is kept whole.
    coverage: Option<LinearImage>,
}

/// A number from 0 to 1, with anything that is not a number counted as 0.
fn unit(value: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

/// `coverage`, or nothing if it keeps every pixel whole.
fn unless_whole(coverage: LinearImage) -> Option<LinearImage> {
    if coverage.as_slice().iter().all(|&value| value >= 1.0) {
        None
    } else {
        Some(coverage)
    }
}

impl Source {
    /// The picture in linear light. Its alpha channel, if it has one that is
    /// not opaque everywhere, becomes its coverage.
    pub fn new(picture: &Picture) -> Self {
        let mut luminance = picture.luminance();
        let coverage = match picture.alpha() {
            Some(alpha) if !picture.is_opaque() => {
                for (value, &alpha) in luminance.as_mut_slice().iter_mut().zip(alpha.as_slice()) {
                    *value *= alpha;
                }
                Some(alpha)
            }
            _ => None,
        };
        Self {
            premultiplied: luminance,
            coverage,
        }
    }

    /// A picture that is already in linear light: `luminance` from 0 black
    /// to 1 white, and optionally the `coverage` of each pixel, 0 clear to 1
    /// kept. Values outside 0 to 1 are clamped, and one that is not a number
    /// counts as 0.
    ///
    /// Fails if the two are not the same size.
    pub fn from_linear(luminance: LinearImage, coverage: Option<LinearImage>) -> Result<Self> {
        let mut premultiplied = luminance;
        for value in premultiplied.as_mut_slice() {
            *value = unit(*value);
        }
        let coverage = match coverage {
            None => None,
            Some(mut coverage) => {
                if coverage.size() != premultiplied.size() {
                    return Err(Error::invalid(
                        "picture",
                        "coverage",
                        format!(
                            "is {} but the picture is {}",
                            coverage.size(),
                            premultiplied.size()
                        ),
                    ));
                }
                for (value, kept) in premultiplied
                    .as_mut_slice()
                    .iter_mut()
                    .zip(coverage.as_mut_slice())
                {
                    *kept = unit(*kept);
                    *value *= *kept;
                }
                unless_whole(coverage)
            }
        };
        Ok(Self {
            premultiplied,
            coverage,
        })
    }

    /// The picture with a mask laid over it: where the mask is 1 the picture
    /// is kept, where it is 0 it is dropped, and in between it is kept in
    /// part, which gives a cut-out a soft edge. A picture that already has
    /// coverage keeps the smaller part of the two, multiplied.
    ///
    /// The mask need not be the size of the picture. One of another size is
    /// stretched over it, so a mask painted on a small preview can be laid
    /// over the full photo. Values outside 0 to 1 are clamped.
    ///
    /// [`mask_of`] makes a mask from a picture file.
    pub fn with_mask(mut self, mask: &LinearImage) -> Self {
        let size = self.size();
        let stretched;
        let mask = if mask.size() == size {
            mask
        } else {
            stretched = stretch(mask, size);
            &stretched
        };
        let mut coverage = match self.coverage.take() {
            Some(coverage) => coverage,
            None => self.premultiplied.map(|_| 1.0),
        };
        for ((value, kept), &mask) in self
            .premultiplied
            .as_mut_slice()
            .iter_mut()
            .zip(coverage.as_mut_slice())
            .zip(mask.as_slice())
        {
            let mask = unit(mask);
            *value *= mask;
            *kept *= mask;
        }
        self.coverage = unless_whole(coverage);
        self
    }

    /// The dimensions in pixels.
    pub fn size(&self) -> PixelSize {
        self.premultiplied.size()
    }

    /// Whether every pixel is kept whole: no alpha, and no mask that drops
    /// anything.
    pub fn is_opaque(&self) -> bool {
        self.coverage.is_none()
    }

    /// The luminance of the pixel at `(x, y)` as the picture has it, with
    /// its coverage; `None` outside the picture. A pixel with no coverage
    /// has no luminance to speak of, and gives 0.
    pub fn pixel(&self, x: u32, y: u32) -> Option<(f32, f32)> {
        let premultiplied = *self.premultiplied.get(x, y)?;
        let kept = match &self.coverage {
            Some(coverage) => coverage[(x, y)],
            None => 1.0,
        };
        Some(if kept > 0.0 {
            (premultiplied / kept, kept)
        } else {
            (0.0, 0.0)
        })
    }

    /// Luminance times coverage.
    pub(crate) fn premultiplied(&self) -> &LinearImage {
        &self.premultiplied
    }

    /// Coverage, where not every pixel is kept whole.
    pub(crate) fn coverage(&self) -> Option<&LinearImage> {
        self.coverage.as_ref()
    }

    /// A source from planes that are already consistent: luminance times
    /// coverage, and the coverage.
    pub(crate) fn from_planes(premultiplied: LinearImage, coverage: Option<LinearImage>) -> Self {
        Self {
            premultiplied,
            coverage: coverage.and_then(unless_whole),
        }
    }
}

/// A mask made from a picture: its brightness is how much is kept, white for
/// all and black for none, and where the picture is clear nothing is kept.
///
/// The values are taken as they are stored, not as light: a mid-grey of 128
/// keeps half, as it does in a painting program. Colour is weighed as
/// luminance is (0.2126 red, 0.7152 green, 0.0722 blue).
///
/// ```
/// use ember_core::raster::{Picture, Raster};
/// use ember_photo::mask_of;
///
/// let painted = Picture::Gray8(Raster::from_vec(3, 1, vec![0, 128, 255])?);
/// let mask = mask_of(&painted);
/// assert_eq!(mask.as_slice()[0], 0.0);
/// assert!((mask.as_slice()[1] - 0.502).abs() < 1e-3);
/// assert_eq!(mask.as_slice()[2], 1.0);
/// # Ok::<(), ember_core::Error>(())
/// ```
pub fn mask_of(picture: &Picture) -> LinearImage {
    const LOW: f32 = 255.0;
    const HIGH: f32 = 65_535.0;
    fn weigh(red: f32, green: f32, blue: f32) -> f32 {
        if red == green && green == blue {
            red
        } else {
            0.2126 * red + 0.7152 * green + 0.0722 * blue
        }
    }
    let low = |value: u8| f32::from(value) / LOW;
    let high = |value: u16| f32::from(value) / HIGH;
    match picture {
        Picture::Gray8(image) => image.map(|&v| low(v)),
        Picture::GrayAlpha8(image) => image.map(|p| low(p[0]) * low(p[1])),
        Picture::Rgb8(image) => image.map(|p| weigh(low(p[0]), low(p[1]), low(p[2]))),
        Picture::Rgba8(image) => image.map(|p| weigh(low(p[0]), low(p[1]), low(p[2])) * low(p[3])),
        Picture::Gray16(image) => image.map(|&v| high(v)),
        Picture::GrayAlpha16(image) => image.map(|p| high(p[0]) * high(p[1])),
        Picture::Rgb16(image) => image.map(|p| weigh(high(p[0]), high(p[1]), high(p[2]))),
        Picture::Rgba16(image) => {
            image.map(|p| weigh(high(p[0]), high(p[1]), high(p[2])) * high(p[3]))
        }
    }
}

/// `mask` stretched to `size`, each new pixel taken from between the four
/// nearest old ones.
fn stretch(mask: &LinearImage, size: PixelSize) -> LinearImage {
    let (old_width, old_height) = (mask.width(), mask.height());
    // Where the centre of new pixel `index` falls among the old pixels: the
    // one before it, the one after it, and how far it is between them.
    let between = |index: u32, new: u32, old: u32| {
        let position = (f64::from(index) + 0.5) * f64::from(old) / f64::from(new) - 0.5;
        let position = position.clamp(0.0, f64::from(old - 1));
        let before = position.floor();
        // `before` is a whole number from 0 to `old - 1`.
        let first = before as u32;
        (first, (first + 1).min(old - 1), (position - before) as f32)
    };
    let columns: Vec<(u32, u32, f32)> = (0..size.width)
        .map(|x| between(x, size.width, old_width))
        .collect();
    let mut pixels = Vec::with_capacity(columns.len() * size.height as usize);
    for y in 0..size.height {
        let (above, below, down) = between(y, size.height, old_height);
        let (upper, lower) = (mask.row(above), mask.row(below));
        for &(left, right, across) in &columns {
            let top = upper[left as usize] * (1.0 - across) + upper[right as usize] * across;
            let bottom = lower[left as usize] * (1.0 - across) + lower[right as usize] * across;
            pixels.push(top * (1.0 - down) + bottom * down);
        }
    }
    Raster::from_vec(size.width, size.height, pixels)
        .expect("a mask stretched to the size of a picture has that many pixels")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::color;

    fn gray(width: u32, height: u32, values: &[u8]) -> Picture {
        Picture::Gray8(Raster::from_vec(width, height, values.to_vec()).unwrap())
    }

    #[test]
    fn an_opaque_picture_is_its_luminance() {
        let picture = gray(3, 1, &[0, 128, 255]);
        let source = Source::new(&picture);
        assert!(source.is_opaque());
        assert_eq!(source.size(), PixelSize::new(3, 1));
        assert_eq!(source.premultiplied(), &picture.luminance());
        assert_eq!(
            source.pixel(1, 0),
            Some((color::srgb_to_linear(128) as f32, 1.0))
        );
        assert_eq!(source.pixel(3, 0), None);
    }

    #[test]
    fn every_layout_crosses_to_linear_light_the_shared_way() {
        let half = 128u16 * 257;
        let pictures = [
            Picture::Gray8(Raster::new(2, 2, 128u8).unwrap()),
            Picture::Rgb8(Raster::new(2, 2, [128u8; 3]).unwrap()),
            Picture::Gray16(Raster::new(2, 2, half).unwrap()),
            Picture::Rgb16(Raster::new(2, 2, [half; 3]).unwrap()),
            // An alpha channel that is opaque everywhere is no coverage.
            Picture::Rgba8(Raster::new(2, 2, [128, 128, 128, 255]).unwrap()),
            Picture::GrayAlpha16(Raster::new(2, 2, [half, u16::MAX]).unwrap()),
        ];
        let expected = color::srgb_to_linear(128) as f32;
        for picture in pictures {
            let source = Source::new(&picture);
            assert!(source.is_opaque(), "{}", picture.label());
            assert!(
                source
                    .premultiplied()
                    .as_slice()
                    .iter()
                    .all(|&v| v == expected),
                "{}",
                picture.label()
            );
        }
    }

    #[test]
    fn alpha_becomes_coverage_and_a_clear_pixel_adds_nothing() {
        // White, clear; white, half; black, opaque.
        let picture = Picture::GrayAlpha8(
            Raster::from_vec(3, 1, vec![[255, 0], [255, 128], [0, 255]]).unwrap(),
        );
        let source = Source::new(&picture);
        assert!(!source.is_opaque());
        let half = 128.0 / 255.0;
        assert_eq!(source.premultiplied().as_slice(), &[0.0, half, 0.0]);
        assert_eq!(source.coverage().unwrap().as_slice(), &[0.0, half, 1.0]);
        // Asked for, a pixel gives its luminance as the picture has it.
        assert_eq!(source.pixel(0, 0), Some((0.0, 0.0)));
        assert_eq!(source.pixel(1, 0), Some((1.0, half)));
        assert_eq!(source.pixel(2, 0), Some((0.0, 1.0)));
    }

    #[test]
    fn a_mask_keeps_drops_and_keeps_in_part() {
        let source = Source::new(&gray(4, 1, &[255, 255, 255, 255]));
        let mask = Raster::from_vec(4, 1, vec![1.0, 0.0, 0.25, 7.0]).unwrap();
        let masked = source.with_mask(&mask);
        assert_eq!(
            masked.coverage().unwrap().as_slice(),
            &[1.0, 0.0, 0.25, 1.0]
        );
        assert_eq!(masked.premultiplied().as_slice(), &[1.0, 0.0, 0.25, 1.0]);

        // A mask that keeps everything leaves the picture opaque.
        let source = Source::new(&gray(2, 1, &[10, 20]));
        let whole = Raster::new(2, 1, 1.0f32).unwrap();
        assert!(source.clone().with_mask(&whole).is_opaque());
        assert_eq!(source.clone().with_mask(&whole), source);

        // A value that is not a number keeps nothing.
        let broken = Raster::from_vec(2, 1, vec![f32::NAN, -3.0]).unwrap();
        let masked = source.with_mask(&broken);
        assert_eq!(masked.coverage().unwrap().as_slice(), &[0.0, 0.0]);
    }

    #[test]
    fn a_mask_over_alpha_keeps_the_product_of_the_two() {
        let picture =
            Picture::GrayAlpha8(Raster::from_vec(2, 1, vec![[255, 128], [255, 255]]).unwrap());
        let mask = Raster::from_vec(2, 1, vec![0.5, 0.5]).unwrap();
        let masked = Source::new(&picture).with_mask(&mask);
        let half = 128.0 / 255.0;
        assert_eq!(masked.coverage().unwrap().as_slice(), &[half * 0.5, 0.5]);
        assert_eq!(masked.premultiplied().as_slice(), &[half * 0.5, 0.5]);
    }

    #[test]
    fn a_mask_of_another_size_is_stretched_over_the_picture() {
        // A mask half the size in each direction: left half kept.
        let source = Source::new(&gray(4, 2, &[255; 8]));
        let mask = Raster::from_vec(2, 1, vec![1.0, 0.0]).unwrap();
        let masked = source.with_mask(&mask);
        let coverage = masked.coverage().unwrap();
        assert_eq!(coverage.row(0), coverage.row(1));
        // The outer pixels take the mask's value; the two in the middle lie
        // a quarter and three quarters of the way between its two pixels.
        assert_eq!(coverage.row(0), &[1.0, 0.75, 0.25, 0.0]);

        // The same size passes through untouched; a larger one is brought
        // down the same way.
        let flat = Raster::new(8, 8, 0.5f32).unwrap();
        let stretched = stretch(&flat, PixelSize::new(3, 5));
        assert_eq!(stretched.size(), PixelSize::new(3, 5));
        assert!(stretched.as_slice().iter().all(|&value| value == 0.5));
    }

    #[test]
    fn a_mask_is_read_from_brightness_as_stored_and_from_alpha() {
        assert_eq!(mask_of(&gray(2, 1, &[0, 255])).as_slice(), &[0.0, 1.0]);
        // As stored, not as light: 128 keeps about half, not a fifth.
        let half = mask_of(&gray(1, 1, &[128]))[(0, 0)];
        assert!((half - 128.0 / 255.0).abs() < 1e-7);
        // The same at 16 bits and in colour.
        let deep = Picture::Gray16(Raster::new(1, 1, 128u16 * 257).unwrap());
        assert!((mask_of(&deep)[(0, 0)] - half).abs() < 1e-7);
        let colour = Picture::Rgb8(Raster::new(1, 1, [128u8; 3]).unwrap());
        assert_eq!(mask_of(&colour)[(0, 0)], half);
        let green = Picture::Rgb8(Raster::new(1, 1, [0, 255, 0]).unwrap());
        assert!((mask_of(&green)[(0, 0)] - 0.7152).abs() < 1e-6);
        // Where the mask picture is clear, nothing is kept.
        let clear = Picture::Rgba8(Raster::new(1, 1, [255, 255, 255, 0]).unwrap());
        assert_eq!(mask_of(&clear)[(0, 0)], 0.0);
        let half_clear = Picture::GrayAlpha16(Raster::new(1, 1, [u16::MAX, 128 * 257]).unwrap());
        assert!((mask_of(&half_clear)[(0, 0)] - half).abs() < 1e-7);
        let deep_colour = Picture::Rgba16(Raster::new(1, 1, [u16::MAX; 4]).unwrap());
        assert_eq!(mask_of(&deep_colour)[(0, 0)], 1.0);
        let deep_rgb = Picture::Rgb16(Raster::new(1, 1, [0, 0, u16::MAX]).unwrap());
        assert!((mask_of(&deep_rgb)[(0, 0)] - 0.0722).abs() < 1e-6);
    }

    #[test]
    fn linear_planes_are_checked_and_cleaned() {
        let luminance = Raster::from_vec(3, 1, vec![0.5, 2.0, f32::NAN]).unwrap();
        let source = Source::from_linear(luminance.clone(), None).unwrap();
        assert!(source.is_opaque());
        assert_eq!(source.premultiplied().as_slice(), &[0.5, 1.0, 0.0]);

        let coverage = Raster::from_vec(3, 1, vec![1.0, 0.5, -1.0]).unwrap();
        let source = Source::from_linear(luminance.clone(), Some(coverage)).unwrap();
        assert_eq!(source.coverage().unwrap().as_slice(), &[1.0, 0.5, 0.0]);
        assert_eq!(source.premultiplied().as_slice(), &[0.5, 0.5, 0.0]);

        // Coverage that keeps everything is no coverage.
        let whole = Raster::new(3, 1, 1.0f32).unwrap();
        assert!(
            Source::from_linear(luminance.clone(), Some(whole))
                .unwrap()
                .is_opaque()
        );

        let wrong = Raster::new(2, 1, 1.0f32).unwrap();
        let error = Source::from_linear(luminance, Some(wrong)).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("is 2 x 1 px but the picture is 3 x 1 px"),
            "{error}"
        );
    }
}
