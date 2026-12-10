//! A font: the bytes of a font file, read.
//!
//! A [`Font`] is made from the bytes of a TrueType or OpenType file
//! ([`Font::from_bytes`]) or is one of the bundled ones
//! ([`crate::bundled`]). This crate never opens a file: whoever calls it, the
//! command line or the app, reads the bytes and hands them over.
//!
//! # Units
//!
//! Everything a font says is in **font units**, of which there are
//! [`Metrics::units_per_em`] to the em (the font size). Outlines come out of
//! here the way the rest of Emberline holds paths, `x` to the right and `y`
//! **down**, with the glyph's origin on the baseline at `(0, 0)`: a capital
//! letter lies at negative `y`. Laying text out and turning font units into
//! millimetres is the work of [`crate::shape`] and the layouts built on it.
//!
//! # What is read with what
//!
//! The tables of the file are read by the `ttf-parser` crate, which is
//! plumbing under brief section 6. What is done with them is written here:
//! which names to show, what the cap height is when a font does not say,
//! turning an outline into contours, and working out the kerning of a pair
//! from the font's positioning tables ([`crate::kern`]).

use std::fmt;
use std::sync::Arc;

use serde::Serialize;
use ttf_parser as ttf;

use ember_core::error::{Error, Result};
use ember_core::vector::{Contour, Point, Segment};

use crate::kern;

/// What a font is called in an error.
pub(crate) const WHAT: &str = "font";

/// The number of a glyph within its font. It means nothing outside the font
/// it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct GlyphId(pub u16);

impl GlyphId {
    pub(crate) fn raw(self) -> ttf::GlyphId {
        ttf::GlyphId(self.0)
    }
}

/// A font's vertical measures, in font units, each a distance and so never
/// negative.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Metrics {
    /// Font units to the em, which is the font size.
    pub units_per_em: f64,
    /// How far the tallest letters are meant to rise above the baseline.
    pub ascent: f64,
    /// How far the deepest letters are meant to fall below the baseline.
    pub descent: f64,
    /// Extra space the font asks for between one line's descent and the
    /// next line's ascent.
    pub line_gap: f64,
    /// The height of a flat capital letter such as `H`: what the font
    /// states, or the height of its `H` if it states nothing.
    pub cap_height: f64,
    /// The height of a flat lower-case letter such as `x`.
    pub x_height: f64,
}

impl Metrics {
    /// The distance from one baseline to the next at single line spacing.
    pub fn line_height(&self) -> f64 {
        self.ascent + self.descent + self.line_gap
    }
}

/// One way a variable font can be varied, such as its weight.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Axis {
    /// The axis's four-letter tag: `wght` for weight, `wdth` for width.
    pub tag: String,
    /// What the font calls the axis, or the tag if it gives no name.
    pub name: String,
    /// The smallest value the axis takes.
    pub min: f64,
    /// The value the font has when nothing is asked for.
    pub default: f64,
    /// The largest value the axis takes.
    pub max: f64,
    /// The value in use.
    pub value: f64,
}

/// How a font's outlines are stored. It makes no difference to what is done
/// with them; it is reported because it says what kind of file this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OutlineKind {
    /// Quadratic curves, in a `glyf` table: a TrueType font.
    TrueType,
    /// Cubic curves, in a `CFF` or `CFF2` table: an OpenType font with
    /// PostScript outlines.
    PostScript,
}

impl OutlineKind {
    /// The kind in words.
    pub const fn label(self) -> &'static str {
        match self {
            OutlineKind::TrueType => "TrueType outlines",
            OutlineKind::PostScript => "PostScript outlines",
        }
    }
}

/// What a font file says one of its faces is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FaceInfo {
    /// Which face of the file this is: 0 unless the file is a collection.
    pub face: u32,
    /// The family, such as `Montserrat`.
    pub family: String,
    /// The style within the family, such as `Regular` or `Bold Italic`. For
    /// a variable font this is the style it has when nothing is asked for.
    pub style: String,
    /// The full name the font gives itself.
    pub full_name: String,
    /// The version text, as the font states it.
    pub version: Option<String>,
    /// The copyright notice, as the font states it.
    pub copyright: Option<String>,
    /// The licence the font states in itself, if it states one.
    pub license: Option<String>,
    /// Where the font says its licence can be read.
    pub license_url: Option<String>,
    /// How many glyphs the face has.
    pub glyphs: u16,
    /// How the outlines are stored.
    pub outlines: OutlineKind,
    /// The weight the face states for itself, 1 to 1000; 400 is regular
    /// and 700 bold.
    pub weight: u16,
    /// Whether the face is italic or oblique.
    pub italic: bool,
    /// Whether every glyph is the same width.
    pub monospaced: bool,
    /// Whether the font has kerning, and where it keeps it.
    pub kerning: kern::Source,
    /// The ways the font can be varied; empty unless it is a variable font.
    pub axes: Vec<Axis>,
}

/// The bytes of a font file, held without copying where they can be.
#[derive(Clone)]
enum Data {
    /// A bundled font: part of the program.
    Static(&'static [u8]),
    /// A font handed over at run time, shared between copies of the font.
    Shared(Arc<[u8]>),
}

impl Data {
    fn bytes(&self) -> &[u8] {
        match self {
            Data::Static(bytes) => bytes,
            Data::Shared(bytes) => bytes,
        }
    }
}

/// A font, ready to set text in.
///
/// It owns the file's bytes; copying one is cheap and shares them. A font is
/// plain data and can be handed between threads.
#[derive(Clone)]
pub struct Font {
    data: Data,
    info: FaceInfo,
    metrics: Metrics,
    /// The axis values asked for, as the parser takes them.
    variations: Vec<(ttf::Tag, f32)>,
    kerning: kern::Plan,
}

impl fmt::Debug for Font {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Font")
            .field("name", &self.label())
            .field("face", &self.info.face)
            .field("bytes", &self.data.bytes().len())
            .finish()
    }
}

/// The largest number of faces a collection is asked about. Real
/// collections hold a handful; a file that claims thousands is not one.
const MAX_FACES: u32 = 1024;

/// The longest name, notice or licence kept from a font, in characters.
/// A font's own licence text runs to a few thousand.
const MAX_NAME_CHARS: usize = 16_384;

impl Font {
    /// Reads a font from the bytes of a font file: TrueType (`.ttf`),
    /// OpenType (`.otf`) or a collection of either (`.ttc`, `.otc`).
    ///
    /// `face` chooses a face of a collection, counted from 0; for any other
    /// file it is 0. [`Font::faces`] lists what a file holds.
    ///
    /// Fails with [`Error::Format`] for bytes that are not a font this crate
    /// can use, saying why, and with [`Error::Invalid`] for a face the file
    /// does not have.
    pub fn from_bytes(data: impl Into<Vec<u8>>, face: u32) -> Result<Font> {
        Font::load(Data::Shared(Arc::from(data.into())), face)
    }

    /// Reads a font from bytes that are part of the program, without
    /// copying them. This is how the bundled fonts are made.
    pub fn from_static(data: &'static [u8], face: u32) -> Result<Font> {
        Font::load(Data::Static(data), face)
    }

    fn load(data: Data, index: u32) -> Result<Font> {
        let face = parse(data.bytes(), index)?;
        let kerning = kern::Plan::read(&face);
        let info = FaceInfo::read(&face, index, kerning.source());
        let metrics = read_metrics(&face);
        Ok(Font {
            data,
            info,
            metrics,
            variations: Vec::new(),
            kerning,
        })
    }

    /// What each face of a font file says it is, in order. A file that is
    /// not a collection has one.
    ///
    /// Fails as [`Font::from_bytes`] does if the first face cannot be read;
    /// a later face that cannot be is left out.
    pub fn faces(data: &[u8]) -> Result<Vec<FaceInfo>> {
        let count = ttf::fonts_in_collection(data)
            .unwrap_or(1)
            .clamp(1, MAX_FACES);
        let mut faces = Vec::new();
        for index in 0..count {
            match parse(data, index) {
                Ok(face) => {
                    let kerning = kern::Plan::read(&face).source();
                    faces.push(FaceInfo::read(&face, index, kerning));
                }
                Err(error) if index == 0 => return Err(error),
                Err(_) => {}
            }
        }
        Ok(faces)
    }

    /// What the font says it is.
    pub fn info(&self) -> &FaceInfo {
        &self.info
    }

    /// The family, such as `Montserrat`.
    pub fn family(&self) -> &str {
        &self.info.family
    }

    /// The font's name as a person would say it, with the weight in use:
    /// `Montserrat SemiBold`, `Pacifico Regular`.
    pub fn label(&self) -> String {
        let style = match self.axis(WEIGHT) {
            Some(axis) => weight_name(axis.value),
            None => self.info.style.clone(),
        };
        if style.is_empty() {
            self.info.family.clone()
        } else {
            format!("{} {style}", self.info.family)
        }
    }

    /// The font's vertical measures at the weight in use, in font units.
    pub fn metrics(&self) -> Metrics {
        self.metrics
    }

    /// The ways the font can be varied, with the value of each in use.
    /// Empty unless it is a variable font.
    pub fn axes(&self) -> &[Axis] {
        &self.info.axes
    }

    /// The axis with this four-letter tag, if the font has it.
    pub fn axis(&self, tag: &str) -> Option<&Axis> {
        self.info.axes.iter().find(|axis| axis.tag == tag)
    }

    /// The weight in use: the value of the weight axis of a variable font,
    /// or the weight any other font states for itself. 400 is regular, 700
    /// bold.
    pub fn weight(&self) -> f64 {
        self.axis(WEIGHT)
            .map_or(f64::from(self.info.weight), |axis| axis.value)
    }

    /// The font with one of its axes set to `value`.
    ///
    /// Fails with [`Error::Invalid`] if the font has no such axis, or if
    /// `value` is outside what the axis takes; the message says what the
    /// font has.
    pub fn with_axis(mut self, tag: &str, value: f64) -> Result<Font> {
        let refuse = |message: String| Error::invalid(WHAT, format!("axis {tag}"), message);
        let Some(position) = self.info.axes.iter().position(|axis| axis.tag == tag) else {
            let message = if self.info.axes.is_empty() {
                format!(
                    "{} is not a variable font; it comes as it is",
                    self.info.family
                )
            } else {
                let tags: Vec<&str> = self
                    .info
                    .axes
                    .iter()
                    .map(|axis| axis.tag.as_str())
                    .collect();
                format!(
                    "{} has no such axis; it has {}",
                    self.info.family,
                    tags.join(", ")
                )
            };
            return Err(refuse(message));
        };
        let axis = &self.info.axes[position];
        if !value.is_finite() || value < axis.min || value > axis.max {
            return Err(refuse(format!(
                "{value} is outside what {} takes, which is {} to {}",
                self.info.family, axis.min, axis.max
            )));
        }
        let tag_bytes: [u8; 4] = tag
            .as_bytes()
            .try_into()
            .map_err(|_| refuse("an axis tag is four letters".to_owned()))?;
        let parser_tag = ttf::Tag::from_bytes(&tag_bytes);
        // The parser takes single precision; an axis value has at most
        // sixteen fractional bits, so nothing a font can state is lost.
        let setting = value as f32;
        match self
            .variations
            .iter_mut()
            .find(|(set, _)| *set == parser_tag)
        {
            Some(entry) => entry.1 = setting,
            None => self.variations.push((parser_tag, setting)),
        }
        self.info.axes[position].value = value;
        // The metrics of a variable font move with its axes.
        self.metrics = read_metrics(&self.reader().face);
        Ok(self)
    }

    /// The font at this weight: 400 is regular, 700 bold. For a variable
    /// font with a weight axis; fails as [`Font::with_axis`] does for any
    /// other.
    pub fn with_weight(self, weight: f64) -> Result<Font> {
        if self.axis(WEIGHT).is_none() {
            return Err(Error::invalid(
                WHAT,
                "weight",
                format!(
                    "{} comes in one weight, {}",
                    self.info.family,
                    weight_name(f64::from(self.info.weight))
                ),
            ));
        }
        self.with_axis(WEIGHT, weight)
    }

    /// The glyph the font draws `character` with, or `None` if it has none.
    pub fn glyph(&self, character: char) -> Option<GlyphId> {
        self.reader().glyph(character)
    }

    /// Whether the font has a glyph for `character`.
    pub fn has(&self, character: char) -> bool {
        self.glyph(character).is_some()
    }

    /// How far the pen moves on after `glyph`, in font units.
    pub fn advance(&self, glyph: GlyphId) -> f64 {
        self.reader().advance(glyph)
    }

    /// The outline of `glyph`: its contours in font units, `y` down, with
    /// the glyph's origin at `(0, 0)` on the baseline. Empty for a glyph
    /// that draws nothing, such as a space.
    pub fn outline(&self, glyph: GlyphId) -> Vec<Contour> {
        self.reader().outline(glyph)
    }

    /// A reader for doing many things with the font at once: it reads the
    /// file's table directory once, where each method above reads it anew.
    pub(crate) fn reader(&self) -> Reader<'_> {
        // The bytes were read when the font was made and have not changed,
        // so this cannot fail; if it somehow did, the font would simply
        // have no glyphs.
        let mut face = ttf::Face::parse(self.data.bytes(), self.info.face)
            .expect("a font that was read once reads again");
        for &(tag, value) in &self.variations {
            // Refused only for a tag the font lacks, which `with_axis`
            // has already turned away.
            let _ = face.set_variation(tag, value);
        }
        Reader {
            face,
            kerning: &self.kerning,
        }
    }
}

/// The tag of the weight axis.
pub const WEIGHT: &str = "wght";

/// What a weight is called: `Regular` for 400, `SemiBold` for 600, and
/// `weight 650` for one that has no name.
pub fn weight_name(weight: f64) -> String {
    const NAMES: [(f64, &str); 9] = [
        (100.0, "Thin"),
        (200.0, "ExtraLight"),
        (300.0, "Light"),
        (400.0, "Regular"),
        (500.0, "Medium"),
        (600.0, "SemiBold"),
        (700.0, "Bold"),
        (800.0, "ExtraBold"),
        (900.0, "Black"),
    ];
    NAMES
        .iter()
        .find(|(value, _)| *value == weight)
        .map_or_else(
            || format!("weight {weight}"),
            |(_, name)| (*name).to_owned(),
        )
}

/// A font opened for use: the parsed face, with the font's axis values
/// applied. Made by [`Font::reader`], used for one piece of work and
/// dropped.
pub(crate) struct Reader<'a> {
    face: ttf::Face<'a>,
    kerning: &'a kern::Plan,
}

impl Reader<'_> {
    /// The glyph for `character`, or `None`. Glyph 0 is the font's own mark
    /// for "no such character", and counts as none.
    pub(crate) fn glyph(&self, character: char) -> Option<GlyphId> {
        self.face
            .glyph_index(character)
            .filter(|glyph| glyph.0 != 0)
            .map(|glyph| GlyphId(glyph.0))
    }

    /// How far the pen moves on after `glyph`, in font units.
    pub(crate) fn advance(&self, glyph: GlyphId) -> f64 {
        self.face
            .glyph_hor_advance(glyph.raw())
            .map_or(0.0, f64::from)
    }

    /// The contours of `glyph`; see [`Font::outline`].
    pub(crate) fn outline(&self, glyph: GlyphId) -> Vec<Contour> {
        let mut builder = Builder::default();
        // `None` is a glyph with no outline, which is an empty one.
        let _ = self.face.outline_glyph(glyph.raw(), &mut builder);
        builder.finish()
    }

    /// The kerning between `left` and `right`, set side by side in a text
    /// of `script`.
    pub(crate) fn kerning(
        &self,
        script: kern::Script,
        left: GlyphId,
        right: GlyphId,
    ) -> kern::Pair {
        self.kerning.pair(&self.face, script, left, right)
    }
}

/// Turns the outline the parser reports into contours.
#[derive(Default)]
struct Builder {
    done: Vec<Contour>,
    open: Option<Contour>,
}

/// A point of an outline: single precision in font units with `y` up
/// becomes double precision with `y` down. Zero stays a plain zero.
fn point(x: f32, y: f32) -> Point {
    Point::new(f64::from(x), 0.0 - f64::from(y))
}

impl Builder {
    fn extend(&mut self, add: impl FnOnce(Contour) -> Contour) {
        // A font that draws before it has moved anywhere is malformed; the
        // stray segment is dropped.
        if let Some(contour) = self.open.take() {
            self.open = Some(add(contour));
        }
    }

    fn close_open(&mut self) {
        let Some(mut contour) = self.open.take() else {
            return;
        };
        // Fonts end a contour with a line back to where it began; closing
        // the contour says the same.
        if let Some(Segment::Line { to }) = contour.segments.last()
            && *to == contour.start
        {
            contour.segments.pop();
        }
        // One point, or a line there and back, encloses nothing. Fonts use
        // such contours as markers, not as ink.
        let only_lines = contour
            .segments
            .iter()
            .all(|segment| matches!(segment, Segment::Line { .. }));
        if contour.segments.is_empty() || (only_lines && contour.segments.len() < 2) {
            return;
        }
        contour.closed = true;
        self.done.push(contour);
    }

    fn finish(mut self) -> Vec<Contour> {
        self.close_open();
        self.done
    }
}

impl ttf::OutlineBuilder for Builder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close_open();
        self.open = Some(Contour::new(point(x, y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let to = point(x, y);
        // A line to where the pen already is draws nothing.
        self.extend(|contour| {
            if contour.end() == to {
                contour
            } else {
                contour.line_to(to)
            }
        });
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.extend(|contour| contour.quad_to(point(x1, y1), point(x, y)));
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.extend(|contour| contour.cubic_to(point(x1, y1), point(x2, y2), point(x, y)));
    }

    fn close(&mut self) {
        self.close_open();
    }
}

/// Parses one face of a font file, and turns what the parser says is wrong
/// into words for the person who chose the file.
fn parse(data: &[u8], index: u32) -> Result<ttf::Face<'_>> {
    let refuse = |detail: &str| Error::format(WHAT, detail);
    let face = match ttf::Face::parse(data, index) {
        Ok(face) => face,
        Err(ttf::FaceParsingError::FaceIndexOutOfBounds) => {
            let count = ttf::fonts_in_collection(data).unwrap_or(1);
            return Err(Error::invalid(
                WHAT,
                "face",
                if count == 1 {
                    format!("the file holds one face, which is face 0; there is no face {index}")
                } else {
                    format!(
                        "the file holds {count} faces, numbered 0 to {}; there is no face {index}",
                        count - 1
                    )
                },
            ));
        }
        Err(ttf::FaceParsingError::UnknownMagic) => {
            return Err(refuse(match data.get(..4) {
                Some(b"wOFF") | Some(b"wOF2") => {
                    "it is a web font (WOFF), which is a font packed for web pages; use the \
                     .ttf or .otf file it was made from"
                }
                Some(_) => "it is not a TrueType or OpenType font file",
                None => "the file is empty, or too short to be a font",
            }));
        }
        Err(_) => return Err(refuse("the font file is damaged or incomplete")),
    };
    if outline_kind(&face).is_none() {
        return Err(refuse(
            "it has no outlines to engrave: it is a bitmap or colour font",
        ));
    }
    if face.number_of_glyphs() == 0 || face.units_per_em() == 0 {
        return Err(refuse("the font file is damaged or incomplete"));
    }
    Ok(face)
}

fn outline_kind(face: &ttf::Face<'_>) -> Option<OutlineKind> {
    let tables = face.tables();
    if tables.glyf.is_some() {
        Some(OutlineKind::TrueType)
    } else if tables.cff.is_some() || tables.cff2.is_some() {
        Some(OutlineKind::PostScript)
    } else {
        None
    }
}

/// The top of `character`'s outline above the baseline, in font units, if
/// the font has the character and it draws something above the line.
fn height_of(face: &ttf::Face<'_>, character: char) -> Option<f64> {
    let glyph = face.glyph_index(character)?;
    let bounds = face.glyph_bounding_box(glyph)?;
    Some(f64::from(bounds.y_max)).filter(|height| *height > 0.0)
}

fn read_metrics(face: &ttf::Face<'_>) -> Metrics {
    let units_per_em = f64::from(face.units_per_em());
    let stated = |value: Option<i16>| value.map(f64::from).filter(|height| *height > 0.0);
    // What the font states, then what it draws, then what most fonts have.
    let cap_height = stated(face.capital_height())
        .or_else(|| {
            ['H', 'I', 'X', 'E']
                .iter()
                .find_map(|&c| height_of(face, c))
        })
        .unwrap_or(0.7 * units_per_em);
    let x_height = stated(face.x_height())
        .or_else(|| ['x', 'z', 'v'].iter().find_map(|&c| height_of(face, c)))
        .unwrap_or(0.5 * units_per_em);
    Metrics {
        units_per_em,
        ascent: f64::from(face.ascender()).max(0.0),
        // A font states its descent as a height below zero.
        descent: (0.0 - f64::from(face.descender())).max(0.0),
        line_gap: f64::from(face.line_gap()).max(0.0),
        cap_height,
        x_height,
    }
}

impl FaceInfo {
    fn read(face: &ttf::Face<'_>, index: u32, kerning: kern::Source) -> Self {
        let family = name(face, ttf::name_id::TYPOGRAPHIC_FAMILY)
            .or_else(|| name(face, ttf::name_id::FAMILY));
        let style = name(face, ttf::name_id::TYPOGRAPHIC_SUBFAMILY)
            .or_else(|| name(face, ttf::name_id::SUBFAMILY));
        let full_name = name(face, ttf::name_id::FULL_NAME);
        // A font with no usable names at all is still a font.
        let family = family
            .or_else(|| full_name.clone())
            .unwrap_or_else(|| "Unnamed font".to_owned());
        let style = style.unwrap_or_default();
        let full_name = full_name.unwrap_or_else(|| {
            if style.is_empty() {
                family.clone()
            } else {
                format!("{family} {style}")
            }
        });
        let axes = face
            .variation_axes()
            .into_iter()
            .map(|axis| {
                let tag: String = axis.tag.to_chars().iter().collect();
                let default = f64::from(axis.def_value);
                Axis {
                    name: name(face, axis.name_id).unwrap_or_else(|| tag.clone()),
                    min: f64::from(axis.min_value),
                    default,
                    max: f64::from(axis.max_value),
                    value: default,
                    tag,
                }
            })
            .collect();
        FaceInfo {
            face: index,
            family,
            style,
            full_name,
            version: name(face, ttf::name_id::VERSION),
            copyright: name(face, ttf::name_id::COPYRIGHT_NOTICE),
            license: name(face, ttf::name_id::LICENSE),
            license_url: name(face, ttf::name_id::LICENSE_URL),
            glyphs: face.number_of_glyphs(),
            // `parse` has made sure there are outlines.
            outlines: outline_kind(face).unwrap_or(OutlineKind::TrueType),
            weight: face.weight().to_number(),
            italic: face.is_italic() || face.is_oblique(),
            monospaced: face.is_monospaced(),
            kerning,
            axes,
        }
    }
}

/// The Windows language id of English as written in the United States,
/// which is the language almost every font names itself in.
const ENGLISH_US: u16 = 0x0409;

/// The font's name of kind `id`, in the best form the file has: English
/// before another language, Unicode before the old Macintosh encoding.
fn name(face: &ttf::Face<'_>, id: u16) -> Option<String> {
    let mut best: Option<(u8, String)> = None;
    for record in face.names() {
        if record.name_id != id {
            continue;
        }
        let (rank, text) = if record.is_unicode() {
            let rank = match record.platform_id {
                ttf::PlatformId::Windows if record.language_id == ENGLISH_US => 0,
                ttf::PlatformId::Unicode => 1,
                _ => 2,
            };
            (rank, record.to_string())
        } else if record.platform_id == ttf::PlatformId::Macintosh && record.encoding_id == 0 {
            // Mac Roman, which agrees with ASCII for the letters, digits
            // and marks a font's name is made of. Any other byte is shown
            // as a mark of something unreadable, not guessed at.
            let text = record
                .name
                .iter()
                .map(|&byte| {
                    if byte < 0x80 {
                        char::from(byte)
                    } else {
                        '\u{fffd}'
                    }
                })
                .collect();
            (3, Some(text))
        } else {
            continue;
        };
        let Some(text) = text.map(|text| tidy(&text)).filter(|text| !text.is_empty()) else {
            continue;
        };
        if best.as_ref().is_none_or(|(held, _)| rank < *held) {
            best = Some((rank, text));
        }
    }
    best.map(|(_, text)| text)
}

/// A name as it is kept: without the padding some fonts put around it,
/// without characters that mean nothing in text, and no longer than
/// [`MAX_NAME_CHARS`].
fn tidy(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter(|character| *character != '\0')
        .take(MAX_NAME_CHARS)
        .collect();
    kept.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testfont::{self, Kerning, blocks, blocks_font};
    use ember_core::error::ErrorKind;

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn a_font_says_what_it_is() {
        let font = blocks_font();
        let info = font.info();
        assert_eq!(info.face, 0);
        assert_eq!(info.family, "Blocks");
        assert_eq!(info.style, "Regular");
        assert_eq!(info.full_name, "Blocks Regular");
        assert_eq!(info.version.as_deref(), Some("Version 1.000"));
        assert_eq!(
            info.copyright.as_deref(),
            Some("Made for tests; no rights reserved")
        );
        assert_eq!(info.license, None);
        // Twelve glyphs and the one every font has for "no such character".
        assert_eq!(info.glyphs, 13);
        assert_eq!(info.outlines, OutlineKind::TrueType);
        assert_eq!(info.weight, 400);
        assert!(!info.italic && !info.monospaced);
        assert_eq!(info.kerning, kern::Source::KernTable);
        assert!(info.axes.is_empty());

        assert_eq!(font.family(), "Blocks");
        assert_eq!(font.label(), "Blocks Regular");
        assert_eq!(font.weight(), 400.0);
        assert!(format!("{font:?}").contains("Blocks Regular"));
    }

    #[test]
    fn metrics_are_distances_in_font_units() {
        let metrics = blocks_font().metrics();
        assert_eq!(
            metrics,
            Metrics {
                units_per_em: 1000.0,
                ascent: 800.0,
                // Stated as -200 in the file; a distance here.
                descent: 200.0,
                line_gap: 0.0,
                cap_height: 700.0,
                x_height: 500.0,
            }
        );
        assert_eq!(metrics.line_height(), 1000.0);
    }

    #[test]
    fn a_font_that_states_no_heights_is_measured() {
        let mut unstated = blocks();
        unstated.heights = None;
        // Its H is made 720 tall, so that the measure is told from the
        // usual figure.
        unstated.glyphs[1].contours = vec![testfont::rect(50, 0, 650, 720)];
        let font = Font::from_bytes(unstated.build(), 0).unwrap();
        let metrics = font.metrics();
        assert_eq!(metrics.cap_height, 720.0);
        // It has no x, z or v to measure: half the em, as most fonts are.
        assert_eq!(metrics.x_height, 500.0);
    }

    #[test]
    fn characters_map_to_glyphs_and_glyphs_have_widths() {
        let font = blocks_font();
        let h = font.glyph('H').unwrap();
        assert_eq!(h, GlyphId(2));
        assert_eq!(font.advance(h), 700.0);
        assert_eq!(font.advance(font.glyph(' ').unwrap()), 250.0);
        assert!(font.has('o') && font.has('\''));
        assert!(!font.has('Z') && !font.has('é') && !font.has('\u{1F525}'));
        // A glyph number the font does not have is no width and no ink.
        assert_eq!(font.advance(GlyphId(999)), 0.0);
        assert!(font.outline(GlyphId(999)).is_empty());
    }

    #[test]
    fn an_outline_is_closed_contours_with_y_down() {
        let font = blocks_font();
        let outline = font.outline(font.glyph('H').unwrap());
        assert_eq!(outline.len(), 1);
        let block = &outline[0];
        assert!(block.closed);
        // Up the left side, across the top, down the right: the line back
        // along the baseline is the closing of the contour.
        assert_eq!(
            block.points().collect::<Vec<_>>(),
            [
                pt(50.0, 0.0),
                pt(50.0, -700.0),
                pt(650.0, -700.0),
                pt(650.0, 0.0)
            ]
        );
        assert_eq!(block.segments.len(), 3);
        // Clockwise as drawn, which Emberline counts as positive.
        assert_eq!(block.signed_area(), 600.0 * 700.0);
        let bounds = block.bounds();
        assert_eq!((bounds.min, bounds.max), (pt(50.0, -700.0), pt(650.0, 0.0)));

        // A descender lies below the baseline: at positive y.
        let p = font.outline(font.glyph('p').unwrap());
        assert_eq!(p[0].bounds().max.y, 200.0);
        assert_eq!(p[0].bounds().min.y, -500.0);

        // A space draws nothing.
        assert!(font.outline(font.glyph(' ').unwrap()).is_empty());
    }

    #[test]
    fn a_hole_runs_the_other_way_to_its_outline() {
        let font = blocks_font();
        let ring = font.outline(font.glyph('o').unwrap());
        assert_eq!(ring.len(), 2);
        assert_eq!(ring[0].signed_area(), 500.0 * 500.0);
        assert_eq!(ring[1].signed_area(), -(300.0 * 300.0));
        assert!(ring.iter().all(|contour| contour.closed));
    }

    #[test]
    fn a_quadratic_curve_becomes_the_cubic_that_draws_the_same() {
        let font = blocks_font();
        let outline = font.outline(font.glyph('c').unwrap());
        assert_eq!(outline.len(), 1);
        let round = &outline[0];
        assert_eq!(round.start, pt(0.0, 0.0));
        assert_eq!(round.segments.len(), 2);
        let Segment::Cubic { ctrl1, ctrl2, to } = round.segments[0] else {
            panic!("the first segment is the curve");
        };
        // Two thirds of the way from each end to the quadratic's control
        // point, which is at (0, -500).
        assert!(ctrl1.distance(pt(0.0, -1000.0 / 3.0)) < 1e-9);
        assert!(ctrl2.distance(pt(500.0 / 3.0, -500.0)) < 1e-9);
        assert_eq!(to, pt(500.0, -500.0));
        assert_eq!(round.segments[1], Segment::Line { to: pt(500.0, 0.0) });
        // The triangle under the chord, and the two thirds of the corner
        // triangle that a quadratic curve encloses with its chord.
        let expected = 125_000.0 + 2.0 / 3.0 * 125_000.0;
        assert!((round.signed_area() - expected).abs() < 1e-6);
    }

    #[test]
    fn what_is_not_a_font_is_refused_in_plain_words() {
        let refusal = |data: &[u8]| {
            let error = Font::from_bytes(data, 0).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Format, "{error}");
            error.to_string()
        };
        assert_eq!(
            refusal(b""),
            "cannot read font: the file is empty, or too short to be a font"
        );
        assert_eq!(
            refusal(b"just some text, not a font at all"),
            "cannot read font: it is not a TrueType or OpenType font file"
        );
        assert!(refusal(b"wOF2 and the rest of a web font").contains("it is a web font (WOFF)"));
        assert!(refusal(b"\x89PNG\r\n\x1a\n and a picture").contains("not a TrueType"));

        // A real font cut short at every length is refused or read, and
        // never brings the program down.
        let whole = blocks().build();
        for length in 0..whole.len() {
            if let Ok(font) = Font::from_bytes(&whole[..length], 0) {
                // Whatever was read can be used without harm.
                for character in ['H', 'o', 'c', ' '] {
                    if let Some(glyph) = font.glyph(character) {
                        let _ = (font.advance(glyph), font.outline(glyph));
                    }
                }
            }
        }
        assert!(Font::from_bytes(&whole[..200], 0).is_err());
    }

    #[test]
    fn a_damaged_font_never_brings_the_program_down() {
        // Bytes changed one at a time throughout the file: every result is
        // a font that can be used or a refusal.
        let whole = blocks().build();
        for at in 0..whole.len() {
            for value in [0x00, 0xFF, whole[at].wrapping_add(1)] {
                let mut damaged = whole.clone();
                damaged[at] = value;
                if let Ok(font) = Font::from_bytes(damaged, 0) {
                    let _ = font.metrics();
                    for character in ['H', 'o', 'A', 'V'] {
                        if let Some(glyph) = font.glyph(character) {
                            let _ = (font.advance(glyph), font.outline(glyph));
                        }
                    }
                    let _ = crate::shape::shape(&font, "AVoH", &crate::shape::Spacing::default());
                }
            }
        }
    }

    #[test]
    fn a_face_the_file_does_not_have_is_an_invalid_request() {
        let error = Font::from_bytes(blocks().build(), 3).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        assert_eq!(
            error.to_string(),
            "invalid font: face: the file holds one face, which is face 0; there is no face 3"
        );
        let faces = Font::faces(&blocks().build()).unwrap();
        assert_eq!(faces.len(), 1);
        assert_eq!(faces[0].full_name, "Blocks Regular");
        assert!(Font::faces(b"nothing").is_err());
    }

    #[test]
    fn a_font_of_one_weight_cannot_be_given_another() {
        let error = blocks_font().with_weight(700.0).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        assert_eq!(
            error.to_string(),
            "invalid font: weight: Blocks comes in one weight, Regular"
        );
        let error = blocks_font().with_axis("wdth", 80.0).unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid font: axis wdth: Blocks is not a variable font; it comes as it is"
        );
    }

    #[test]
    fn weights_have_names() {
        assert_eq!(weight_name(400.0), "Regular");
        assert_eq!(weight_name(600.0), "SemiBold");
        assert_eq!(weight_name(900.0), "Black");
        assert_eq!(weight_name(650.0), "weight 650");
    }

    #[test]
    fn a_font_with_no_kerning_says_so() {
        let mut plain = blocks();
        plain.kerning = Kerning::None;
        let font = Font::from_bytes(plain.build(), 0).unwrap();
        assert_eq!(font.info().kerning, kern::Source::None);
    }

    #[test]
    fn a_font_is_plain_data_that_threads_can_share() {
        fn shareable<T: Send + Sync + Clone + 'static>() {}
        shareable::<Font>();
        // A copy shares the bytes and sets the same.
        let font = blocks_font();
        let copy = font.clone();
        assert_eq!(copy.outline(GlyphId(2)), font.outline(GlyphId(2)));
    }
}
