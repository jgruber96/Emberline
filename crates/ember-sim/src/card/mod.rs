//! The calibration cards: small ready-to-burn files, each printing its own
//! labels (brief section 4.6).
//!
//! xTool Studio's own Material Test Array is a grid of power against speed
//! (`docs/xtool-facts.md`), and the owner finds a power and a speed with it.
//! These four cards are burned at that one power and speed and answer what
//! the array does not:
//!
//! | Card | Made by | What it answers |
//! |---|---|---|
//! | Grey ramp, in dots or in power | [`ramp`] | how strongly each share of dots, or level of power, marks: read back into a tone curve by [`crate::readback`] |
//! | Dither methods | [`dither`] | which dither suits the material: one picture, dithered each way, side by side |
//! | Line intervals | [`intervals`] | which interval suits a raster: the same patches made afresh for each, one file each |
//! | Text and line widths | [`legibility`] | the smallest text, the thinnest line and the narrowest gap the material holds |
//!
//! A card is artwork in the shared types, a [`BurnRaster`] or a
//! [`VectorArt`]; whoever calls writes the files.

pub mod dither;
pub mod intervals;
pub mod legibility;
pub mod ramp;

use serde::{Deserialize, Serialize};

use ember_core::error::{Error, Result};
use ember_core::raster::{BitImage, BurnRaster, Raster};
use ember_core::units::LineInterval;
use ember_core::vector::VectorArt;

use crate::lettering::{self, Style};

/// The least height of a card's lettering on a raster, in pixels. Below
/// this the letters stop being letters.
const LEAST_LETTER_PX: u32 = 12;

/// A card: the files to burn and what to do with them.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// What the card is, in a few words.
    pub title: String,
    /// The files to burn, one or several.
    pub sheets: Vec<Sheet>,
    /// What to do with them, step by step, for the person at the laser.
    pub steps: Vec<String>,
}

/// One file of a card.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    /// A name for the file, without an extension: `ramp-dots-125`.
    pub name: String,
    /// The artwork.
    pub artwork: Artwork,
    /// How this file is to be engraved, in one line.
    pub how: String,
}

/// The artwork of one file of a card.
#[derive(Debug, Clone, PartialEq)]
pub enum Artwork {
    /// A raster for the laser: written as a PNG.
    Burn(BurnRaster),
    /// Vector artwork: written as an SVG.
    Art(VectorArt),
}

/// A rectangle of a card, in millimetres from the card's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Area {
    /// The left edge.
    pub x: f64,
    /// The top edge.
    pub y: f64,
    /// The extent to the right.
    pub width: f64,
    /// The extent downwards.
    pub height: f64,
}

/// A rectangle of a raster card, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// The rectangle in millimetres at `pitch`.
    pub fn area(&self, pitch: LineInterval) -> Area {
        let mm = |pixels: u32| f64::from(pixels) * pitch.mm();
        Area {
            x: mm(self.x),
            y: mm(self.y),
            width: mm(self.width),
            height: mm(self.height),
        }
    }
}

/// `mm` as a whole number of pixels at `pitch`, at least one.
pub(crate) fn px(pitch: LineInterval, mm: f64) -> u32 {
    ((mm / pitch.mm()).round() as u32).max(1)
}

/// The height in pixels of lettering meant to be `mm` high at `pitch`:
/// never so small that it cannot be read.
pub(crate) fn letter_px(pitch: LineInterval, mm: f64) -> u32 {
    px(pitch, mm).max(LEAST_LETTER_PX)
}

/// `text` as pixels, `height` pixels high, with a pen a whole number of
/// pixels wide.
pub(crate) fn letters(text: &str, height: u32) -> Result<BitImage> {
    let height = f64::from(height);
    let pen = (height / 7.0).round().max(1.0);
    lettering::bitmap(text, Style { height, pen })
}

/// The raster a card is drawn on.
pub(crate) struct Board<P> {
    image: Raster<P>,
    ink: P,
}

impl<P: Copy> Board<P> {
    /// A blank board; `ink` is what a solid mark is drawn with.
    pub fn new(width: u32, height: u32, blank: P, ink: P) -> Result<Self> {
        // A card is a small thing; one of this size is a mistake in what
        // was asked for.
        const MOST_PIXELS: u64 = 120_000_000;
        if u64::from(width) * u64::from(height) > MOST_PIXELS {
            return Err(Error::invalid(
                "card",
                "size",
                format!("a card of {width} x {height} px is too large to make"),
            ));
        }
        Ok(Self {
            image: Raster::new(width, height, blank)?,
            ink,
        })
    }

    /// Fills `rect` solid.
    pub fn solid(&mut self, rect: Rect) {
        let ink = self.ink;
        self.paint(rect, |_, _| ink);
    }

    /// Sets every pixel of `rect` to what `value` gives for its place
    /// within the rectangle. What falls off the board is left out.
    pub fn paint(&mut self, rect: Rect, value: impl Fn(u32, u32) -> P) {
        let right = (rect.x + rect.width).min(self.image.width());
        let bottom = (rect.y + rect.height).min(self.image.height());
        for y in rect.y..bottom {
            for x in rect.x..right {
                self.image[(x, y)] = value(x - rect.x, y - rect.y);
            }
        }
    }

    /// Draws `bits` solid with its top-left corner at `(x, y)`.
    pub fn stamp(&mut self, bits: &BitImage, x: u32, y: u32) {
        for row in 0..bits.height() {
            for column in 0..bits.width() {
                if bits[(column, row)]
                    && let Some(pixel) = self.image.get_mut(x + column, y + row)
                {
                    *pixel = self.ink;
                }
            }
        }
    }

    pub fn into_image(self) -> Raster<P> {
        self.image
    }
}

/// A note engraved on a card, as it will be lettered: checked for letters
/// there are glyphs for, and for length.
pub(crate) fn checked_note(note: Option<&str>) -> Result<Option<String>> {
    const MOST: usize = 40;
    let Some(note) = note.map(str::trim).filter(|note| !note.is_empty()) else {
        return Ok(None);
    };
    if note.chars().count() > MOST {
        return Err(Error::invalid(
            "card",
            "note",
            format!("a note of more than {MOST} characters does not fit on the card"),
        ));
    }
    // Asking for its width finds a character there is no letter for.
    lettering::width(note, Style::of_height(1.0)).map_err(|error| match error {
        Error::Invalid { problems, .. } => Error::Invalid {
            what: "card".to_owned(),
            problems: problems
                .into_iter()
                .map(|mut problem| {
                    problem.field = "note".to_owned();
                    problem
                })
                .collect(),
        },
        other => other,
    })?;
    Ok(Some(note.to_ascii_uppercase()))
}

/// The line interval as a card letters it: `125 L/CM`.
pub(crate) fn interval_label(pitch: LineInterval) -> String {
    match pitch.offered_lines_per_cm() {
        Some(lines) => format!("{lines} L/CM"),
        None => format!("{:.4} MM", pitch.mm()),
    }
}

/// The line interval as a file name carries it: `125`.
pub(crate) fn interval_name(pitch: LineInterval) -> String {
    match pitch.offered_lines_per_cm() {
        Some(lines) => lines.to_string(),
        None => format!("{:.4}mm", pitch.mm()),
    }
}

/// How a raster sheet is to be engraved in xTool Studio: the bitmap mode
/// and the lines per cm, which Studio does not take from the file.
pub(crate) fn how_to_engrave(raster: &BurnRaster) -> String {
    use ember_core::raster::BurnPixels;
    let lines = match raster.pitch.offered_lines_per_cm() {
        Some(lines) => format!("{lines} lines per cm"),
        None => format!("a line interval of {} mm", raster.pitch.mm()),
    };
    match raster.pixels {
        BurnPixels::Dithered(_) => {
            format!("bitmap mode Passthrough, {lines}; it is already dots, pixel for pixel")
        }
        BurnPixels::Grayscale(_) => {
            format!("bitmap mode Grayscale, {lines}; darker is more power")
        }
    }
}
