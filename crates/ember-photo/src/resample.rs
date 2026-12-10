//! The one resample: the picture put on the machine grid, through the warp.
//!
//! The raster for the machine has a pixel pitch equal to the job's line
//! interval, so one pixel is one laser line and xTool Studio never has to
//! resample (brief section 4.2, "the single most important quality rule").
//! This module is where the picture is brought to that grid, and it is the
//! only resample a photo ever gets: cropping, turning, sizing and the
//! correction for an object that is not flat all happen in it.
//!
//! # What is exact about it
//!
//! - **The grid.** The raster has `interval.grid_size(warp.output_size())`
//!   pixels, and pixel `(i, j)` is the point `((i + 0.5) * pitch,
//!   (j + 0.5) * pitch)` of the output page. Nothing else in Emberline
//!   decides either.
//! - **Each pixel is sampled where the warp says.** The centre of the pixel
//!   is put through [`Warp::design_point`], and the [`Frame`] says which
//!   point of the picture that is. Where it is no point of the design, or no
//!   point of the picture, the pixel is blank: not covered, never burned.
//! - **A picture already on the grid passes through untouched.** If one
//!   pixel of the picture lands exactly on one pixel of the raster, the
//!   raster holds the picture's own values, bit for bit.
//! - **A flat tone stays that tone exactly**, at any size, turn or warp, and
//!   a steady ramp stays a steady ramp wherever the picture is enlarged, or
//!   reduced by a whole number.
//!
//! # How a pixel is sampled
//!
//! Each pixel of the raster covers a patch of the picture: its *footprint*.
//! Where the picture is being made smaller the footprint spans several of
//! its pixels, and all of them are averaged, so that no detail is skipped
//! and none turns into false patterns. Where it is being enlarged the
//! footprint is smaller than a pixel, and the value is found between the
//! nearest ones.
//!
//! The two are one rule: the picture's pixels are weighed by the cubic
//! kernel of Catmull and Rom (1974; it is the kernel of Keys, "Cubic
//! convolution interpolation for digital image processing", 1981, with
//! a = -1/2), stretched along each direction of the picture to the width of
//! the footprint there, and never narrower than one picture pixel. At a
//! width of one pixel that is cubic interpolation, which is what lets a
//! picture already on the grid through untouched. Wider, it is an average
//! over the footprint and a little beyond that tails off smoothly, which a
//! plain average over the footprint does not: tried here first, a plain
//! average let nearly a third of a pattern of one-pixel stripes through as
//! false stripes of another width when reducing 2.6 to 1, and this kernel
//! lets through a hundredth. A test holds it under a twentieth at any size.
//!
//! The width of the footprint is measured at every pixel, along each
//! direction of the picture, from how far the warp and the frame move from
//! that pixel to its neighbours. So a tapered tumbler, whose rows are drawn
//! at different widths, is averaged by the right amount in each row.
//!
//! The kernel dips a little below zero, as every kernel that keeps detail
//! does, so beside a hard edge a pixel can come out a few hundredths
//! beyond the tones on either side of it; what goes beyond black or white is
//! cut off. The weights always sum to one, which is why a flat tone stays
//! flat.
//!
//! All of it is in linear light: a pixel that is half white and half black
//! comes out as half the light, not as the mid-grey of a file.

use ember_core::color;
use ember_core::error::{Error, Result};
use ember_core::geometry::{PixelSize, Size};
use ember_core::raster::{LinearImage, Picture, Raster};
use ember_core::units::LineInterval;
use ember_core::vector::Point;
use ember_core::warp::Warp;

use crate::frame::{Frame, Placement};
use crate::source::Source;
use crate::threads;

/// The most pixels a raster may have: a gibibyte of them as they are held
/// here, four bytes each. The whole bed of the S1 at the finest interval
/// Emberline offers is a little over half of that.
pub const MAX_PIXELS: u64 = (1 << 30) / 4;

/// How close, in picture pixels, a position must be to the centre or the
/// edge of a pixel, or a footprint to a whole number of pixels, to be taken
/// as exactly that. It forgives the last bits of the arithmetic that led
/// there, so that what is exact on paper is exact in the result; it is far
/// too little to move anything.
const SNAP: f64 = 1e-9;

/// How far the kernel reaches either side of its centre, in footprints.
const REACH: f64 = 2.0;

/// The most a warp is believed to stretch or squeeze the page between one
/// pixel and the next. A sound warp comes nowhere near it; the bound keeps
/// the footprint, and with it the work, within reason where a warp runs
/// wild.
const MOST_STRETCH: f64 = 16.0;

/// Below this much coverage a pixel is blank.
const LEAST_COVERAGE: f64 = 1e-6;

/// A picture on a grid, in linear light: what the resample makes, what the
/// tone adjustments work on, and what is turned into burn.
///
/// Each pixel has a luminance from 0 black to 1 white and a coverage from 0
/// to 1. A pixel with no coverage is blank: nothing of the picture landed
/// there, and the laser leaves it alone whatever the material.
#[derive(Debug, Clone, PartialEq)]
pub struct Sampled {
    luminance: LinearImage,
    coverage: Option<LinearImage>,
    pitch_mm: f64,
}

impl Sampled {
    /// A picture on a grid of `pitch_mm` millimetres from one pixel to the
    /// next: its `luminance`, and its `coverage` if not every pixel is
    /// covered whole.
    ///
    /// Fails if the two are not the same size, or if the pitch is not
    /// greater than zero. Values outside 0 to 1 are clamped, and one that is
    /// not a number counts as 0.
    pub fn new(
        mut luminance: LinearImage,
        coverage: Option<LinearImage>,
        pitch_mm: f64,
    ) -> Result<Self> {
        if !(pitch_mm.is_finite() && pitch_mm > 0.0) {
            return Err(Error::invalid(
                "picture on a grid",
                "pitch_mm",
                "must be greater than zero",
            ));
        }
        let unit = |value: f32| {
            if value.is_nan() {
                0.0
            } else {
                value.clamp(0.0, 1.0)
            }
        };
        for value in luminance.as_mut_slice() {
            *value = unit(*value);
        }
        let coverage = match coverage {
            None => None,
            Some(mut coverage) => {
                if coverage.size() != luminance.size() {
                    return Err(Error::invalid(
                        "picture on a grid",
                        "coverage",
                        format!(
                            "is {} but the picture is {}",
                            coverage.size(),
                            luminance.size()
                        ),
                    ));
                }
                for value in coverage.as_mut_slice() {
                    *value = unit(*value);
                }
                whole_or(coverage)
            }
        };
        Ok(Self {
            luminance,
            coverage,
            pitch_mm,
        })
    }

    /// The luminance of every pixel, in linear light, 0 black to 1 white.
    pub fn luminance(&self) -> &LinearImage {
        &self.luminance
    }

    /// The coverage of every pixel, 0 blank to 1 covered; `None` when every
    /// pixel is covered whole.
    pub fn coverage(&self) -> Option<&LinearImage> {
        self.coverage.as_ref()
    }

    /// The distance from one pixel to the next, in millimetres.
    pub fn pitch_mm(&self) -> f64 {
        self.pitch_mm
    }

    /// The dimensions in pixels.
    pub fn size(&self) -> PixelSize {
        self.luminance.size()
    }

    /// The size the grid covers: its pixel dimensions times its pitch.
    pub fn physical_size(&self) -> Size {
        let size = self.size();
        Size::new(
            f64::from(size.width) * self.pitch_mm,
            f64::from(size.height) * self.pitch_mm,
        )
    }

    /// The luminance for writing, with the coverage beside it, for the
    /// stages of this crate that change the picture in place.
    pub(crate) fn planes_mut(&mut self) -> (&mut LinearImage, Option<&LinearImage>) {
        (&mut self.luminance, self.coverage.as_ref())
    }

    /// The picture for showing on a screen or writing as a preview: 8-bit
    /// grey, encoded as sRGB, with the coverage as its alpha channel where
    /// not every pixel is covered.
    pub fn to_picture(&self) -> Picture {
        let encode = |luminance: f32| color::linear_to_srgb(f64::from(luminance));
        match &self.coverage {
            None => Picture::Gray8(self.luminance.map(|&value| encode(value))),
            Some(coverage) => {
                let pixels = self
                    .luminance
                    .as_slice()
                    .iter()
                    .zip(coverage.as_slice())
                    // Coverage is from 0 to 1, so the product is from 0 to
                    // 255.5 and the cast keeps the whole part.
                    .map(|(&value, &kept)| [encode(value), (kept * 255.0 + 0.5) as u8])
                    .collect();
                let size = self.size();
                Picture::GrayAlpha8(
                    Raster::from_vec(size.width, size.height, pixels)
                        .expect("as many pixels as the picture it was made from"),
                )
            }
        }
    }
}

/// `coverage`, or nothing if every pixel is covered whole.
fn whole_or(coverage: LinearImage) -> Option<LinearImage> {
    if coverage.as_slice().iter().all(|&value| value >= 1.0) {
        None
    } else {
        Some(coverage)
    }
}

/// Puts `source` on the machine grid of `interval`, framed as `frame` says
/// and through `warp` (for a flat job, [`ember_core::warp::Identity`]). This
/// is the one resample of the photo pipeline.
///
/// The raster has `interval.grid_size(warp.output_size())` pixels and a
/// pitch of exactly `interval`. The picture is laid on the page of
/// `warp.design_size()`.
///
/// Fails if `interval` is not one that Emberline offers (whole lines per cm
/// from 10 to 300), if a page has no size, if the frame cannot be used, or
/// if the raster would be larger than [`MAX_PIXELS`].
pub fn to_machine_grid<W: Warp + ?Sized>(
    source: &Source,
    frame: &Frame,
    warp: &W,
    interval: LineInterval,
) -> Result<Sampled> {
    interval.check_offered()?;
    let output = positive(warp.output_size(), "output size")?;
    let size = interval.grid_size(output)?;
    to_grid(source, frame, warp, size, interval.mm())
}

/// Puts `source` on a grid of `size` pixels, `pitch_mm` millimetres from one
/// to the next, which need not be a machine grid: this is how a preview at
/// screen resolution is made. [`preview_grid`] gives a grid of a wanted
/// width. For the raster that goes to the laser use [`to_machine_grid`].
pub fn to_grid<W: Warp + ?Sized>(
    source: &Source,
    frame: &Frame,
    warp: &W,
    size: PixelSize,
    pitch_mm: f64,
) -> Result<Sampled> {
    to_grid_on(source, frame, warp, size, pitch_mm, threads::available())
}

/// A grid that shows the whole of an output page of `output` millimetres
/// with its longer side `longest_px` pixels long: its size in pixels and its
/// pitch, for [`to_grid`].
pub fn preview_grid(output: Size, longest_px: u32) -> Result<(PixelSize, f64)> {
    let output = positive(output, "output size")?;
    if longest_px == 0 {
        return Err(Error::invalid("preview", "size", "must be 1 pixel or more"));
    }
    let (width, height) = (output.width.get(), output.height.get());
    let pitch = width.max(height) / f64::from(longest_px);
    // The longer side is `longest_px` exactly; the other is at least 1.
    let pixels = |length: f64| (length / pitch).round().clamp(1.0, f64::from(longest_px)) as u32;
    Ok((PixelSize::new(pixels(width), pixels(height)), pitch))
}

fn positive(size: Size, what: &str) -> Result<Size> {
    if size.is_positive() {
        Ok(size)
    } else {
        Err(Error::invalid(
            what,
            "",
            "both dimensions must be greater than zero",
        ))
    }
}

/// [`to_grid`] on a stated number of threads. The result is the same for
/// any number.
pub(crate) fn to_grid_on<W: Warp + ?Sized>(
    source: &Source,
    frame: &Frame,
    warp: &W,
    size: PixelSize,
    pitch_mm: f64,
    threads: usize,
) -> Result<Sampled> {
    if !(pitch_mm.is_finite() && pitch_mm > 0.0) {
        return Err(Error::invalid("grid", "pitch", "must be greater than zero"));
    }
    if size.pixel_count() > MAX_PIXELS {
        return Err(Error::invalid(
            "grid",
            "",
            format!(
                "{size} is {} megapixels; the most a raster may have is {}",
                size.pixel_count() / 1_000_000,
                MAX_PIXELS / 1_000_000
            ),
        ));
    }
    let design = positive(warp.design_size(), "design size")?;
    let placement = Placement::new(frame, source.size(), design)?;
    let job = Job {
        source,
        placement: &placement,
        warp,
        width: size.width as usize,
        pitch: pitch_mm,
        flat: warp.is_identity(),
    };

    let mut luminance = Raster::new(size.width, size.height, 0.0f32)?;
    // Where a pixel can be blank or covered in part, the coverage is kept
    // beside the luminance. Only a picture that is kept whole and laid
    // straight on a flat page is known beforehand to cover every pixel it
    // touches, and then the columns and rows say whether any is missed.
    let straight = match (job.flat, placement.straight()) {
        (true, Some(along)) => Some(Straight::new(&job, size, along)),
        _ => None,
    };
    let needs_coverage = match &straight {
        Some(straight) => !(source.is_opaque() && straight.covers_everything()),
        None => true,
    };
    let mut coverage = if needs_coverage {
        Some(Raster::new(size.width, size.height, 0.0f32)?)
    } else {
        None
    };

    threads::each_band_of_two(
        luminance.as_mut_slice(),
        coverage.as_mut().map(Raster::as_mut_slice),
        job.width,
        threads,
        |first_row, luminance, coverage| match &straight {
            Some(straight) => straight.band(&job, first_row, luminance, coverage),
            None => job.band(first_row, luminance, coverage),
        },
    );

    Ok(Sampled {
        luminance,
        coverage: coverage.and_then(whole_or),
        pitch_mm,
    })
}

/// A source at reduced size, for quick previews: its longer side at most
/// `longest_px` pixels, every new pixel a weighted average of the old ones
/// round it. A source that is already that small is returned as it is.
///
/// It is for looking at. The raster that goes to the laser is always made
/// from the full picture.
pub fn reduced(source: &Source, longest_px: u32) -> Result<Source> {
    let size = source.size();
    if longest_px == 0 {
        return Err(Error::invalid("preview", "size", "must be 1 pixel or more"));
    }
    if size.width.max(size.height) <= longest_px {
        return Ok(source.clone());
    }
    let page = Size::new(f64::from(size.width), f64::from(size.height));
    let (small, pitch) = preview_grid(page, longest_px)?;
    let warp = ember_core::warp::Identity::new(page);
    let frame = Frame {
        fit: crate::frame::Fit::Stretch,
        ..Frame::default()
    };
    let sampled = to_grid(source, &frame, &warp, small, pitch)?;
    // Back to luminance times coverage, which is how a source holds it.
    let Sampled {
        mut luminance,
        coverage,
        ..
    } = sampled;
    if let Some(coverage) = &coverage {
        for (value, &kept) in luminance.as_mut_slice().iter_mut().zip(coverage.as_slice()) {
            *value *= kept;
        }
    }
    Ok(Source::from_planes(luminance, coverage))
}

/// `value`, or the multiple of a half it is within [`SNAP`] of: the centre
/// or the edge of a pixel.
fn snap_to_half(value: f64) -> f64 {
    let doubled = value * 2.0;
    let whole = doubled.round();
    if (doubled - whole).abs() <= 2.0 * SNAP {
        whole / 2.0
    } else {
        value
    }
}

/// `value`, or the whole number it is within [`SNAP`] of.
fn snap_to_whole(value: f64) -> f64 {
    let whole = value.round();
    if (value - whole).abs() <= SNAP {
        whole
    } else {
        value
    }
}

/// The cubic kernel of Catmull and Rom: 1 at no distance, 0 at every other
/// whole distance, a little below 0 between 1 and 2, and nothing from 2 on.
/// It is the cubic convolution kernel of Keys (1981) with a = -1/2.
fn kernel(distance: f64) -> f64 {
    let distance = distance.abs();
    if distance < 1.0 {
        (1.5 * distance - 2.5) * distance * distance + 1.0
    } else if distance < REACH {
        ((-0.5 * distance + 2.5) * distance - 4.0) * distance + 2.0
    } else {
        0.0
    }
}

/// The weights of the picture pixels along one direction, for a footprint
/// centred at `centre` and `extent` wide, both in picture pixels, in a
/// picture `len` pixels long: the kernel stretched to the footprint. They
/// are written to `weights`, sum to 1, and belong to the pixels from the
/// returned index on.
///
/// A pixel beyond either end of the picture is taken to repeat the last
/// one, so its weight goes to that.
fn taps(centre: f64, extent: f64, len: usize, weights: &mut Vec<f64>) -> usize {
    weights.clear();
    let last = (len - 1) as f64;
    // A footprint wider than twice the picture says no more than one that
    // wide, and the bound keeps the work bounded where a warp runs wild.
    let extent = extent.clamp(1.0, 2.0 * len as f64 + 4.0);
    let centre = centre.clamp(-1.0, len as f64 + 1.0);
    let reach = REACH * extent;
    // Pixel `k` has its centre at `k + 0.5`; these are the first and the
    // last whose centre the kernel can reach.
    let from = (centre - reach - 0.5).ceil();
    let to = (centre + reach - 0.5).floor();
    let first = from.clamp(0.0, last);
    let count = (to.clamp(0.0, last) - first) as usize + 1;
    weights.resize(count, 0.0);
    let mut k = from;
    while k <= to {
        let weight = kernel((k + 0.5 - centre) / extent);
        weights[(k.clamp(0.0, last) - first) as usize] += weight;
        k += 1.0;
    }

    // Pixels that weigh nothing at either end are left out, so that a
    // picture already on the grid is read one pixel at a time.
    let mut start = 0;
    while start + 1 < weights.len() && weights[start] == 0.0 {
        start += 1;
    }
    let mut end = weights.len();
    while end > start + 1 && weights[end - 1] == 0.0 {
        end -= 1;
    }
    weights.truncate(end);
    weights.drain(..start);
    let first = first as usize + start;

    let sum: f64 = weights.iter().sum();
    if sum.is_finite() && sum > 0.0 {
        for weight in weights.iter_mut() {
            *weight /= sum;
        }
        first
    } else {
        // Not reached for a footprint of at least one pixel; the nearest
        // pixel is the answer that cannot be wrong.
        weights.clear();
        weights.push(1.0);
        (centre.floor().clamp(0.0, last)) as usize
    }
}

/// The sum over the picture pixels from `(x, y)` on of `plane`, weighted
/// `across` along each row and `down` from row to row.
fn weigh(plane: &LinearImage, x: usize, across: &[f64], y: usize, down: &[f64]) -> f64 {
    let width = plane.width() as usize;
    let pixels = plane.as_slice();
    let mut total = 0.0;
    for (row, &weight) in down.iter().enumerate() {
        let start = (y + row) * width + x;
        let mut sum = 0.0;
        for (&value, &across) in pixels[start..start + across.len()].iter().zip(across) {
            sum += f64::from(value) * across;
        }
        total += weight * sum;
    }
    total
}

/// Everything one resample works from.
struct Job<'a, W: ?Sized> {
    source: &'a Source,
    placement: &'a Placement,
    warp: &'a W,
    /// Pixels in a row of the raster.
    width: usize,
    /// Millimetres from one pixel of the raster to the next.
    pitch: f64,
    /// Whether the warp is the identity.
    flat: bool,
}

/// The centre of pixel `index` of the raster along either direction, in
/// millimetres of the output page.
fn centre(index: f64, pitch: f64) -> f64 {
    (index + 0.5) * pitch
}

impl<W: Warp + ?Sized> Job<'_, W> {
    /// The value of one pixel of the raster whose centre shows the point
    /// `(x, y)` of the picture, with footprints `across` and `down`: its
    /// luminance and its coverage.
    fn pixel(&self, (x, across): (usize, &[f64]), (y, down): (usize, &[f64])) -> (f32, f32) {
        let light = weigh(self.source.premultiplied(), x, across, y, down);
        match self.source.coverage() {
            None => (light.clamp(0.0, 1.0) as f32, 1.0),
            Some(coverage) => {
                let kept = weigh(coverage, x, across, y, down);
                if kept > LEAST_COVERAGE {
                    ((light / kept).clamp(0.0, 1.0) as f32, kept.min(1.0) as f32)
                } else {
                    (0.0, 0.0)
                }
            }
        }
    }

    /// The spread of a pixel's footprint along each direction of the
    /// picture, in picture pixels, given how the design point moves from
    /// one pixel of the raster to the next: `[x by column, x by row, y by
    /// column, y by row]`, in millimetres per millimetre.
    fn spread(&self, moves: [f64; 4]) -> (f64, f64) {
        let rate = self.placement.rate();
        let pitch = self.pitch;
        let by_column = (
            (rate[0] * moves[0] + rate[1] * moves[2]) * pitch,
            (rate[2] * moves[0] + rate[3] * moves[2]) * pitch,
        );
        let by_row = (
            (rate[0] * moves[1] + rate[1] * moves[3]) * pitch,
            (rate[2] * moves[1] + rate[3] * moves[3]) * pitch,
        );
        let across = (by_column.0 * by_column.0 + by_row.0 * by_row.0).sqrt();
        let down = (by_column.1 * by_column.1 + by_row.1 * by_row.1).sqrt();
        (extent(across), extent(down))
    }

    /// Fills rows of the raster from `first_row` on, one pixel at a time:
    /// the way that works for any warp and any turn.
    fn band(&self, first_row: usize, luminance: &mut [f32], coverage: Option<&mut [f32]>) {
        let width = self.width;
        let mut coverage = coverage;
        let (mut across, mut down) = (Vec::new(), Vec::new());
        // The design points of the row above, this row and the row below,
        // each with one pixel more at either end, from which the footprint
        // is measured. A flat page needs none.
        let mut rows: [Vec<Point>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        if !self.flat {
            self.design_row(first_row as f64 - 1.0, &mut rows[0]);
            self.design_row(first_row as f64, &mut rows[1]);
        }
        for (offset, row) in luminance.chunks_exact_mut(width).enumerate() {
            let j = (first_row + offset) as f64;
            if !self.flat {
                self.design_row(j + 1.0, &mut rows[2]);
            }
            for (i, value) in row.iter_mut().enumerate() {
                let (design, moves) = if self.flat {
                    (
                        Point::new(centre(i as f64, self.pitch), centre(j, self.pitch)),
                        [1.0, 0.0, 0.0, 1.0],
                    )
                } else {
                    (rows[1][i + 1], self.moves(&rows, i + 1))
                };
                let sampled = self.placement.locate(design).map(|(x, y)| {
                    let (wide, high) = self.spread(moves);
                    let x_first = taps(
                        snap_to_half(x),
                        wide,
                        self.source.size().width as usize,
                        &mut across,
                    );
                    let y_first = taps(
                        snap_to_half(y),
                        high,
                        self.source.size().height as usize,
                        &mut down,
                    );
                    self.pixel((x_first, &across), (y_first, &down))
                });
                let (light, kept) = sampled.unwrap_or((0.0, 0.0));
                *value = light;
                if let Some(coverage) = coverage.as_deref_mut() {
                    coverage[offset * width + i] = kept;
                }
            }
            rows.rotate_left(1);
        }
    }

    /// The design points of raster row `j` (which may be the row above the
    /// first or below the last), from the pixel before its first to the one
    /// after its last.
    fn design_row(&self, j: f64, row: &mut Vec<Point>) {
        row.clear();
        let y = centre(j, self.pitch);
        row.extend((0..self.width + 2).map(|column| {
            let x = centre(column as f64 - 1.0, self.pitch);
            self.warp.design_point(Point::new(x, y))
        }));
    }

    /// How the design point moves from the pixel at `column` of the middle
    /// row of `rows` to its neighbours, measured across the two on either
    /// side of it: `[x by column, x by row, y by column, y by row]` in
    /// millimetres per millimetre.
    fn moves(&self, rows: &[Vec<Point>; 3], column: usize) -> [f64; 4] {
        let here = rows[1][column];
        let by_column = slope(rows[1][column - 1], here, rows[1][column + 1], self.pitch);
        let by_row = slope(rows[0][column], here, rows[2][column], self.pitch);
        [by_column.0, by_row.0, by_column.1, by_row.1]
    }
}

/// The rate at which a point moves, per millimetre, given where it is one
/// pixel `before`, `here` and one pixel `after`. Where a neighbour is not a
/// point at all the other one is used alone, and where neither is, nothing
/// is known and the rate is taken as none.
///
/// The rate is rounded to a part in two to the thirtieth: a warp that
/// changes nothing then measures as exactly that, last bits of arithmetic
/// aside, and gives the result the identity gives. It is also kept within
/// [`MOST_STRETCH`].
fn slope(before: Point, here: Point, after: Point, pitch: f64) -> (f64, f64) {
    const GRAIN: f64 = (1u64 << 30) as f64;
    let (from, to, steps) = match (before.is_finite(), after.is_finite()) {
        (true, true) => (before, after, 2.0),
        (true, false) => (before, here, 1.0),
        (false, true) => (here, after, 1.0),
        (false, false) => return (0.0, 0.0),
    };
    let round = |rate: f64| {
        if rate.is_finite() {
            ((rate * GRAIN).round() / GRAIN).clamp(-MOST_STRETCH, MOST_STRETCH)
        } else {
            0.0
        }
    };
    (
        round((to.x - from.x) / (steps * pitch)),
        round((to.y - from.y) / (steps * pitch)),
    )
}

/// The width of the box along one direction for a footprint spread `spread`
/// picture pixels: never less than one pixel, and a whole number where it is
/// one to within [`SNAP`].
fn extent(spread: f64) -> f64 {
    if spread.is_finite() {
        snap_to_whole(spread).max(1.0)
    } else {
        1.0
    }
}

/// The weights of every column or row of the raster, worked out once.
#[derive(Debug, Default)]
struct Line {
    /// For each column or row, the first picture pixel its weights belong
    /// to, or `None` where it shows nothing.
    first: Vec<Option<usize>>,
    /// Where each one's weights begin in `weights`; one more entry than
    /// there are columns or rows.
    start: Vec<usize>,
    weights: Vec<f64>,
}

impl Line {
    fn push(&mut self, taps: Option<(usize, &[f64])>) {
        if self.start.is_empty() {
            self.start.push(0);
        }
        match taps {
            Some((first, weights)) => {
                self.first.push(Some(first));
                self.weights.extend_from_slice(weights);
            }
            None => self.first.push(None),
        }
        self.start.push(self.weights.len());
    }

    fn get(&self, index: usize) -> Option<(usize, &[f64])> {
        let first = self.first[index]?;
        Some((
            first,
            &self.weights[self.start[index]..self.start[index + 1]],
        ))
    }

    fn all_shown(&self) -> bool {
        self.first.iter().all(Option::is_some)
    }
}

/// The resample of a flat job whose picture is upright or on its side: each
/// column of the raster then reads the picture the same way in every row,
/// and each row in every column, so the weights are worked out once for
/// each and not once for every pixel. They are the very weights the general
/// way works out, so the result is the same, bit for bit.
struct Straight {
    columns: Line,
    rows: Line,
    /// Whether the columns of the raster run along the picture's rows: a
    /// picture on its side.
    turned: bool,
}

impl Straight {
    fn new<W: Warp + ?Sized>(job: &Job<'_, W>, size: PixelSize, along: usize) -> Self {
        let source = job.source.size();
        let lengths = [source.width as usize, source.height as usize];
        let (wide, high) = job.spread([1.0, 0.0, 0.0, 1.0]);
        let spreads = [wide, high];
        let mut scratch = Vec::new();
        let mut line = |axis: usize, count: u32| {
            // The direction of the picture that this direction of the page
            // moves along.
            let picture_axis = if axis == 0 { along } else { 1 - along };
            let mut line = Line::default();
            for index in 0..count {
                let design = centre(f64::from(index), job.pitch);
                let taps = job.placement.locate_along(axis, design).map(|position| {
                    let first = taps(
                        snap_to_half(position),
                        spreads[picture_axis],
                        lengths[picture_axis],
                        &mut scratch,
                    );
                    (first, scratch.as_slice())
                });
                line.push(taps);
            }
            line
        };
        Self {
            columns: line(0, size.width),
            rows: line(1, size.height),
            turned: along == 1,
        }
    }

    fn covers_everything(&self) -> bool {
        self.columns.all_shown() && self.rows.all_shown()
    }

    fn band<W: Warp + ?Sized>(
        &self,
        job: &Job<'_, W>,
        first_row: usize,
        luminance: &mut [f32],
        coverage: Option<&mut [f32]>,
    ) {
        let width = job.width;
        let mut coverage = coverage;
        for (offset, row) in luminance.chunks_exact_mut(width).enumerate() {
            let by_row = self.rows.get(first_row + offset);
            for (i, value) in row.iter_mut().enumerate() {
                let sampled = match (self.columns.get(i), by_row) {
                    (Some(by_column), Some(by_row)) if self.turned => {
                        Some(job.pixel(by_row, by_column))
                    }
                    (Some(by_column), Some(by_row)) => Some(job.pixel(by_column, by_row)),
                    _ => None,
                };
                let (light, kept) = sampled.unwrap_or((0.0, 0.0));
                *value = light;
                if let Some(coverage) = coverage.as_deref_mut() {
                    coverage[offset * width + i] = kept;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
