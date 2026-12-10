//! The picture as tracing sees it: one plane of light, and which side of it
//! is the artwork.
//!
//! A [`Source`] is made from an [`ember_core::raster::Picture`] and holds
//! its luminance in linear light. Two kinds of step work on it:
//!
//! - **Steps that follow the physics of a photograph** work in linear light,
//!   because that is where light adds up: uneven lighting multiplies it, and
//!   a lens or a resampling mixes it. Flattening the light is one
//!   ([`crate::flatten`]). (Straightening a page is not built yet;
//!   `PLAN.md` lists it.)
//! - **Finding the edge of the artwork** works on [`Source::lightness`], the
//!   same light on the scale an image file stores it in. Drawn artwork is
//!   blended on that scale: the pixel half covered by a black shape on white
//!   holds the middle code, 128, which is not half the light. So an edge is
//!   found to a fraction of a pixel there and nowhere else.
//!
//! The crossing between the two scales is `ember_core::color`'s, as for
//! every crate; [`Source::lightness`] only needs the curve the other way and
//! for values between two codes, which the core does not give.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use ember_core::color;
use ember_core::geometry::PixelSize;
use ember_core::raster::{GrayImage, LinearImage, Picture, Raster};

/// Which side of a picture is the artwork.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ink {
    /// Dark artwork on a light background: pen on paper, a black logo on
    /// white.
    #[default]
    Dark,
    /// Light artwork on a dark background: chalk on a board, a white logo on
    /// black.
    Light,
}

impl Ink {
    /// Both, dark first.
    pub const ALL: [Ink; 2] = [Ink::Dark, Ink::Light];

    /// The luminance of the bare background, which is what a clear pixel of
    /// a picture with transparency is laid over: white for dark ink, black
    /// for light.
    pub const fn background(self) -> f64 {
        match self {
            Ink::Dark => 1.0,
            Ink::Light => 0.0,
        }
    }

    /// A short name for messages.
    pub const fn label(self) -> &'static str {
        match self {
            Ink::Dark => "dark",
            Ink::Light => "light",
        }
    }
}

impl std::fmt::Display for Ink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// One number for every pixel, from 0 for black to 1 for white, on the scale
/// an image file stores: the sRGB curve applied to linear light. A value of
/// 0.5 is the code 127.5, mid-grey as a screen shows it.
pub type Lightness = Raster<f32>;

/// How many equal steps of linear light the lightness table has. Between two
/// entries the curve is taken as straight, which is off by less than a
/// hundred-thousandth of the scale.
const ENCODE_STEPS: usize = 8192;

/// The sRGB encoding of a linear value from 0 to 1, as the standard writes
/// it, with a power that is the same on every platform.
fn encode_exact(linear: f64) -> f64 {
    // The straight part of the curve ends where the core's decoding leaves
    // it, at the code 0.04045.
    if linear <= 0.040_45 / 12.92 {
        12.92 * linear
    } else {
        1.055 * libm::pow(linear, 1.0 / 2.4) - 0.055
    }
}

fn encode_table() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..=ENCODE_STEPS)
            .map(|step| encode_exact(step as f64 / ENCODE_STEPS as f64) as f32)
            .collect()
    })
}

/// The lightness of a linear-light value. Values outside 0 to 1 are clamped,
/// and a value that is not a number counts as black.
pub(crate) fn encode(linear: f32) -> f32 {
    let table = encode_table();
    // Written so that a NaN fails the comparison.
    let position = if linear > 0.0 {
        linear.min(1.0) * ENCODE_STEPS as f32
    } else {
        0.0
    };
    let index = (position as usize).min(ENCODE_STEPS - 1);
    let fraction = position - index as f32;
    table[index] + (table[index + 1] - table[index]) * fraction
}

/// A picture ready to be traced: its luminance in linear light, laid over
/// the background its transparency (if any) shows through to, and the side
/// of it that is the artwork.
///
/// ```
/// use ember_core::raster::{Picture, Raster};
/// use ember_trace::source::{Ink, Source};
///
/// // A black dot, half clear, on a clear background.
/// let picture = Picture::GrayAlpha8(Raster::from_vec(2, 1, vec![[0, 128], [0, 0]])?);
/// let source = Source::new(&picture, Ink::Dark);
/// // Clear is white paper; the half-clear dot is half-way to black.
/// assert_eq!(source.light()[(1, 0)], 1.0);
/// assert!((source.light()[(0, 0)] - 0.498).abs() < 1e-3);
/// # Ok::<(), ember_core::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    light: LinearImage,
    ink: Ink,
}

impl Source {
    /// The picture as a source for tracing. Colour is weighed into
    /// luminance, and a picture with transparency is laid over the
    /// background of `ink`: white where the artwork is dark, black where it
    /// is light.
    pub fn new(picture: &Picture, ink: Ink) -> Self {
        Self {
            light: picture.luminance_over(ink.background()),
            ink,
        }
    }

    /// A source from luminance that is already in linear light, 0 black to
    /// 1 white.
    pub fn from_light(light: LinearImage, ink: Ink) -> Self {
        Self { light, ink }
    }

    /// The side that is the artwork.
    pub fn ink(&self) -> Ink {
        self.ink
    }

    /// The luminance in linear light, 0 black to 1 white.
    pub fn light(&self) -> &LinearImage {
        &self.light
    }

    /// The luminance, given up.
    pub fn into_light(self) -> LinearImage {
        self.light
    }

    /// The dimensions in pixels.
    pub fn size(&self) -> PixelSize {
        self.light.size()
    }

    /// Pixels per row.
    pub fn width(&self) -> u32 {
        self.light.width()
    }

    /// Number of rows.
    pub fn height(&self) -> u32 {
        self.light.height()
    }

    /// The picture on the scale a file stores it in, where the edge of the
    /// artwork is looked for.
    pub fn lightness(&self) -> Lightness {
        self.light.map(|&linear| encode(linear))
    }

    /// The source as an 8-bit grey picture, to look at or to save: what
    /// flattening and straightening have made of the photograph.
    pub fn to_picture(&self) -> Picture {
        let image: GrayImage = self
            .light
            .map(|&linear| color::linear_to_srgb(f64::from(linear)));
        Picture::Gray8(image)
    }
}

/// A first guess at which side of a picture is the artwork, for a person to
/// overrule: the background is taken to be what most of the picture's edge
/// shows.
///
/// - Where most of the edge is clear (a logo on a transparent background),
///   the artwork is whatever is opaque, and it is light if the opaque pixels
///   are light on the whole.
/// - Otherwise the picture is split into its darker and its lighter part,
///   and the part that holds most of the edge is the background.
///
/// A photograph of a page lying on a dark desk has a dark edge and will be
/// guessed wrongly until it is cropped or straightened; that is why this is
/// a suggestion and [`Ink::Dark`] is the default.
pub fn suggest_ink(picture: &Picture) -> Ink {
    let (width, height) = (picture.width(), picture.height());
    let on_edge = |x: u32, y: u32| x == 0 || y == 0 || x + 1 == width || y + 1 == height;
    let luminance = picture.luminance();

    if let Some(alpha) = picture.alpha() {
        let (mut clear, mut edge) = (0u64, 0u64);
        for y in 0..height {
            for x in 0..width {
                if on_edge(x, y) {
                    edge += 1;
                    clear += u64::from(alpha[(x, y)] < 0.5);
                }
            }
        }
        if clear * 2 > edge {
            let (mut sum, mut count) = (0.0f64, 0u64);
            for (&light, &alpha) in luminance.as_slice().iter().zip(alpha.as_slice()) {
                if alpha >= 0.5 {
                    sum += f64::from(encode(light));
                    count += 1;
                }
            }
            return if count > 0 && sum / count as f64 > 0.5 {
                Ink::Light
            } else {
                Ink::Dark
            };
        }
    }

    let lightness = Source::new(picture, Ink::Dark).lightness();
    let level = crate::threshold::otsu(&lightness) as f32;
    let (mut dark, mut edge) = (0u64, 0u64);
    for y in 0..height {
        for x in 0..width {
            if on_edge(x, y) {
                edge += 1;
                dark += u64::from(lightness[(x, y)] < level);
            }
        }
    }
    if dark * 2 > edge {
        Ink::Light
    } else {
        Ink::Dark
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lightness_is_the_scale_a_file_stores() {
        // Every 8-bit code comes back as itself, to a two-hundredth of a code.
        for code in 0..=255u8 {
            let lightness = encode(color::srgb_to_linear(code) as f32);
            let expected = f32::from(code) / 255.0;
            assert!(
                (lightness - expected).abs() < 2e-5,
                "code {code}: {lightness} vs {expected}"
            );
        }
        assert_eq!(encode(0.0), 0.0);
        assert_eq!(encode(1.0), 1.0);
    }

    #[test]
    fn lightness_rises_with_light_and_is_clamped() {
        let mut previous = -1.0;
        for step in 0..=20_000 {
            let lightness = encode(step as f32 / 20_000.0);
            assert!(lightness >= previous, "step {step}");
            previous = lightness;
        }
        assert_eq!(encode(-0.5), 0.0);
        assert_eq!(encode(7.0), 1.0);
        assert_eq!(encode(f32::NAN), 0.0);
        assert_eq!(encode(f32::INFINITY), 1.0);
    }

    /// The platform's power, to compare with within a tolerance.
    #[allow(clippy::disallowed_methods)]
    fn platform_encode(linear: f64) -> f64 {
        if linear <= 0.003_130_8 {
            12.92 * linear
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        }
    }

    #[test]
    fn the_table_follows_the_standard_curve() {
        let mut worst: f64 = 0.0;
        for step in 0..=100_000 {
            let linear = f64::from(step) / 100_000.0;
            let error = (f64::from(encode(linear as f32)) - platform_encode(linear)).abs();
            worst = worst.max(error);
        }
        assert!(worst < 1e-5, "worst error {worst:e}");
    }

    #[test]
    fn a_grey_picture_keeps_its_codes() {
        let picture = Picture::Gray8(Raster::from_vec(4, 1, vec![0, 64, 128, 255]).unwrap());
        let source = Source::new(&picture, Ink::Dark);
        assert_eq!(source.size(), PixelSize::new(4, 1));
        assert_eq!((source.width(), source.height()), (4, 1));
        let lightness = source.lightness();
        for (x, code) in [(0u32, 0.0f32), (1, 64.0), (2, 128.0), (3, 255.0)] {
            assert!((lightness[(x, 0)] - code / 255.0).abs() < 2e-5);
        }
        // And the picture made from it is the picture it was made from.
        assert_eq!(source.to_picture(), picture);
        assert_eq!(source.ink(), Ink::Dark);
    }

    #[test]
    fn transparency_shows_the_background_of_the_ink() {
        // An opaque mid-grey pixel and a clear one.
        let picture =
            Picture::GrayAlpha8(Raster::from_vec(2, 1, vec![[128, 255], [128, 0]]).unwrap());
        let dark = Source::new(&picture, Ink::Dark);
        assert_eq!(dark.light()[(1, 0)], 1.0, "clear is white paper");
        let light = Source::new(&picture, Ink::Light);
        assert_eq!(light.light()[(1, 0)], 0.0, "clear is a black board");
        assert_eq!(dark.light()[(0, 0)], light.light()[(0, 0)]);
        assert_eq!(Ink::Dark.background(), 1.0);
        assert_eq!(Ink::Light.background(), 0.0);
    }

    #[test]
    fn colour_is_weighed_into_luminance() {
        let picture =
            Picture::Rgb8(Raster::from_vec(2, 1, vec![[255, 0, 0], [0, 255, 0]]).unwrap());
        let source = Source::new(&picture, Ink::Dark);
        assert!((source.light()[(0, 0)] - 0.2126).abs() < 1e-6);
        assert!((source.light()[(1, 0)] - 0.7152).abs() < 1e-6);
    }

    fn framed(inside: u8, outside: u8) -> Picture {
        Picture::Gray8(
            Raster::from_fn(16, 16, |x, y| {
                if (4..12).contains(&x) && (4..12).contains(&y) {
                    inside
                } else {
                    outside
                }
            })
            .unwrap(),
        )
    }

    #[test]
    fn the_background_is_what_the_edge_shows() {
        assert_eq!(suggest_ink(&framed(0, 255)), Ink::Dark);
        assert_eq!(suggest_ink(&framed(255, 0)), Ink::Light);
        assert_eq!(suggest_ink(&framed(40, 230)), Ink::Dark);
        assert_eq!(suggest_ink(&framed(230, 40)), Ink::Light);
        // One flat tone: nothing says otherwise, so dark.
        assert_eq!(suggest_ink(&framed(200, 200)), Ink::Dark);
    }

    #[test]
    fn on_a_clear_background_the_artwork_is_what_is_opaque() {
        let logo = |value: u8| {
            Picture::GrayAlpha8(
                Raster::from_fn(16, 16, |x, y| {
                    if (4..12).contains(&x) && (4..12).contains(&y) {
                        [value, 255]
                    } else {
                        // Clear pixels often hold black; it must not count.
                        [0, 0]
                    }
                })
                .unwrap(),
            )
        };
        assert_eq!(suggest_ink(&logo(250)), Ink::Light);
        assert_eq!(suggest_ink(&logo(10)), Ink::Dark);
        // A picture with an alpha channel that is opaque all round is judged
        // by its tones, like any other.
        let opaque = Picture::GrayAlpha8(
            Raster::from_fn(16, 16, |x, y| {
                if (4..12).contains(&x) && (4..12).contains(&y) {
                    [255, 255]
                } else {
                    [0, 255]
                }
            })
            .unwrap(),
        );
        assert_eq!(suggest_ink(&opaque), Ink::Light);
    }

    #[test]
    fn ink_reads_and_serializes_as_a_word() {
        assert_eq!(Ink::Dark.to_string(), "dark");
        assert_eq!(Ink::default(), Ink::Dark);
        assert_eq!(serde_json::to_string(&Ink::Light).unwrap(), "\"light\"");
        assert_eq!(serde_json::from_str::<Ink>("\"dark\"").unwrap(), Ink::Dark);
        assert_eq!(Ink::ALL.len(), 2);
    }
}
