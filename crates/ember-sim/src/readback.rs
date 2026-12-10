//! Reading a burned grey ramp back: from a photo of the card, or from two
//! patches counted by eye, to the material's tone curve and dot-gain value
//! (brief section 4.6).
//!
//! # From a photo
//!
//! [`read_ramp`] takes the photo, the card's ticket
//! ([`crate::card::ramp::RampTicket`]) and where the card's four corners are
//! in the photo. For every patch it measures three things, each in linear
//! light, as decision 6 requires: the patch, the bare material beside it,
//! and the solid bars above and below it. The patch's mark is how far it
//! lies from the one towards the other:
//!
//! ```text
//! mark = (patch - untouched) / (full - untouched)
//! ```
//!
//! Because the two references are measured right beside each patch, light
//! that falls unevenly across the photo cancels out, and it does not matter
//! whether the material burns light or dark. Each measurement is the mean of
//! some two hundred points spread over the middle of its region, so a
//! speck of dust moves it little.
//!
//! The marks are then made into a curve that can only rise (isotonic
//! regression by pooling adjacent violators: Barlow, Bartholomew, Bremner
//! and Brunk, "Statistical Inference under Order Restrictions", 1972), from
//! nothing at no burn to everything at full burn.
//!
//! What a photo cannot give: a phone's camera shapes tones to please the
//! eye, and nothing in the photo says how. Even light, no flash and no HDR
//! keep that small; the reading says so when the photo is clipped.
//!
//! # By eye
//!
//! [`from_taps`] takes the first patch that shows at all and the last that
//! can still be told from the one after it, and draws the simplest curve
//! that agrees: nothing up to the patch before the first, everything from
//! the patch after the last, a straight line between.

use serde::{Deserialize, Serialize};

use ember_core::color;
use ember_core::error::{Error, Result};
use ember_core::job::Operation;
use ember_core::json::Document;
use ember_core::raster::{Picture, RgbaImage};
use ember_core::tone::ToneCurve;
use ember_core::units::LineInterval;
use ember_core::vector::Point;

use crate::card::Area;
use crate::card::ramp::RampTicket;
use crate::preview::Appearance;

/// How many points each way a region of the card is measured at.
const SAMPLES: usize = 15;

/// The share of a region's width and height, about its middle, that is
/// measured: its edges are left out, where the photo may be a little off.
const INNER: f64 = 0.6;

/// The least difference in luminance between bare material and solid mark
/// for a photo to be read at all.
const LEAST_CONTRAST: f64 = 0.02;

/// One patch of a ramp as it was measured.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepReading {
    /// What the patch asked of the laser, from the ticket.
    pub burn: f64,
    /// The mark as measured, before the curve was made to rise: it can be
    /// a little below 0 or above 1, or out of order with its neighbours.
    pub measured: f64,
    /// The mark the curve gives the patch.
    pub mark: f64,
}

/// What reading a ramp gives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    /// Dots or power: the kind of raster the curve is for.
    pub operation: Operation,
    /// The line interval the card was burned at, which the curve belongs
    /// to.
    pub line_interval_mm: LineInterval,
    /// The material's tone curve.
    pub tone_curve: ToneCurve,
    /// The material's two colours, as the photo shows them. `None` for a
    /// reading by eye.
    pub appearance: Option<Appearance>,
    /// Each patch as measured. Empty for a reading by eye.
    pub steps: Vec<StepReading>,
    /// Whether the card was found upside down in the photo and read the
    /// other way up.
    pub turned: bool,
    /// What the person should know about the reading, in sentences.
    pub warnings: Vec<String>,
}

impl Reading {
    /// The dot-gain value: how much stronger than asked a half burn came
    /// out.
    pub fn dot_gain(&self) -> f64 {
        self.tone_curve.dot_gain()
    }
}

impl Document for Reading {
    const FORMAT: &'static str = "emberline.ramp-reading";
    const VERSION: u32 = 1;
}

/// A map from the card, in millimetres, to the photo, in pixels: what a
/// flat card goes through when it is photographed at an angle. Built from
/// where its four corners land, by the closed form in P. Heckbert,
/// "Fundamentals of Texture Mapping and Image Warping" (1989).
struct Projection {
    m: [f64; 9],
}

impl Projection {
    /// `corners` are where the card's top-left, top-right, bottom-right and
    /// bottom-left corners are in the photo.
    fn new(width: f64, height: f64, corners: [Point; 4]) -> Result<Self> {
        let [p0, p1, p2, p3] = corners;
        let d1 = p1 - p2;
        let d2 = p3 - p2;
        let d3 = p0 - p1 + p2 - p3;
        let denominator = d1.cross(d2);
        // Each corner must lie on the same side of the line through its
        // neighbours: a proper four-sided shape, not folded or flat.
        let turns: Vec<f64> = (0..4)
            .map(|index| {
                let (a, b, c) = (
                    corners[index],
                    corners[(index + 1) % 4],
                    corners[(index + 2) % 4],
                );
                (b - a).cross(c - b)
            })
            .collect();
        let proper = corners.iter().all(|corner| corner.is_finite())
            && denominator != 0.0
            && (turns.iter().all(|turn| *turn > 0.0) || turns.iter().all(|turn| *turn < 0.0));
        if !proper {
            return Err(Error::invalid(
                "ramp reading",
                "corners",
                "the four corners must be given in order round the card and form a four-sided \
                 shape",
            ));
        }
        let g = d3.cross(d2) / denominator;
        let h = d1.cross(d3) / denominator;
        Ok(Self {
            m: [
                (p1.x - p0.x + g * p1.x) / width,
                (p3.x - p0.x + h * p3.x) / height,
                p0.x,
                (p1.y - p0.y + g * p1.y) / width,
                (p3.y - p0.y + h * p3.y) / height,
                p0.y,
                g / width,
                h / height,
                1.0,
            ],
        })
    }

    fn apply(&self, point: Point) -> Point {
        let m = &self.m;
        let w = m[6] * point.x + m[7] * point.y + m[8];
        Point::new(
            (m[0] * point.x + m[1] * point.y + m[2]) / w,
            (m[3] * point.x + m[4] * point.y + m[5]) / w,
        )
    }
}

/// The photo, ready to be measured.
struct Photo {
    pixels: RgbaImage,
    /// How many samples fell on a pixel at either end of the scale.
    clipped: usize,
    taken: usize,
}

impl Photo {
    /// The light at a point of the photo, in pixels, as linear red, green
    /// and blue blended from the four pixels around it. `None` off the
    /// photo.
    fn at(&mut self, point: Point) -> Option<[f64; 3]> {
        let (width, height) = (
            f64::from(self.pixels.width()),
            f64::from(self.pixels.height()),
        );
        let inside = point.x >= 0.0 && point.y >= 0.0 && point.x <= width && point.y <= height;
        if !inside {
            return None;
        }
        let x = (point.x - 0.5).clamp(0.0, width - 1.0);
        let y = (point.y - 0.5).clamp(0.0, height - 1.0);
        let (left, top) = (x.floor() as u32, y.floor() as u32);
        let (across, down) = (x - f64::from(left), y - f64::from(top));
        let right = (left + 1).min(self.pixels.width() - 1);
        let bottom = (top + 1).min(self.pixels.height() - 1);
        let nearest = self.pixels[(x.round() as u32, y.round() as u32)];
        self.taken += 1;
        if nearest[..3].iter().all(|&value| value == 0)
            || nearest[..3].iter().all(|&value| value == 255)
        {
            self.clipped += 1;
        }
        let pixel = |x: u32, y: u32| -> [f64; 3] {
            let p = self.pixels[(x, y)];
            [
                color::srgb_to_linear(p[0]),
                color::srgb_to_linear(p[1]),
                color::srgb_to_linear(p[2]),
            ]
        };
        let (a, b, c, d) = (
            pixel(left, top),
            pixel(right, top),
            pixel(left, bottom),
            pixel(right, bottom),
        );
        Some(std::array::from_fn(|channel| {
            let upper = a[channel] * (1.0 - across) + b[channel] * across;
            let lower = c[channel] * (1.0 - across) + d[channel] * across;
            upper * (1.0 - down) + lower * down
        }))
    }
}

/// What a region of the card looks like in the photo.
#[derive(Debug, Clone, Copy)]
struct Measured {
    /// The mean luminance of the region, in linear light.
    luminance: f64,
    /// The mean colour of the region, in linear light.
    colour: [f64; 3],
}

fn luminance(rgb: [f64; 3]) -> f64 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

/// Measures one region of the card. `None` if any of it is off the photo.
fn measure(photo: &mut Photo, projection: &Projection, area: &Area) -> Option<Measured> {
    // A mean, not a median: a patch is a field of dots, and where the
    // photo is sharp enough to show them the median would be a dot or a
    // gap, not the tone.
    let mut colour = [0.0; 3];
    let count = (SAMPLES * SAMPLES) as f64;
    for row in 0..SAMPLES {
        for column in 0..SAMPLES {
            let along = |index: usize| 0.5 + INNER * ((index as f64 + 0.5) / SAMPLES as f64 - 0.5);
            let on_card = Point::new(
                area.x + area.width * along(column),
                area.y + area.height * along(row),
            );
            let rgb = photo.at(projection.apply(on_card))?;
            for (sum, value) in colour.iter_mut().zip(rgb) {
                *sum += value / count;
            }
        }
    }
    Some(Measured {
        luminance: luminance(colour),
        colour,
    })
}

/// The mean of several regions measured, or `None` if any is off the
/// photo.
fn measure_all(photo: &mut Photo, projection: &Projection, areas: &[Area]) -> Option<Measured> {
    let mut luminance = 0.0;
    let mut colour = [0.0; 3];
    for area in areas {
        let one = measure(photo, projection, area)?;
        luminance += one.luminance / areas.len() as f64;
        for (sum, value) in colour.iter_mut().zip(one.colour) {
            *sum += value / areas.len() as f64;
        }
    }
    Some(Measured { luminance, colour })
}

/// The marks of every patch for one way up, with the two colours.
struct Attempt {
    measured: Vec<f64>,
    untouched: [f64; 3],
    full: [f64; 3],
    /// The mean difference in luminance between solid bar and bare
    /// material.
    contrast: f64,
    /// The least such difference beside any one patch.
    weakest: f64,
}

fn attempt(photo: &mut Photo, ticket: &RampTicket, corners: [Point; 4]) -> Result<Attempt> {
    let projection = Projection::new(
        ticket.size_mm.width.get(),
        ticket.size_mm.height.get(),
        corners,
    )?;
    let off = || {
        Error::invalid(
            "ramp reading",
            "corners",
            "part of the card lies outside the photo; the whole card must be in the picture",
        )
    };
    let mut measured = Vec::with_capacity(ticket.steps.len());
    let (mut untouched, mut full) = ([0.0; 3], [0.0; 3]);
    let mut contrast = 0.0;
    let mut ranges = Vec::with_capacity(ticket.steps.len());
    let count = ticket.steps.len() as f64;
    for step in &ticket.steps {
        let patch = measure(photo, &projection, &step.patch_mm).ok_or_else(off)?;
        let bare = measure_all(photo, &projection, &step.untouched_mm).ok_or_else(off)?;
        let solid = measure_all(photo, &projection, &step.full_mm).ok_or_else(off)?;
        let range = solid.luminance - bare.luminance;
        contrast += range / count;
        ranges.push(range);
        // A range of nothing is caught by the contrast, below.
        measured.push(if range == 0.0 {
            0.0
        } else {
            (patch.luminance - bare.luminance) / range
        });
        for channel in 0..3 {
            untouched[channel] += bare.colour[channel] / count;
            full[channel] += solid.colour[channel] / count;
        }
    }
    // The weakest contrast beside any patch, counted in the direction of
    // the whole card's.
    let weakest = ranges
        .iter()
        .map(|range| range * contrast.signum())
        .fold(f64::INFINITY, f64::min);
    Ok(Attempt {
        measured,
        untouched,
        full,
        contrast,
        weakest,
    })
}

/// Reads a burned grey ramp from a photo of it.
///
/// `corners` are where the card's four corners are in the photo, in pixels:
/// top-left, top-right, bottom-right, bottom-left, the corners being the
/// outer corners of the card's corner squares. `None` means the photo has
/// been cropped to the card. A card that is upside down in the photo is
/// read the other way up, and the reading says so.
pub fn read_ramp(
    photo: &Picture,
    ticket: &RampTicket,
    corners: Option<[Point; 4]>,
) -> Result<Reading> {
    ticket.validate()?;
    let size = photo.size();
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let corners = corners.unwrap_or([
        Point::new(0.0, 0.0),
        Point::new(width, 0.0),
        Point::new(width, height),
        Point::new(0.0, height),
    ]);
    let mut photo = Photo {
        pixels: photo.to_rgba8(),
        clipped: 0,
        taken: 0,
    };
    let mut reading = attempt(&mut photo, ticket, corners)?;
    // The card may be upside down in the photo. The right way up, every
    // patch has solid bar and bare material where the ticket says, so the
    // weakest contrast found beside any patch is still strong; the wrong
    // way up, some of those places are something else. If the two ways
    // are alike in that, the right one has its patch of nothing first.
    let backwards = |attempt: &Attempt| {
        let last = attempt.measured.len() - 1;
        attempt.measured[0] > 0.5 && attempt.measured[last] < 0.5
    };
    let mut turned = false;
    let other = [corners[2], corners[3], corners[0], corners[1]];
    if let Ok(other) = attempt(&mut photo, ticket, other) {
        let clearer = other.weakest > 2.0 * reading.weakest.max(LEAST_CONTRAST / 2.0);
        let alike = other.weakest > 0.5 * reading.weakest;
        if clearer || (alike && backwards(&reading) && !backwards(&other)) {
            reading = other;
            turned = true;
        }
    }
    if reading.contrast.abs() < LEAST_CONTRAST {
        return Err(Error::invalid(
            "ramp reading",
            "photo",
            "the solid bars of the card look the same as the bare material in this photo; \
             check that it is the photo of the burned card and that the corners are right",
        ));
    }

    let mut warnings = Vec::new();
    if turned {
        warnings
            .push("The card is upside down in the photo; it was read the other way up.".to_owned());
    }
    if photo.clipped * 20 > photo.taken {
        warnings.push(
            "Parts of the card are pure black or pure white in the photo, where the camera \
             has run out of range; the curve is less sure there. A photo in softer, even \
             light reads better."
                .to_owned(),
        );
    }
    if reading.contrast.abs() < 0.08 {
        warnings.push(
            "The mark hardly differs from the bare material in this photo, so the curve is \
             coarse."
                .to_owned(),
        );
    }
    // How far the raw marks are from rising in order, at worst.
    let worst_drop = reading
        .measured
        .windows(2)
        .map(|pair| pair[0] - pair[1])
        .fold(0.0, f64::max);
    if worst_drop > 0.08 {
        warnings.push(
            "Some patches measured lighter than the patch before them by more than noise; \
             check the photo for glare, a shadow or a wrong corner."
                .to_owned(),
        );
    }

    let burns: Vec<f64> = ticket.steps.iter().map(|step| step.burn).collect();
    let marks = rising(&reading.measured);
    let tone_curve = ToneCurve::from_points(burns.iter().copied().zip(marks.iter().copied()))?;
    let to_srgb = |linear: [f64; 3]| linear.map(color::linear_to_srgb);
    Ok(Reading {
        operation: ticket.operation,
        line_interval_mm: ticket.line_interval_mm,
        tone_curve,
        appearance: Some(Appearance {
            untouched: to_srgb(reading.untouched),
            marked: to_srgb(reading.full),
        }),
        steps: burns
            .iter()
            .zip(&reading.measured)
            .zip(&marks)
            .map(|((&burn, &measured), &mark)| StepReading {
                burn,
                measured,
                mark,
            })
            .collect(),
        turned,
        warnings,
    })
}

/// Marks that only rise, from exactly 0 to exactly 1, as close to
/// `measured` as such marks can be: the ends are pinned, the rest kept
/// within 0 to 1, and any run that falls is replaced by its mean (pooling
/// adjacent violators).
fn rising(measured: &[f64]) -> Vec<f64> {
    let count = measured.len();
    let mut values: Vec<f64> = measured
        .iter()
        .map(|value| {
            if value.is_nan() {
                0.0
            } else {
                value.clamp(0.0, 1.0)
            }
        })
        .collect();
    values[0] = 0.0;
    values[count - 1] = 1.0;
    // Blocks of (sum, how many); a block lower than the one before it is
    // merged into it.
    let mut blocks: Vec<(f64, usize)> = Vec::with_capacity(count);
    for &value in &values {
        blocks.push((value, 1));
        while blocks.len() >= 2 {
            let (last, before) = (blocks[blocks.len() - 1], blocks[blocks.len() - 2]);
            if before.0 / before.1 as f64 <= last.0 / last.1 as f64 {
                break;
            }
            blocks.pop();
            let merged = blocks.len() - 1;
            blocks[merged] = (before.0 + last.0, before.1 + last.1);
        }
    }
    let mut marks: Vec<f64> = blocks
        .iter()
        .flat_map(|&(sum, many)| std::iter::repeat_n(sum / many as f64, many))
        .collect();
    // Pooling can lift the first off 0 or drop the last off 1 only if the
    // measurements beside them were beyond the ends, which the clamp has
    // seen to; pin them all the same, exactly.
    marks[0] = 0.0;
    marks[count - 1] = 1.0;
    marks
}

/// The tone curve of a ramp read by eye.
///
/// `burns` are what the patches ask of the laser, from nothing to
/// everything, as the card's ticket lists them. `first` is the number of
/// the first patch on which any mark shows, and `last` the number of the
/// last patch that can still be told from the one after it, both counting
/// the patch of nothing as 0.
///
/// The curve is nothing up to the patch before `first`, everything from the
/// patch after `last`, and a straight line between.
pub fn from_taps(burns: &[f64], first: usize, last: usize) -> Result<ToneCurve> {
    let count = burns.len();
    let invalid = |field: &str, message: String| Error::invalid("ramp reading", field, message);
    let in_order = count >= 2
        && burns[0] == 0.0
        && burns[count - 1] == 1.0
        && burns.windows(2).all(|pair| pair[1] > pair[0]);
    if !in_order {
        return Err(invalid(
            "burns",
            "the patches must run from nothing to everything in rising order".to_owned(),
        ));
    }
    if !(1..count).contains(&first) {
        return Err(invalid(
            "first",
            format!(
                "must be a patch from 1 to {}; patch 0 is the patch of nothing",
                count - 1
            ),
        ));
    }
    if last + 2 > count || last + 1 < first {
        return Err(invalid(
            "last",
            format!(
                "must be a patch from {} to {}: the last that can be told from the one after it",
                first - 1,
                count - 2
            ),
        ));
    }
    let mut points = vec![(0.0, 0.0)];
    if first > 1 {
        points.push((burns[first - 1], 0.0));
    }
    if last + 1 < count - 1 {
        points.push((burns[last + 1], 1.0));
    }
    points.push((1.0, 1.0));
    ToneCurve::from_points(points)
}

/// A ramp read by eye, as a [`Reading`] for the card `ticket` describes:
/// [`from_taps`] over the ticket's patches, with the card's kind of raster
/// and line interval, which the curve belongs to.
///
/// `first` and `last` count the patches as [`from_taps`] does. The reading
/// has no appearance and no measured patches: nothing was measured.
pub fn read_taps(ticket: &RampTicket, first: usize, last: usize) -> Result<Reading> {
    ticket.validate()?;
    let burns: Vec<f64> = ticket.steps.iter().map(|step| step.burn).collect();
    Ok(Reading {
        operation: ticket.operation,
        line_interval_mm: ticket.line_interval_mm,
        tone_curve: from_taps(&burns, first, last)?,
        appearance: None,
        steps: Vec::new(),
        turned: false,
        warnings: Vec::new(),
    })
}

#[cfg(test)]
mod tests;
