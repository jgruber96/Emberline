//! The burn preview: a predicted picture of the finished piece (brief
//! section 4.5).
//!
//! It is made from the output itself, the raster or the paths that go to the
//! machine, and from two things about the job: the size of the laser's spot
//! and what the material looks like untouched and marked.
//!
//! ```
//! use ember_core::raster::{BitImage, BurnRaster};
//! use ember_core::units::LineInterval;
//! use ember_sim::preview::{self, Appearance, BurnOptions, Spot, View};
//!
//! // A chequer of single dots, 20 mm square at 125 lines per cm.
//! let dots = BitImage::from_fn(250, 250, |x, y| (x + y) % 2 == 0)?;
//! let raster = BurnRaster::dithered(dots, LineInterval::offered(125)?);
//!
//! let wood = &ember_core::material::Material::builtin()[1];
//! let options = BurnOptions {
//!     spot: Spot::new(0.08, 0.08)?,
//!     appearance: Appearance::of(wood),
//!     tone: None,
//! };
//! let view = View::across(raster.physical_size(), 200)?;
//! let preview = preview::render_burn(&raster, &options, &view)?;
//!
//! // Half the dots are on, and at an interval that matches the spot half
//! // the surface is marked: a mid-brown, darker than the bare wood.
//! assert!((preview.mean_mark() - 0.5).abs() < 0.01);
//! assert_eq!(preview.image.width(), 200);
//! # Ok::<(), ember_core::Error>(())
//! ```
//!
//! - [`render_burn`] previews a raster for the laser, dithered or in power.
//! - [`render_art`] previews vector artwork: filled layers and scored ones.
//! - [`compare`] previews two outputs over the same area at the same scale,
//!   for a side-by-side view of two dithers or two line intervals.
//! - [`on_object`] redraws a preview the way it will sit on an object that
//!   is not flat, for the app to wrap round its turnable view.
//!
//! How dots are drawn is [`model`]'s subject; how a measured tone curve is
//! honoured is [`tone`]'s. **The preview is a model, not a promise**, and
//! the interface that shows it says so once.

mod art;
mod compare;
mod expose;
pub mod model;
pub mod tone;

use ember_core::color;
use ember_core::error::{Error, Result};
use ember_core::geometry::{PixelSize, Size};
use ember_core::material::{BurnResult, Material, MaterialFamily};
use ember_core::raster::{BurnPixels, BurnRaster, LinearImage, Raster, RgbImage};
use ember_core::tone::ToneCurve;
use ember_core::vector::Point;
use ember_core::warp::Warp;

pub use art::{ArtOptions, render_art};
pub use compare::{Comparison, compare, side_by_side};
pub use model::Spot;

use expose::{Frame, Levels, expose};
use model::Geometry;

/// The most pixels a preview may have: a preview is for looking at, and a
/// picture this size already takes half a gigabyte to make.
pub const MAX_PIXELS: u64 = 64_000_000;

/// What a material looks like, for drawing a preview: its colour untouched
/// and its colour fully marked, as sRGB.
///
/// The colours carry what "light-burning" and "dark-burning" mean to the
/// eye: on wood the mark is the darker of the two, on slate the lighter.
/// [`Appearance::of`] gives a typical pair for a material; a pair read off a
/// photo of a burned card is the material's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    /// The colour of the material where the laser has not been.
    pub untouched: [u8; 3],
    /// The colour where it is fully marked.
    pub marked: [u8; 3],
}

impl Appearance {
    /// A typical look for `material`: by its id for the built-in materials,
    /// otherwise by its family and which way it burns. These are colours to
    /// draw a believable picture with, not measurements of any one piece.
    pub fn of(material: &Material) -> Self {
        let pair = |untouched, marked| Self { untouched, marked };
        let by_id = match material.id.as_str() {
            "powder-coat" => Some(pair([0x1B, 0x26, 0x33], [0xC4, 0xC8, 0xCC])),
            "wood" => Some(pair([0xDD, 0xC2, 0x9B], [0x3A, 0x25, 0x17])),
            "slate" => Some(pair([0x3B, 0x3F, 0x44], [0xC2, 0xC4, 0xC2])),
            "stone" => Some(pair([0x5A, 0x57, 0x52], [0xD6, 0xD3, 0xCC])),
            "glass" => Some(pair([0x6E, 0x86, 0x8C], [0xEC, 0xF1, 0xF2])),
            "leather" => Some(pair([0xB0, 0x7B, 0x4A], [0x3C, 0x24, 0x15])),
            "black-acrylic" => Some(pair([0x14, 0x14, 0x16], [0xCB, 0xCC, 0xCE])),
            _ => None,
        };
        let look = by_id.unwrap_or_else(|| {
            let typical = match (material.family, material.burn_result) {
                (MaterialFamily::Wood, BurnResult::Dark) => "wood",
                (MaterialFamily::Leather, BurnResult::Dark) => "leather",
                (MaterialFamily::PowderCoat, BurnResult::Light) => "powder-coat",
                (MaterialFamily::StoneAndGlass, BurnResult::Light) => "slate",
                (MaterialFamily::Acrylic, BurnResult::Light) => "black-acrylic",
                _ => return Self::of_burn_result(material.burn_result),
            };
            Material::builtin()
                .iter()
                .find(|known| known.id.as_str() == typical)
                .map_or_else(|| Self::of_burn_result(material.burn_result), Self::of)
        });
        // A material entered as burning the other way from its family's
        // usual look keeps its own burn result.
        if look.burns() == material.burn_result {
            look
        } else {
            Self::of_burn_result(material.burn_result)
        }
    }

    /// A plain look for a material of which only the burn result is known:
    /// pale with a dark mark, or dark with a pale one.
    pub fn of_burn_result(burn: BurnResult) -> Self {
        match burn {
            BurnResult::Dark => Self {
                untouched: [0xD8, 0xD2, 0xC6],
                marked: [0x2E, 0x29, 0x25],
            },
            BurnResult::Light => Self {
                untouched: [0x2E, 0x31, 0x35],
                marked: [0xD0, 0xD2, 0xD4],
            },
        }
    }

    /// Which way these colours burn: light if the mark is the brighter of
    /// the two, dark otherwise.
    pub fn burns(&self) -> BurnResult {
        if color::luminance(self.marked) > color::luminance(self.untouched) {
            BurnResult::Light
        } else {
            BurnResult::Dark
        }
    }

    /// The colour of an area that is `mark` of the way from untouched to
    /// fully marked, the two mixed in linear light: an area half covered
    /// with marks reflects half-way between the two.
    pub fn at(&self, mark: f64) -> [u8; 3] {
        let mark = if mark.is_nan() {
            0.0
        } else {
            mark.clamp(0.0, 1.0)
        };
        std::array::from_fn(|channel| {
            let untouched = color::srgb_to_linear(self.untouched[channel]);
            let marked = color::srgb_to_linear(self.marked[channel]);
            color::linear_to_srgb(untouched + (marked - untouched) * mark)
        })
    }
}

/// Which part of the artwork a preview shows, and how finely: a rectangle of
/// the artwork's page, in millimetres, and the picture's size in pixels.
/// Pixels are square.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    origin: Point,
    mm_per_px: f64,
    size: PixelSize,
}

impl View {
    /// A view whose top-left corner is at `origin` on the page, in
    /// millimetres, with pixels `mm_per_px` on a side. The view may reach
    /// past the page; nothing is marked there.
    pub fn new(origin: Point, mm_per_px: f64, size: PixelSize) -> Result<Self> {
        let mut problems = ember_core::error::Problems::new();
        problems.require(origin.is_finite(), "origin", "must be finite");
        problems.require_positive("mm_per_px", mm_per_px);
        problems.require(
            size.width >= 1 && size.height >= 1,
            "size",
            "must be at least one pixel each way",
        );
        problems.require(
            size.pixel_count() <= MAX_PIXELS,
            "size",
            format!(
                "{size} is more than the {} megapixels a preview may have",
                MAX_PIXELS / 1_000_000
            ),
        );
        problems.finish("view")?;
        Ok(Self {
            origin,
            mm_per_px,
            size,
        })
    }

    /// The whole of a page `size_mm`, `width_px` pixels across and as many
    /// down as that scale makes it.
    pub fn across(size_mm: Size, width_px: u32) -> Result<Self> {
        Self::check_page(size_mm)?;
        if width_px == 0 {
            return Err(Error::invalid(
                "view",
                "width",
                "must be at least one pixel",
            ));
        }
        let mm_per_px = size_mm.width.get() / f64::from(width_px);
        let height = pixels(size_mm.height.get() / mm_per_px)?;
        Self::new(Point::ZERO, mm_per_px, PixelSize::new(width_px, height))
    }

    /// The whole of a page `size_mm` at `px_per_mm` pixels to the
    /// millimetre.
    pub fn at_scale(size_mm: Size, px_per_mm: f64) -> Result<Self> {
        Self::check_page(size_mm)?;
        if !(px_per_mm.is_finite() && px_per_mm > 0.0) {
            return Err(Error::invalid("view", "scale", "must be greater than zero"));
        }
        let size = PixelSize::new(
            pixels(size_mm.width.get() * px_per_mm)?,
            pixels(size_mm.height.get() * px_per_mm)?,
        );
        Self::new(Point::ZERO, 1.0 / px_per_mm, size)
    }

    fn check_page(size_mm: Size) -> Result<()> {
        if size_mm.is_positive() {
            Ok(())
        } else {
            Err(Error::invalid(
                "view",
                "page",
                "the page must have a size greater than zero",
            ))
        }
    }

    /// The top-left corner of the view on the page, in millimetres.
    pub fn origin(&self) -> Point {
        self.origin
    }

    /// The side of one pixel, in millimetres.
    pub fn mm_per_px(&self) -> f64 {
        self.mm_per_px
    }

    /// The size of the picture in pixels.
    pub fn size(&self) -> PixelSize {
        self.size
    }

    /// The part of the page the view covers, in millimetres.
    pub fn size_mm(&self) -> Size {
        Size::new(
            f64::from(self.size.width) * self.mm_per_px,
            f64::from(self.size.height) * self.mm_per_px,
        )
    }
}

/// A length in pixels as a whole number of them: rounded up, so that the
/// last pixel may reach a little past the page, and at least one. A length
/// that is a whole number give or take rounding is that number.
fn pixels(length: f64) -> Result<u32> {
    let whole = (length - 1e-9).ceil().max(1.0);
    if whole.is_finite() && whole <= f64::from(u32::MAX) {
        Ok(whole as u32)
    } else {
        Err(Error::invalid(
            "view",
            "size",
            "the picture would be too large",
        ))
    }
}

/// What a preview of a raster is drawn with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BurnOptions<'a> {
    /// The laser's spot.
    pub spot: Spot,
    /// The material's two colours.
    pub appearance: Appearance,
    /// The material's measured response for this kind of raster, from the
    /// logbook, if there is one. With it the preview is held to what was
    /// measured ([`tone`]); without, it shows what the spot and the line
    /// interval alone predict.
    pub tone: Option<&'a ToneCurve>,
}

/// A predicted picture of the finished piece.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    /// The picture, as sRGB.
    pub image: RgbImage,
    /// How strongly each pixel is marked: 0 untouched, 1 fully marked. This
    /// is the mean over the pixel's square, in linear light.
    pub mark: LinearImage,
    /// The part of the artwork the picture shows.
    pub view: View,
}

impl Preview {
    /// The mean mark over the whole picture: the share of the surface that
    /// is marked.
    pub fn mean_mark(&self) -> f64 {
        let sum: f64 = self
            .mark
            .as_slice()
            .iter()
            .map(|&mark| f64::from(mark))
            .sum();
        sum / self.mark.as_slice().len() as f64
    }

    /// Makes the picture from a plane of marks, one for each pixel of
    /// `view`.
    pub(crate) fn from_marks(marks: &[f64], view: View, appearance: Appearance) -> Result<Self> {
        // The colour depends on the mark alone, so it is worked out for
        // four thousand marks and looked up for the rest.
        const STEPS: usize = 4096;
        let colors: Vec<[u8; 3]> = (0..=STEPS)
            .map(|step| appearance.at(step as f64 / STEPS as f64))
            .collect();
        let PixelSize { width, height } = view.size;
        let clamped = |mark: f64| {
            if mark.is_nan() {
                0.0
            } else {
                mark.clamp(0.0, 1.0)
            }
        };
        let image = Raster::from_vec(
            width,
            height,
            marks
                .iter()
                .map(|&mark| colors[(clamped(mark) * STEPS as f64).round() as usize])
                .collect(),
        )?;
        let mark = Raster::from_vec(
            width,
            height,
            marks.iter().map(|&mark| clamped(mark) as f32).collect(),
        )?;
        Ok(Self { image, mark, view })
    }
}

/// Previews a raster for the laser: the picture the burn is predicted to
/// leave on the material, over the part of it that `view` shows.
///
/// The raster's own pitch is its line interval; nothing is resampled. See
/// [`model`] for how dots are drawn and [`tone`] for what a tone curve
/// changes.
pub fn render_burn(raster: &BurnRaster, options: &BurnOptions<'_>, view: &View) -> Result<Preview> {
    let levels: &dyn Levels = match &raster.pixels {
        BurnPixels::Dithered(image) => image,
        BurnPixels::Grayscale(image) => image,
    };
    let dithered = matches!(raster.pixels, BurnPixels::Dithered(_));
    let curve = options.tone;
    // For a dithered raster the curve answers for the share of dots in an
    // area; for one that varies power, for each pixel's level.
    let response = |level: f64| curve.map_or(level, |curve| curve.response(level));
    let whole = |level: f64| level;
    let asked: Option<&dyn Fn(f64) -> f64> = match (curve, dithered) {
        (None, _) => None,
        (Some(_), true) => Some(&whole),
        (Some(_), false) => Some(&response),
    };
    let marks = marks_of(
        levels,
        raster.pitch.mm(),
        options.spot,
        view,
        asked,
        curve.filter(|_| dithered),
    )?;
    Preview::from_marks(&marks, *view, options.appearance)
}

/// The mean mark over each pixel of `view` for a grid of levels at
/// `pitch_mm`, held to what was measured if `asked` says what to measure.
pub(crate) fn marks_of(
    levels: &dyn Levels,
    pitch_mm: f64,
    spot: Spot,
    view: &View,
    asked: Option<&dyn Fn(f64) -> f64>,
    curve: Option<&ToneCurve>,
) -> Result<Vec<f64>> {
    let geometry = Geometry::new(pitch_mm, spot)?;
    let step = view.mm_per_px / pitch_mm;
    let (width, height) = (view.size.width as usize, view.size.height as usize);
    // Holding to a curve looks at the pixels around each one, so the
    // picture is made with a border and the border cut off.
    let radius = if asked.is_some() {
        tone::radius(step)
    } else {
        0
    };
    let border = 2 * radius;
    let frame = Frame {
        x0: view.origin.x / pitch_mm - border as f64 * step,
        y0: view.origin.y / pitch_mm - border as f64 * step,
        step,
        width: width + 2 * border,
        height: height + 2 * border,
    };
    let mut exposure = expose(levels, &geometry, &frame, asked);
    if asked.is_some() {
        tone::hold(
            &mut exposure.mark,
            &exposure.asked,
            frame.width,
            frame.height,
            radius,
            curve,
        );
    }
    if border == 0 {
        return Ok(exposure.mark);
    }
    Ok(exposure
        .mark
        .chunks_exact(frame.width)
        .skip(border)
        .take(height)
        .flat_map(|row| row[border..border + width].iter().copied())
        .collect())
}

/// Redraws a preview of the output as it will sit on the object: the
/// preview of the design's page, each of whose points shows what the output
/// holds where that point is drawn.
///
/// On a flat job the two are the same and `preview` is returned as it is.
/// On a tapered tumbler the output is drawn with its rows stretched, and
/// this undoes the stretch, which is what the object itself does. The app
/// wraps the result round its turnable view (brief section 4.5).
///
/// `preview` must show the whole of the output's page. The result shows the
/// whole of the design's page at the same scale.
pub fn on_object(preview: &Preview, warp: &dyn Warp, appearance: Appearance) -> Result<Preview> {
    if warp.is_identity() {
        return Ok(preview.clone());
    }
    let source = &preview.view;
    let view = View::at_scale(warp.design_size(), 1.0 / source.mm_per_px)?;
    let (width, height) = (view.size.width, view.size.height);
    let (source_width, source_height) =
        (f64::from(source.size.width), f64::from(source.size.height));
    let mut marks = Vec::with_capacity(width as usize * height as usize);
    for y in 0..height {
        for x in 0..width {
            let design = Point::new(
                (f64::from(x) + 0.5) * view.mm_per_px,
                (f64::from(y) + 0.5) * view.mm_per_px,
            );
            let output = warp.output_point(design);
            // Where that is in the preview's pixels, measured from the
            // centre of its first pixel.
            let at_x = (output.x - source.origin.x) / source.mm_per_px - 0.5;
            let at_y = (output.y - source.origin.y) / source.mm_per_px - 0.5;
            let inside = at_x >= -0.5
                && at_y >= -0.5
                && at_x <= source_width - 0.5
                && at_y <= source_height - 0.5;
            marks.push(if inside {
                blend(&preview.mark, at_x, at_y)
            } else {
                // Not a number, or off the output's page: nothing is
                // engraved there.
                0.0
            });
        }
    }
    Preview::from_marks(&marks, view, appearance)
}

/// The value of `plane` at a point given in pixels from the centre of its
/// first pixel, blended from the four pixels around it. Past the outermost
/// centres the edge is repeated.
fn blend(plane: &LinearImage, x: f64, y: f64) -> f64 {
    let x = x.clamp(0.0, f64::from(plane.width() - 1));
    let y = y.clamp(0.0, f64::from(plane.height() - 1));
    let (left, top) = (x.floor(), y.floor());
    let (across, down) = (x - left, y - top);
    let (left, top) = (left as u32, top as u32);
    let right = (left + 1).min(plane.width() - 1);
    let bottom = (top + 1).min(plane.height() - 1);
    let value = |x: u32, y: u32| f64::from(plane[(x, y)]);
    let upper = value(left, top) * (1.0 - across) + value(right, top) * across;
    let lower = value(left, bottom) * (1.0 - across) + value(right, bottom) * across;
    upper * (1.0 - down) + lower * down
}

#[cfg(test)]
mod tests;
