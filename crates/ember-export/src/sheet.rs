//! The job sheet: one printable page (or more) that goes to the laser with
//! the files, saying what to set in xTool Studio and how the piece is placed
//! (brief section 4.7).
//!
//! The sheet is a PDF, written here and depending on nothing: the fonts are
//! two of the fourteen every PDF reader has (Helvetica and its bold), so no
//! font is embedded, and the thumbnail is the compressed data of a PNG that
//! [`crate::png`] already makes, which PDF reads as it is (its `FlateDecode`
//! filter with the PNG predictors, PDF 1.4, section 3.3.3). The file holds no
//! date and no random identifier, so the same sheet is the same bytes on
//! every computer, and a golden file can hold it.
//!
//! # What it says
//!
//! - The job's name, the material and the laser module.
//! - The size of the piece and where it goes.
//! - For an object on the rotary, the object, the rotary mode, the diameter
//!   to type into Studio and which way the top of the design points.
//! - For each layer, the settings to enter in Studio. **Each value is marked
//!   where it came from**: *proven* (the logbook), *untested* (a published
//!   starting point, whose source is listed under the table) or *typed in*
//!   (untested too). A value that is not known is a dash marked *not known*, to
//!   be found with a calibration card: none is ever invented (brief section
//!   5).
//! - Warnings: the do-not-laser list, and anything else that was found.
//! - The steps to take in Studio.
//!
//! Characters outside the Windows-1252 set the standard fonts carry are
//! written as `?`.

use std::fmt::Write as _;
use std::path::Path;

use ember_core::error::{Error, Result};
use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::raster::{Picture, Raster};
use ember_core::settings::{LaserSettings, Setting, SettingOrigin};
use ember_core::units::LineInterval;
use ember_core::{APP_NAME, ENGINE_VERSION};

/// Everything a job sheet says.
#[derive(Debug, Clone, PartialEq)]
pub struct JobSheet {
    /// The job's name: the title of the sheet.
    pub name: String,
    /// The material, as the owner knows it.
    pub material: String,
    /// The laser module, as Studio names it.
    pub module: String,
    /// The size of the piece as it is engraved.
    pub size_mm: Size,
    /// Where the piece goes: on the bed, or on the rotary.
    pub placement: String,
    /// For an object on the rotary: the object, the mode, the diameter to
    /// type into Studio and which way the top points. Empty for a flat job.
    pub object: Vec<Fact>,
    /// The layers, each with the settings to enter in Studio.
    pub layers: Vec<SheetLayer>,
    /// The files that go with the sheet, by name.
    pub files: Vec<String>,
    /// What the owner must know before burning.
    pub warnings: Vec<String>,
    /// The steps to take in Studio, in order.
    pub steps: Vec<String>,
    /// A small picture of the piece.
    pub thumbnail: Option<Picture>,
}

/// One labelled fact: `Diameter to type into Studio: 76.2 mm`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    /// What it is.
    pub label: String,
    /// What it says.
    pub value: String,
}

impl Fact {
    /// A fact with its label.
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
        }
    }
}

/// One layer of the job, with the settings to enter in Studio.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetLayer {
    /// The layer's name.
    pub name: String,
    /// The colour the layer has in the SVG, which is how Studio tells the
    /// layers apart; none for a raster.
    pub color: Option<[u8; 3]>,
    /// What the laser does.
    pub operation: Operation,
    /// The line interval; none for a score.
    pub line_interval: Option<LineInterval>,
    /// Power, speed and passes, each with where it came from.
    pub settings: LaserSettings,
}

/// What a job sheet holds, read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetInfo {
    /// How many pages it has.
    pub pages: usize,
    /// Its text, one item for each piece written, in the order written.
    pub text: Vec<String>,
    /// Whether it has a thumbnail.
    pub thumbnail: bool,
}

// ---------------------------------------------------------------------------
// The page.

/// An A4 page in points, the unit of PDF: a 72nd of an inch.
const PAGE_WIDTH: f64 = 595.28;
const PAGE_HEIGHT: f64 = 841.89;
const MARGIN: f64 = 50.0;
const RIGHT: f64 = PAGE_WIDTH - MARGIN;
const BOTTOM: f64 = MARGIN + 24.0;
/// The largest side of the thumbnail on the page.
const THUMBNAIL_PT: f64 = 150.0;
/// The largest side of the thumbnail's picture, in pixels: 150 points is a
/// little over two inches, so this prints at about 300 dots an inch.
const THUMBNAIL_PX: u32 = 600;
/// The grey of the small print under a value.
const GREY: f64 = 0.38;

/// One of the two fonts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Font {
    Regular,
    Bold,
}

impl Font {
    const fn resource(self) -> &'static str {
        match self {
            Font::Regular => "F1",
            Font::Bold => "F2",
        }
    }
}

/// The widths of Helvetica's characters from space to `~`, in thousandths
/// of the type size, from Adobe's font metrics for the standard fonts.
const REGULAR_WIDTHS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, // ' '../
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, // 0..9
    278, 278, 584, 584, 584, 556, 1015, // :..@
    667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, // A..M
    722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, // N..Z
    278, 278, 278, 469, 556, 333, // [..`
    556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, // a..m
    556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, // n..z
    334, 260, 334, 584, // {..~
];

/// The same for Helvetica Bold.
const BOLD_WIDTHS: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, // ' '../
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, // 0..9
    333, 333, 584, 584, 584, 611, 975, // :..@
    722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, // A..M
    722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, // N..Z
    333, 278, 333, 584, 556, 333, // [..`
    556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, // a..m
    611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, // n..z
    389, 280, 389, 584, // {..~
];

/// The byte that stands for `c` in the fonts' encoding, Windows-1252
/// (`WinAnsiEncoding`), if it has one.
fn win_ansi(c: char) -> Option<u8> {
    let code = u32::from(c);
    match c {
        ' '..='~' => u8::try_from(code).ok(),
        '\u{a0}'..='\u{ff}' => u8::try_from(code).ok(),
        '€' => Some(0x80),
        '‚' => Some(0x82),
        '„' => Some(0x84),
        '…' => Some(0x85),
        '‘' => Some(0x91),
        '’' => Some(0x92),
        '“' => Some(0x93),
        '”' => Some(0x94),
        '•' => Some(0x95),
        '–' => Some(0x96),
        '—' => Some(0x97),
        '™' => Some(0x99),
        _ => None,
    }
}

/// The character a byte of Windows-1252 stands for: the reverse of
/// [`win_ansi`], for the bytes it gives.
fn from_win_ansi(byte: u8) -> char {
    match byte {
        0x80 => '€',
        0x82 => '‚',
        0x84 => '„',
        0x85 => '…',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x95 => '•',
        0x96 => '–',
        0x97 => '—',
        0x99 => '™',
        other => char::from(other),
    }
}

/// The width of one character, in thousandths of the type size. Outside
/// plain ASCII it is that of the letter it is built on, which is close
/// enough to lay out a line: a line is never set so tight that a few units
/// matter.
fn char_width(byte: u8, font: Font) -> u16 {
    let widths = match font {
        Font::Regular => &REGULAR_WIDTHS,
        Font::Bold => &BOLD_WIDTHS,
    };
    let base = |c: u8| widths[usize::from(c - b' ')];
    match byte {
        b' '..=b'~' => base(byte),
        0x85 | 0x97 => 1000,
        0x91 | 0x92 | 0x82 => base(b'\''),
        0x93 | 0x94 | 0x84 => base(b'"'),
        0x95 => 350,
        0x96 | 0x80 => 556,
        0x99 => 1000,
        0xb0 => 400,
        0xd7 | 0xf7 | 0xb1 => 584,
        0xc0..=0xc5 => base(b'A'),
        0xc6 => 1000,
        0xc7 => base(b'C'),
        0xc8..=0xcb => base(b'E'),
        0xcc..=0xcf => base(b'I'),
        0xd0 => base(b'D'),
        0xd1 => base(b'N'),
        0xd2..=0xd6 | 0xd8 => base(b'O'),
        0xd9..=0xdc => base(b'U'),
        0xdd => base(b'Y'),
        0xde => base(b'P'),
        0xdf => 611,
        0xe0..=0xe5 => base(b'a'),
        0xe6 => 889,
        0xe7 => base(b'c'),
        0xe8..=0xeb => base(b'e'),
        0xec..=0xef => 278,
        0xf0 | 0xf2..=0xf6 | 0xf8 => base(b'o'),
        0xf1 => base(b'n'),
        0xf9..=0xfc => base(b'u'),
        0xfd | 0xff => base(b'y'),
        0xfe => base(b'p'),
        _ => 556,
    }
}

/// `text` in the fonts' encoding, with any character it lacks as `?`, and
/// with line breaks and tabs as spaces.
fn encode(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            '\n' | '\r' | '\t' => b' ',
            other => win_ansi(other).unwrap_or(b'?'),
        })
        .collect()
}

/// How wide `text` is set in `font` at `size` points.
fn width_of(text: &[u8], font: Font, size: f64) -> f64 {
    let units: u32 = text.iter().map(|&b| u32::from(char_width(b, font))).sum();
    f64::from(units) * size / 1000.0
}

/// `text` broken into lines no wider than `width`, at spaces; a word wider
/// than a line is broken where it must be.
fn wrap(text: &str, font: Font, size: f64, width: f64) -> Vec<Vec<u8>> {
    let mut lines = Vec::new();
    let mut line: Vec<u8> = Vec::new();
    for word in encode(text).split(|&b| b == b' ').filter(|w| !w.is_empty()) {
        let mut candidate = line.clone();
        if !candidate.is_empty() {
            candidate.push(b' ');
        }
        candidate.extend_from_slice(word);
        if width_of(&candidate, font, size) <= width {
            line = candidate;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        // The word alone, broken if it is wider than a line.
        for &byte in word {
            line.push(byte);
            if width_of(&line, font, size) > width && line.len() > 1 {
                let last = line.pop().unwrap_or(b' ');
                lines.push(std::mem::replace(&mut line, vec![last]));
            }
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

/// `text` cut to fit `width`, with an ellipsis where it was cut.
fn fit(text: &str, font: Font, size: f64, width: f64) -> Vec<u8> {
    let mut bytes = encode(text);
    if width_of(&bytes, font, size) <= width {
        return bytes;
    }
    while !bytes.is_empty() {
        bytes.pop();
        let mut cut = bytes.clone();
        cut.push(0x85);
        if width_of(&cut, font, size) <= width {
            return cut;
        }
    }
    bytes
}

/// A number as PDF writes it: at most two decimals, without trailing
/// zeros, so that the same layout is always the same bytes.
fn num(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    let text = format!("{rounded:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// A PDF string of encoded text: everything outside printable ASCII, and
/// the three characters with a meaning, escaped.
fn pdf_string(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() + 2);
    out.push('(');
    for &byte in bytes {
        match byte {
            b'(' | b')' | b'\\' => {
                out.push('\\');
                out.push(char::from(byte));
            }
            b' '..=b'~' => out.push(char::from(byte)),
            _ => {
                let _ = write!(out, "\\{byte:03o}");
            }
        }
    }
    out.push(')');
    out
}

/// The pages as they are drawn: a content stream for each, and where the
/// next line goes.
struct Pages {
    done: Vec<String>,
    current: String,
    y: f64,
}

impl Pages {
    fn new() -> Self {
        Self {
            done: Vec::new(),
            current: String::new(),
            y: PAGE_HEIGHT - MARGIN,
        }
    }

    /// Starts a new page if `height` more does not fit on this one.
    fn room(&mut self, height: f64) {
        if self.y - height < BOTTOM {
            self.done.push(std::mem::take(&mut self.current));
            self.y = PAGE_HEIGHT - MARGIN;
        }
    }

    /// Sets one line of encoded text with its baseline at `y`.
    fn text_at(&mut self, x: f64, y: f64, font: Font, size: f64, grey: f64, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let _ = writeln!(
            self.current,
            "BT /{} {} Tf {} g {} {} Td {} Tj ET",
            font.resource(),
            num(size),
            num(grey),
            num(x),
            num(y),
            pdf_string(bytes)
        );
    }

    /// Sets a paragraph from the left margin to `right`, moving down.
    fn paragraph(&mut self, text: &str, font: Font, size: f64, indent: f64, right: f64) {
        let leading = size * 1.3;
        for line in wrap(text, font, size, right - MARGIN - indent) {
            self.room(leading);
            self.y -= leading;
            self.text_at(MARGIN + indent, self.y, font, size, 0.0, &line);
        }
    }

    /// A heading, kept with at least a few lines of what follows it.
    fn heading(&mut self, text: &str) {
        self.room(60.0);
        self.y -= 10.0;
        self.paragraph(text, Font::Bold, 12.0, 0.0, RIGHT);
        self.y -= 3.0;
    }

    /// A labelled fact: the label in bold, its value after it, wrapped.
    fn fact(&mut self, fact: &Fact, right: f64) {
        let size = 10.0;
        let label = encode(&format!("{}: ", fact.label));
        let label_width = width_of(&label, Font::Bold, size);
        let leading = size * 1.35;
        let room = (right - MARGIN - label_width).max(60.0);
        let lines = wrap(&fact.value, Font::Regular, size, room);
        for (index, line) in lines.iter().enumerate() {
            self.room(leading);
            self.y -= leading;
            if index == 0 {
                self.text_at(MARGIN, self.y, Font::Bold, size, 0.0, &label);
            }
            self.text_at(MARGIN + label_width, self.y, Font::Regular, size, 0.0, line);
        }
    }

    fn rectangle(&mut self, x: f64, y: f64, width: f64, height: f64, fill: [u8; 3]) {
        let channel = |value: u8| num(f64::from(value) / 255.0);
        let _ = writeln!(
            self.current,
            "{} {} {} rg {} {} {} {} re f 0 G 0.5 w {} {} {} {} re S",
            channel(fill[0]),
            channel(fill[1]),
            channel(fill[2]),
            num(x),
            num(y),
            num(width),
            num(height),
            num(x),
            num(y),
            num(width),
            num(height)
        );
    }

    fn rule(&mut self, y: f64) {
        let _ = writeln!(
            self.current,
            "0.6 G 0.5 w {} {} m {} {} l S",
            num(MARGIN),
            num(y),
            num(RIGHT),
            num(y)
        );
    }

    fn finish(mut self) -> Vec<String> {
        self.done.push(self.current);
        self.done
    }
}

// ---------------------------------------------------------------------------
// The thumbnail.

/// The thumbnail as the sheet holds it: 8-bit RGB, no larger than
/// [`THUMBNAIL_PX`] a side, anything transparent laid on white.
fn thumbnail_pixels(picture: &Picture) -> Result<Raster<[u8; 3]>> {
    let rgba = picture.to_rgba8();
    let size = rgba.size();
    let longest = size.width.max(size.height).max(1);
    // Every `step`th pixel, in each direction, until it is small enough: a
    // thumbnail is for knowing the job at a glance, and the caller can hand
    // over a picture already the size it wants.
    let step = longest.div_ceil(THUMBNAIL_PX).max(1);
    let width = size.width.div_ceil(step);
    let height = size.height.div_ceil(step);
    Raster::from_fn(width, height, |x, y| {
        let [r, g, b, a] = rgba.get(x * step, y * step).copied().unwrap_or([255; 4]);
        let over_white = |value: u8| {
            let alpha = u32::from(a);
            let mixed = (u32::from(value) * alpha + 255 * (255 - alpha) + 127) / 255;
            u8::try_from(mixed).unwrap_or(u8::MAX)
        };
        [over_white(r), over_white(g), over_white(b)]
    })
}

/// A PNG's compressed image data and its size: the `IDAT` chunks joined.
/// Only a PNG of 8-bit RGB without interlacing is taken, which is what
/// [`crate::png::write_picture`] makes of an RGB picture.
fn png_image_data(png: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let broken = || Error::format("thumbnail", "the PNG made for it could not be read back");
    let mut rest = png.strip_prefix(b"\x89PNG\r\n\x1a\n").ok_or_else(broken)?;
    let (mut width, mut height, mut data) = (0, 0, Vec::new());
    while rest.len() >= 12 {
        let length = u32::from_be_bytes(rest[..4].try_into().map_err(|_| broken())?);
        let length = usize::try_from(length).map_err(|_| broken())?;
        let kind = &rest[4..8];
        let body = rest.get(8..8 + length).ok_or_else(broken)?;
        match kind {
            b"IHDR" => {
                if body.len() != 13 || body[8] != 8 || body[9] != 2 || body[12] != 0 {
                    return Err(broken());
                }
                width = u32::from_be_bytes(body[..4].try_into().map_err(|_| broken())?);
                height = u32::from_be_bytes(body[4..8].try_into().map_err(|_| broken())?);
            }
            b"IDAT" => data.extend_from_slice(body),
            _ => {}
        }
        rest = rest.get(8 + length + 4..).ok_or_else(broken)?;
    }
    if width == 0 || height == 0 || data.is_empty() {
        return Err(broken());
    }
    Ok((width, height, data))
}

// ---------------------------------------------------------------------------
// Writing.

/// How a value is marked, under it in the table.
fn origin_note(origin: &SettingOrigin) -> &'static str {
    match origin {
        SettingOrigin::Logbook => "proven",
        SettingOrigin::Published { .. } => "untested",
        SettingOrigin::Manual => "typed in",
    }
}

/// A setting's value and its mark, or a dash and how to find it.
fn cell<T>(setting: Option<&Setting<T>>, show: impl Fn(&T) -> String) -> (String, &'static str) {
    match setting {
        Some(setting) => (show(&setting.value), origin_note(&setting.origin)),
        None => ("—".to_owned(), "not known"),
    }
}

/// The columns of the settings table: their left edges and their widths.
const COLUMNS: [(f64, f64); 6] = [
    (MARGIN + 16.0, 120.0), // layer
    (MARGIN + 140.0, 95.0), // operation
    (MARGIN + 238.0, 55.0), // lines/cm
    (MARGIN + 296.0, 62.0), // power
    (MARGIN + 361.0, 80.0), // speed
    (MARGIN + 444.0, 51.0), // passes
];

fn table(pages: &mut Pages, layers: &[SheetLayer]) {
    let headers = ["Layer", "Operation", "Lines/cm", "Power", "Speed", "Passes"];
    pages.room(40.0);
    pages.y -= 14.0;
    for ((x, width), header) in COLUMNS.iter().zip(headers) {
        let text = fit(header, Font::Bold, 9.0, *width);
        pages.text_at(*x, pages.y, Font::Bold, 9.0, 0.0, &text);
    }
    pages.y -= 5.0;
    pages.rule(pages.y);
    for layer in layers {
        pages.room(30.0);
        pages.y -= 13.0;
        let top = pages.y;
        if let Some(color) = layer.color {
            pages.rectangle(MARGIN, top - 1.0, 9.0, 9.0, color);
        }
        let settings = &layer.settings;
        let (power, power_note) =
            cell(settings.power_percent.as_ref(), |v| format!("{}%", num(*v)));
        let (speed, speed_note) = cell(settings.speed_mm_per_s.as_ref(), |v| {
            format!("{} mm/s", num(*v))
        });
        let (passes, passes_note) = cell(settings.passes.as_ref(), u32::to_string);
        let interval = match layer.line_interval {
            Some(interval) => interval
                .offered_lines_per_cm()
                .map_or_else(|| num(interval.lines_per_cm()), |n| n.to_string()),
            None => "—".to_owned(),
        };
        let cells: [(String, &str); 6] = [
            (layer.name.clone(), ""),
            (layer.operation.label().to_owned(), ""),
            (interval, ""),
            (power, power_note),
            (speed, speed_note),
            (passes, passes_note),
        ];
        for ((x, width), (value, note)) in COLUMNS.iter().zip(&cells) {
            let value = fit(value, Font::Regular, 10.0, *width);
            pages.text_at(*x, top, Font::Regular, 10.0, 0.0, &value);
            let note = fit(note, Font::Regular, 7.5, *width);
            pages.text_at(*x, top - 9.5, Font::Regular, 7.5, GREY, &note);
        }
        pages.y = top - 14.0;
        pages.rule(pages.y);
    }
    // Where each untested starting point was published.
    let mut sources: Vec<&str> = Vec::new();
    for layer in layers {
        let settings = &layer.settings;
        let origins = [
            settings.power_percent.as_ref().map(|s| &s.origin),
            settings.speed_mm_per_s.as_ref().map(|s| &s.origin),
            settings.passes.as_ref().map(|s| &s.origin),
        ];
        for origin in origins.into_iter().flatten() {
            if let SettingOrigin::Published { source } = origin
                && !sources.contains(&source.as_str())
            {
                sources.push(source);
            }
        }
    }
    pages.y -= 4.0;
    pages.paragraph(
        "Proven values come from your logbook. Untested ones are starting points: burn a test \
         on a scrap of the same material first. A value not known is found with a calibration \
         card; none is guessed.",
        Font::Regular,
        8.5,
        0.0,
        RIGHT,
    );
    for source in sources {
        pages.paragraph(
            &format!("Starting point published by: {source}"),
            Font::Regular,
            8.5,
            0.0,
            RIGHT,
        );
    }
}

/// Writes the job sheet as a PDF.
///
/// Fails only if the thumbnail cannot be encoded, or the sheet has no name
/// or no layers.
pub fn write(sheet: &JobSheet) -> Result<Vec<u8>> {
    let mut problems = ember_core::error::Problems::new();
    problems.require_text("name", &sheet.name);
    problems.require(
        !sheet.layers.is_empty(),
        "layers",
        "a job has at least one layer",
    );
    problems.finish("job sheet")?;

    let thumbnail = match &sheet.thumbnail {
        Some(picture) => {
            let pixels = thumbnail_pixels(picture)?;
            let png = crate::png::write_picture(&Picture::Rgb8(pixels))?;
            Some(png_image_data(&png)?)
        }
        None => None,
    };

    let mut pages = Pages::new();
    // The title.
    pages.y -= 20.0;
    let title = fit(&sheet.name, Font::Bold, 20.0, RIGHT - MARGIN);
    pages.text_at(MARGIN, pages.y, Font::Bold, 20.0, 0.0, &title);
    pages.y -= 14.0;
    let subtitle = encode(&format!("Job sheet from {APP_NAME} {ENGINE_VERSION}"));
    pages.text_at(MARGIN, pages.y, Font::Regular, 9.0, GREY, &subtitle);
    pages.y -= 6.0;
    pages.rule(pages.y);

    // The thumbnail at the right, the facts beside it.
    let mut facts_right = RIGHT;
    let mut below_thumbnail = pages.y;
    if let Some((width, height, _)) = &thumbnail {
        let scale = THUMBNAIL_PT / f64::from((*width).max(*height));
        let (w, h) = (f64::from(*width) * scale, f64::from(*height) * scale);
        let (x, y) = (RIGHT - w, pages.y - 10.0 - h);
        let _ = writeln!(
            pages.current,
            "q {} 0 0 {} {} {} cm /Im1 Do Q 0.6 G 0.5 w {} {} {} {} re S",
            num(w),
            num(h),
            num(x),
            num(y),
            num(x),
            num(y),
            num(w),
            num(h)
        );
        facts_right = RIGHT - THUMBNAIL_PT - 16.0;
        below_thumbnail = y;
    }
    pages.y -= 4.0;
    let size = format!(
        "{} × {} mm",
        num(sheet.size_mm.width.get()),
        num(sheet.size_mm.height.get())
    );
    for fact in [
        Fact::new("Material", &sheet.material),
        Fact::new("Laser module", &sheet.module),
        Fact::new("Size", size),
        Fact::new("Placement", &sheet.placement),
    ] {
        pages.fact(&fact, facts_right);
    }
    if !sheet.object.is_empty() {
        pages.y -= 6.0;
        for fact in &sheet.object {
            pages.fact(fact, facts_right);
        }
    }
    pages.y = pages.y.min(below_thumbnail);

    if !sheet.warnings.is_empty() {
        pages.heading("Before you burn");
        for warning in &sheet.warnings {
            pages.paragraph(&format!("• {warning}"), Font::Bold, 10.0, 0.0, RIGHT);
        }
    }

    pages.heading("Settings to enter in xTool Studio");
    table(&mut pages, &sheet.layers);

    if !sheet.steps.is_empty() {
        pages.heading("In xTool Studio");
        for (number, step) in (1..).zip(&sheet.steps) {
            pages.paragraph(
                &format!("{number}. {step}"),
                Font::Regular,
                10.0,
                0.0,
                RIGHT,
            );
        }
    }
    if !sheet.files.is_empty() {
        pages.heading("Files");
        for file in &sheet.files {
            pages.paragraph(file, Font::Regular, 10.0, 0.0, RIGHT);
        }
    }
    let contents = pages.finish();
    Ok(assemble(&sheet.name, &contents, thumbnail.as_ref()))
}

/// Writes the job sheet to a file at `path`; see [`write()`] and
/// [`crate::save`].
pub fn write_file(path: impl AsRef<Path>, sheet: &JobSheet) -> Result<()> {
    crate::save(path, &write(sheet)?)
}

/// Puts the objects of the PDF together: the catalogue, the page tree, the
/// two fonts, the thumbnail, then each page and its contents, with the
/// table of where each object begins.
fn assemble(title: &str, contents: &[String], thumbnail: Option<&(u32, u32, Vec<u8>)>) -> Vec<u8> {
    // Objects 1 to 5 are fixed; each page is two more from 6.
    let page_count = contents.len();
    let page_id = |index: usize| 6 + 2 * index;
    let mut objects: Vec<Vec<u8>> = Vec::new();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    let kids: Vec<String> = (0..page_count)
        .map(|index| format!("{} 0 R", page_id(index)))
        .collect();
    objects.push(
        format!(
            "<< /Type /Pages /Kids [{}] /Count {page_count} >>",
            kids.join(" ")
        )
        .into_bytes(),
    );
    for name in ["Helvetica", "Helvetica-Bold"] {
        objects.push(
            format!(
                "<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>"
            )
            .into_bytes(),
        );
    }
    match thumbnail {
        Some((width, height, data)) => {
            let mut image = format!(
                "<< /Type /XObject /Subtype /Image /Width {width} /Height {height} \
                 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode \
                 /DecodeParms << /Predictor 15 /Colors 3 /BitsPerComponent 8 /Columns {width} >> \
                 /Length {} >>\nstream\n",
                data.len()
            )
            .into_bytes();
            image.extend_from_slice(data);
            image.extend_from_slice(b"\nendstream");
            objects.push(image);
        }
        // An empty object keeps the numbering the same with and without.
        None => objects.push(b"null".to_vec()),
    }
    let resources = if thumbnail.is_some() {
        "<< /Font << /F1 3 0 R /F2 4 0 R >> /XObject << /Im1 5 0 R >> >>"
    } else {
        "<< /Font << /F1 3 0 R /F2 4 0 R >> >>"
    };
    for (index, content) in contents.iter().enumerate() {
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources {resources} \
                 /Contents {} 0 R >>",
                num(PAGE_WIDTH),
                num(PAGE_HEIGHT),
                page_id(index) + 1
            )
            .into_bytes(),
        );
        objects.push(
            format!(
                "<< /Length {} >>\nstream\n{content}endstream",
                content.len()
            )
            .into_bytes(),
        );
    }
    let info_id = objects.len() + 1;
    objects.push(
        format!(
            "<< /Title {} /Producer {} >>",
            pdf_string(&encode(title)),
            pdf_string(&encode(&format!("{APP_NAME} {ENGINE_VERSION}")))
        )
        .into_bytes(),
    );

    // The header's second line marks the file as binary, as the
    // specification advises when a file holds compressed data.
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (number, body) in (1..).zip(&objects) {
        offsets.push(out.len());
        out.extend_from_slice(format!("{number} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        // Each line of the table is twenty bytes: the space before the line
        // break is part of it.
        let _ = writeln!(table, "{offset:010} 00000 n ");
    }
    let _ = write!(
        table,
        "trailer\n<< /Size {} /Root 1 0 R /Info {info_id} 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    out.extend_from_slice(table.as_bytes());
    out
}

// ---------------------------------------------------------------------------
// Reading back.

/// Reads back a job sheet that [`write()`] made: checks that the file holds
/// together (every object where the table says it is), and returns its
/// pages and its text. It is not a reader of PDF in general, and refuses a
/// file it did not write as `Error::Format`.
pub fn inspect(bytes: &[u8]) -> Result<SheetInfo> {
    let refuse = |detail: &str| Error::format("job sheet", detail.to_owned());
    if !bytes.starts_with(b"%PDF-1.4\n") {
        return Err(refuse("it is not a PDF that Emberline wrote"));
    }
    let tail = bytes
        .len()
        .checked_sub(64)
        .map_or(bytes, |start| &bytes[start..]);
    let tail = String::from_utf8_lossy(tail);
    let start = tail
        .rsplit("startxref\n")
        .next()
        .and_then(|rest| rest.lines().next())
        .and_then(|number| number.trim().parse::<usize>().ok())
        .ok_or_else(|| refuse("it has no table of its objects"))?;
    let table = bytes
        .get(start..)
        .filter(|rest| rest.starts_with(b"xref\n"))
        .ok_or_else(|| refuse("the table of its objects is not where the file says"))?;
    let table = String::from_utf8_lossy(table);
    let mut lines = table.lines().skip(1);
    let count: usize = lines
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|count| count.parse().ok())
        .ok_or_else(|| refuse("the table of its objects is damaged"))?;
    let mut objects = Vec::new();
    for (number, line) in lines.skip(1).take(count.saturating_sub(1)).enumerate() {
        let offset: usize = line
            .get(..10)
            .and_then(|offset| offset.parse().ok())
            .ok_or_else(|| refuse("the table of its objects is damaged"))?;
        let header = format!("{} 0 obj\n", number + 1);
        let body = bytes
            .get(offset..)
            .filter(|rest| rest.starts_with(header.as_bytes()))
            .ok_or_else(|| refuse("an object is not where the table says"))?;
        let body = &body[header.len()..];
        let end = find(body, b"\nendobj\n").ok_or_else(|| refuse("an object has no end"))?;
        objects.push(&body[..end]);
    }
    let mut info = SheetInfo {
        pages: 0,
        text: Vec::new(),
        thumbnail: false,
    };
    for object in objects {
        if object.starts_with(b"<< /Type /Page ") {
            info.pages += 1;
        }
        if object.starts_with(b"<< /Type /XObject /Subtype /Image") {
            info.thumbnail = true;
        }
        if object.starts_with(b"<< /Length ") {
            let start = find(object, b"stream\n").ok_or_else(|| refuse("a page is damaged"))?;
            let content = &object[start + 7..];
            info.text.extend(strings_shown(content));
        }
    }
    if info.pages == 0 {
        return Err(refuse("it has no pages"));
    }
    Ok(info)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// The strings a content stream shows, decoded.
fn strings_shown(content: &[u8]) -> Vec<String> {
    let mut found = Vec::new();
    let mut index = 0;
    while index < content.len() {
        if content[index] != b'(' {
            index += 1;
            continue;
        }
        let mut bytes = Vec::new();
        index += 1;
        while index < content.len() && content[index] != b')' {
            let byte = content[index];
            if byte == b'\\' && index + 1 < content.len() {
                let next = content[index + 1];
                if next.is_ascii_digit() && index + 3 < content.len() {
                    let octal = std::str::from_utf8(&content[index + 1..index + 4])
                        .ok()
                        .and_then(|digits| u8::from_str_radix(digits, 8).ok());
                    if let Some(value) = octal {
                        bytes.push(value);
                        index += 4;
                        continue;
                    }
                }
                bytes.push(next);
                index += 2;
                continue;
            }
            bytes.push(byte);
            index += 1;
        }
        index += 1;
        found.push(bytes.into_iter().map(from_win_ansi).collect());
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet() -> JobSheet {
        JobSheet {
            name: "Grandad's tumbler".to_owned(),
            material: "Powder-coated steel".to_owned(),
            module: "20 W blue diode".to_owned(),
            size_mm: Size::new(80.0, 53.25),
            placement: "On the rollers".to_owned(),
            object: vec![Fact::new("Diameter to type into Studio", "76.2 mm")],
            layers: vec![SheetLayer {
                name: "Photo".to_owned(),
                color: None,
                operation: Operation::DitherEngrave,
                line_interval: Some(LineInterval::offered(100).unwrap()),
                settings: LaserSettings {
                    power_percent: Some(Setting::proven(60.0)),
                    speed_mm_per_s: Some(Setting::published(
                        300.0,
                        "xTool material settings (support.xtool.com)",
                    )),
                    passes: None,
                },
            }],
            files: vec!["Grandad's tumbler.png".to_owned()],
            warnings: vec!["Check the coating is not PVC.".to_owned()],
            steps: vec!["Import the PNG (Ctrl+I).".to_owned()],
            thumbnail: None,
        }
    }

    #[test]
    fn the_sheet_says_what_to_set_and_where_each_value_came_from() {
        let info = inspect(&write(&sheet()).unwrap()).unwrap();
        assert_eq!(info.pages, 1);
        assert!(!info.thumbnail);
        let text = info.text;
        for expected in [
            "Grandad's tumbler",
            "Powder-coated steel",
            "80 × 53.25 mm",
            "76.2 mm",
            "dithered engrave",
            "100",
            "60%",
            "proven",
            "300 mm/s",
            "untested",
            "—",
            "not known",
            "Starting point published by: xTool material settings (support.xtool.com)",
            "• Check the coating is not PVC.",
            "1. Import the PNG (Ctrl+I).",
            "Grandad's tumbler.png",
        ] {
            assert!(
                text.iter().any(|t| t == expected),
                "{expected:?} in {text:?}"
            );
        }
    }

    #[test]
    fn the_same_sheet_is_the_same_bytes() {
        assert_eq!(write(&sheet()).unwrap(), write(&sheet()).unwrap());
    }

    #[test]
    fn a_thumbnail_is_embedded_and_a_long_sheet_runs_onto_more_pages() {
        let mut long = sheet();
        long.thumbnail = Some(Picture::Rgba8(
            Raster::from_fn(900, 300, |x, y| {
                [
                    u8::try_from(x % 256).unwrap(),
                    0,
                    0,
                    u8::try_from(y % 256).unwrap(),
                ]
            })
            .unwrap(),
        ));
        long.steps = (0..120).map(|n| format!("Step number {n}.")).collect();
        let bytes = write(&long).unwrap();
        let info = inspect(&bytes).unwrap();
        assert!(info.thumbnail);
        assert!(info.pages >= 2, "{}", info.pages);
        assert!(info.text.iter().any(|t| t == "120. Step number 119."));
        // Reduced to the thumbnail's size, by whole steps.
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/Width 450 /Height 150"), "{text:.2000}");
    }

    #[test]
    fn characters_the_fonts_lack_become_question_marks() {
        let mut odd = sheet();
        odd.name = "Café ✓ 名前 (draft)".to_owned();
        let info = inspect(&write(&odd).unwrap()).unwrap();
        assert_eq!(info.text[0], "Café ? ?? (draft)");
    }

    #[test]
    fn long_text_is_wrapped_and_cut_to_fit() {
        let lines = wrap(&"word ".repeat(60), Font::Regular, 10.0, 200.0);
        assert!(lines.len() > 3);
        for line in &lines {
            assert!(width_of(line, Font::Regular, 10.0) <= 200.0);
        }
        let cut = fit(&"x".repeat(200), Font::Regular, 10.0, 50.0);
        assert_eq!(cut.last(), Some(&0x85));
        assert!(width_of(&cut, Font::Regular, 10.0) <= 50.0);
        // One word too wide for a line is broken.
        let broken = wrap(&"x".repeat(100), Font::Regular, 10.0, 50.0);
        assert!(broken.len() > 1);
    }

    #[test]
    fn a_sheet_with_no_name_or_no_layers_is_refused() {
        let mut empty = sheet();
        empty.name = " ".to_owned();
        empty.layers.clear();
        let error = write(&empty).unwrap_err();
        let fields: Vec<&str> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["name", "layers"]);
    }

    #[test]
    fn what_is_not_a_sheet_is_refused() {
        for bytes in [&b"not a pdf"[..], b"%PDF-1.4\nstartxref\n9999\n%%EOF\n"] {
            let error = inspect(bytes).unwrap_err();
            assert_eq!(error.kind(), ember_core::error::ErrorKind::Format);
        }
        let mut damaged = write(&sheet()).unwrap();
        let at = find(&damaged, b"2 0 obj").unwrap();
        damaged[at] = b'7';
        assert!(inspect(&damaged).is_err());
    }

    #[test]
    fn numbers_are_written_the_same_way_everywhere() {
        assert_eq!(num(1.0), "1");
        assert_eq!(num(1.006), "1.01");
        assert_eq!(num(-0.001), "0");
        assert_eq!(num(595.28), "595.28");
    }
}
