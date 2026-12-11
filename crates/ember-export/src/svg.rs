//! SVG: vector artwork as the file xTool Studio opens (brief section 4.7).
//!
//! # What is written
//!
//! ```text
//! <?xml version="1.0" encoding="UTF-8"?>
//! <svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="62.5mm" viewBox="0 0 100 62.5">
//! <path data-layer="Name" fill="#000000" stroke="#000000" stroke-width="0.01" d="M 10 10 L 90 10 L 90 52.5 Z"/>
//! <path data-layer="Outline" fill="none" stroke="#FF0000" stroke-width="0.1" d="M 5 5 L 95 5"/>
//! </svg>
//! ```
//!
//! - **Millimetres on the root, and a viewBox that matches**, so one unit of
//!   the drawing is one millimetre.
//! - **Paths only.** No text, no groups, no styles, no transforms: the root
//!   element and `path` elements, nothing else. One [`Path`] of the artwork,
//!   with its holes, is one `path` element; filled shapes rely on the
//!   non-zero rule, which is what a `path` uses when nothing is said.
//! - **No overlaps in a filled layer.** xTool Studio fills as if by the
//!   even-odd rule and leaves a hole where outlines overlap
//!   (`docs/xtool-facts.md`), so every filled layer is first welded
//!   ([`crate::weld`]): where nothing overlaps it is written as it is, and
//!   where something does, the overlapping outlines are merged into one.
//!   Either way it fills the same by both rules.
//! - **One colour per layer, as the colour of the line.** xTool Studio sorts
//!   what it imports into layers by the colour of its lines
//!   (`docs/xtool-facts.md`), so every path carries its layer's colour as its
//!   `stroke`. A filled layer has the same colour as its `fill`; a scored
//!   layer has `fill="none"`. The colours are [`LAYER_COLORS`], taken in
//!   order by the layers that have artwork.
//! - **Four decimals**, a tenth of a micrometre. Every coordinate is rounded
//!   to that before anything else is done, so that what is checked is exactly
//!   what is written.
//! - Each path names its layer in a `data-layer` attribute. That is for
//!   reading the file back; an importer has no use for it and, like every
//!   SVG reader, passes over attributes it does not know.
//!
//! # Reading back
//!
//! [`read`] takes a file that [`write()`] made and returns the artwork, so that
//! one subcommand's output can be another's input and the preview can be
//! made "from the actual output file" (brief section 4.5). It reads this
//! form of SVG and no other: it is not an SVG importer.
//!
//! [`inspect`] holds a file to the export contract of brief section 7 (it
//! parses, declares millimetres, contains only paths, has the stated size)
//! and says what is in it.

use std::fmt::Write as _;
use std::path::Path as FilePath;

use serde::Serialize;

use ember_core::error::{Error, Result};
use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::vector::{Contour, Path, Point, Segment, VectorArt, VectorLayer};

use crate::xml;

/// One of the colours that tell layers apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LayerColor {
    /// What the colour is called.
    pub name: &'static str,
    /// Red, green and blue.
    pub rgb: [u8; 3],
}

impl LayerColor {
    /// The colour as it is written in the file: `#FF0000`.
    pub fn hex(&self) -> String {
        let [r, g, b] = self.rgb;
        format!("#{r:02X}{g:02X}{b:02X}")
    }
}

/// The colours layers are given, in the order they are taken.
///
/// xTool Studio has eight preset layer colours. xTool's documentation for
/// the software under its former name lists them (black, red, orange,
/// yellow, green, cyan, blue, purple) and says an imported line is put on
/// the layer whose colour is closest to its own; no page gives their values
/// (`docs/xtool-facts.md`). These are the plain forms of those eight names,
/// ordered so that the first few, which are all most jobs use, are as far
/// apart as colours get. Whether Studio keeps all eight apart is one of the
/// things the calibration files are for.
pub const LAYER_COLORS: [LayerColor; 8] = [
    LayerColor {
        name: "black",
        rgb: [0x00, 0x00, 0x00],
    },
    LayerColor {
        name: "red",
        rgb: [0xFF, 0x00, 0x00],
    },
    LayerColor {
        name: "blue",
        rgb: [0x00, 0x00, 0xFF],
    },
    LayerColor {
        name: "green",
        rgb: [0x00, 0xFF, 0x00],
    },
    LayerColor {
        name: "yellow",
        rgb: [0xFF, 0xFF, 0x00],
    },
    LayerColor {
        name: "cyan",
        rgb: [0x00, 0xFF, 0xFF],
    },
    LayerColor {
        name: "purple",
        rgb: [0x80, 0x00, 0x80],
    },
    LayerColor {
        name: "orange",
        rgb: [0xFF, 0x80, 0x00],
    },
];

/// A coordinate is written with four decimals: a tenth of a micrometre, far
/// finer than the laser, and short enough to keep files small. This is ten
/// to that power; [`number`] writes the same four.
pub(crate) const SCALE: f64 = 10_000.0;

/// The width of a scored layer's line, in millimetres: about the width of
/// the line the laser burns, so that a viewer shows what will be engraved.
const SCORE_STROKE_WIDTH: &str = "0.1";

/// The width of the line around a filled shape: there to carry the layer's
/// colour, and too thin to change what a viewer shows.
const FILL_STROKE_WIDTH: &str = "0.01";

const NAMESPACE: &str = "http://www.w3.org/2000/svg";

/// `value` rounded to the precision of the file.
fn snap(value: f64) -> f64 {
    (value * SCALE).round() / SCALE
}

/// A snapped value as it is written: without trailing zeros, and without a
/// sign on zero.
fn number(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// The artwork as the file will hold it: every coordinate and the page
/// rounded to the file's precision, and nothing kept that has nothing to
/// draw (a path with no contours, a layer with no such path).
fn as_written(art: &VectorArt) -> VectorArt {
    let snapped = art.map_points(|point| Point::new(snap(point.x), snap(point.y)));
    VectorArt {
        size_mm: Size::new(
            snap(snapped.size_mm.width.get()),
            snap(snapped.size_mm.height.get()),
        ),
        layers: snapped
            .layers
            .into_iter()
            .map(|layer| VectorLayer {
                paths: layer
                    .paths
                    .into_iter()
                    .filter(|path| !path.contours.is_empty())
                    .collect(),
                ..layer
            })
            .filter(|layer| !layer.paths.is_empty())
            .collect(),
    }
}

/// Writes vector artwork as an SVG file for xTool Studio.
///
/// The artwork is rounded to the file's four decimals and then checked with
/// [`VectorArt::validate`], so nothing invalid is written and what is
/// written is exactly what was checked. Layers and paths with nothing to
/// draw are left out. Filled layers are then welded ([`crate::weld::weld`]),
/// so that no part of one is covered twice. Fails for invalid artwork, for
/// more layers with artwork than there are [`LAYER_COLORS`], and for a
/// layer name that holds a character an XML file cannot carry.
///
/// The artwork is checked twice, as given and as rounded to four decimals.
/// So artwork that is valid only by the last tenth of the page's tolerance
/// (a path between 0.9 and 1 thousandth of a millimetre outside its page)
/// can be refused here: rounding can carry it past the thousandth.
pub fn write(art: &VectorArt) -> Result<String> {
    // Checked as it is first, so that a problem is reported against the
    // artwork that was given, layers and paths counted as the caller counts
    // them; then again as it will be written.
    art.validate()?;
    let art = as_written(art);
    // Welded after rounding, so that what is welded is what is written;
    // the weld checks the artwork again first, as rounded.
    let art = crate::weld::weld(&art)?;
    if art.layers.len() > LAYER_COLORS.len() {
        return Err(Error::invalid(
            "vector artwork",
            "layers",
            format!(
                "{} layers have artwork, and xTool Studio tells layers apart by {} line colours",
                art.layers.len(),
                LAYER_COLORS.len()
            ),
        ));
    }

    let (width, height) = (
        number(art.size_mm.width.get()),
        number(art.size_mm.height.get()),
    );
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        "<svg xmlns=\"{NAMESPACE}\" width=\"{width}mm\" height=\"{height}mm\" viewBox=\"0 0 \
         {width} {height}\">"
    );
    for (layer, color) in art.layers.iter().zip(LAYER_COLORS) {
        let Some(name) = xml::escape_attribute(&layer.name) else {
            return Err(Error::invalid(
                "vector artwork",
                "layers",
                format!(
                    "the layer name {:?} holds a character that an SVG file cannot carry",
                    layer.name
                ),
            ));
        };
        let color = color.hex();
        let (fill, stroke_width) = match layer.operation {
            Operation::Score => ("none", SCORE_STROKE_WIDTH),
            _ => (color.as_str(), FILL_STROKE_WIDTH),
        };
        for path in &layer.paths {
            let _ = writeln!(
                out,
                "<path data-layer=\"{name}\" fill=\"{fill}\" stroke=\"{color}\" \
                 stroke-width=\"{stroke_width}\" d=\"{}\"/>",
                path_data(path)
            );
        }
    }
    out.push_str("</svg>\n");
    Ok(out)
}

/// A path as the `d` attribute's commands: `M` to start a contour, `L` and
/// `C` for its segments, `Z` to close it; all absolute, all separated by
/// single spaces, which is the form the plainest importer can read.
fn path_data(path: &Path) -> String {
    let mut data = String::new();
    let point = |data: &mut String, point: Point| {
        let _ = write!(data, " {} {}", number(point.x), number(point.y));
    };
    for contour in &path.contours {
        if !data.is_empty() {
            data.push(' ');
        }
        data.push('M');
        point(&mut data, contour.start);
        for segment in &contour.segments {
            match *segment {
                Segment::Line { to } => {
                    data.push_str(" L");
                    point(&mut data, to);
                }
                Segment::Cubic { ctrl1, ctrl2, to } => {
                    data.push_str(" C");
                    point(&mut data, ctrl1);
                    point(&mut data, ctrl2);
                    point(&mut data, to);
                }
            }
        }
        if contour.closed {
            data.push_str(" Z");
        }
    }
    data
}

/// Writes `art` as an SVG file at `path`; see [`write()`] and [`crate::save`].
pub fn write_file(path: impl AsRef<FilePath>, art: &VectorArt) -> Result<()> {
    crate::save(path, write(art)?.as_bytes())
}

/// What an SVG file that Emberline wrote contains.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SvgInfo {
    /// The physical size the file declares.
    pub size_mm: Size,
    /// Its layers, in the order they appear.
    pub layers: Vec<SvgLayer>,
}

/// One layer of an SVG file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SvgLayer {
    /// The layer's name.
    pub name: String,
    /// What the laser does with it: a filled engrave or a score.
    pub operation: Operation,
    /// The colour of its lines, as written: `#FF0000`.
    pub color: String,
    /// What that colour is called, if it is one of [`LAYER_COLORS`].
    pub color_name: Option<&'static str>,
    /// How many paths it has.
    pub paths: usize,
}

/// An SVG file, read.
struct Parsed {
    art: VectorArt,
    colors: Vec<String>,
}

/// Reads an SVG file that [`write()`] made back into artwork.
///
/// The artwork is the one that was written, as the file holds it: with its
/// coordinates at four decimals, and without the layers and paths that had
/// nothing to draw. Fails with [`Error::Format`] for a file that is not of
/// that form, saying what is wrong with it, and with [`Error::Invalid`] for
/// one whose artwork does not hold together.
pub fn read(text: &str) -> Result<VectorArt> {
    Ok(parse(text)?.art)
}

/// Reads the SVG file at `path`; see [`read`].
pub fn read_file(path: impl AsRef<FilePath>) -> Result<VectorArt> {
    let path = path.as_ref();
    let text = file_text(path)?;
    read(&text).map_err(|error| crate::name_the_file(error, path))
}

/// The largest SVG file that is read: far more than any artwork Emberline
/// writes, and little enough that reading one cannot take the machine's
/// memory.
const MAX_FILE_BYTES: u64 = 64 << 20;

/// The text of the SVG file at `path`, refused if it is larger than is
/// read.
fn file_text(path: &FilePath) -> Result<String> {
    let length = std::fs::metadata(path)
        .map_err(|error| Error::io(path, error))?
        .len();
    if length > MAX_FILE_BYTES {
        return Err(refuse(format!(
            "{}: it is {} MB, more than the {} MB that is read",
            path.display(),
            length >> 20,
            MAX_FILE_BYTES >> 20
        )));
    }
    std::fs::read_to_string(path).map_err(|error| read_error(path, error))
}

/// The error for a file that could not be read as text: not there, or not
/// text at all.
fn read_error(path: &FilePath, error: std::io::Error) -> Error {
    if error.kind() == std::io::ErrorKind::InvalidData {
        Error::format(
            WHAT,
            format!("{}: it is not text, so it is not an SVG", path.display()),
        )
    } else {
        Error::io(path, error)
    }
}

/// Holds an SVG file to the export contract of brief section 7 and says what
/// it contains: it parses, its root declares millimetres with a viewBox that
/// matches, it contains only paths, and its size is the one stated. Fails as
/// [`read`] does.
pub fn inspect(text: &str) -> Result<SvgInfo> {
    let parsed = parse(text)?;
    let layers = parsed
        .art
        .layers
        .iter()
        .zip(parsed.colors)
        .map(|(layer, color)| SvgLayer {
            name: layer.name.clone(),
            operation: layer.operation,
            color_name: LAYER_COLORS
                .iter()
                .find(|known| known.hex() == color)
                .map(|known| known.name),
            color,
            paths: layer.paths.len(),
        })
        .collect();
    Ok(SvgInfo {
        size_mm: parsed.art.size_mm,
        layers,
    })
}

/// Reads the SVG file at `path` and inspects it; see [`inspect`].
pub fn inspect_file(path: impl AsRef<FilePath>) -> Result<SvgInfo> {
    let path = path.as_ref();
    let text = file_text(path)?;
    inspect(&text).map_err(|error| crate::name_the_file(error, path))
}

/// What the file is called in an error.
const WHAT: &str = "SVG";

fn refuse(detail: impl std::fmt::Display) -> Error {
    Error::format(WHAT, detail)
}

/// A number written plainly: digits, at most one point, an optional minus.
/// No exponent, no plus, no "inf" or "nan", none of which Emberline writes
/// and all of which Rust's own parser would accept.
fn plain_number(text: &str) -> Option<f64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let mut parts = digits.splitn(2, '.');
    let whole = parts.next()?;
    let fraction = parts.next();
    let all_digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if !all_digits(whole) || fraction.is_some_and(|part| !all_digits(part)) {
        return None;
    }
    // Enough digits make a number too large to hold, which is no number.
    text.parse().ok().filter(|value: &f64| value.is_finite())
}

/// Refuses an attribute that could change how the file is drawn. The form
/// [`write()`] makes has `allowed` and nothing else; a file edited by hand
/// may also carry an `id` or a `data-` attribute, which draw nothing. Any
/// other (a `transform`, a `style`, a `fill-rule`, a namespace of its own)
/// would make this reader's account of the file differ from what a viewer
/// or xTool Studio draws from it.
fn only_attributes(element: &xml::Element, place: &str, allowed: &[&str]) -> Result<()> {
    match element.attributes.iter().find(|(name, _)| {
        !allowed.contains(&name.as_str()) && name != "id" && !name.starts_with("data-")
    }) {
        Some((name, _)) => Err(refuse(format!(
            "{place} has the attribute {name:?}, which {} does not write and which may change \
             how the file is drawn",
            ember_core::APP_NAME
        ))),
        None => Ok(()),
    }
}

/// A colour written as `#RRGGBB`, returned in capitals.
fn hex_color(text: &str) -> Option<String> {
    let digits = text.strip_prefix('#')?;
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| format!("#{}", digits.to_ascii_uppercase()))
}

fn parse(text: &str) -> Result<Parsed> {
    let root =
        xml::parse(text).map_err(|error| refuse(format!("it is not well-formed XML: {error}")))?;
    if root.name != "svg" {
        return Err(refuse(format!(
            "its root element is <{}>, not <svg>",
            root.name
        )));
    }
    if root.attribute("xmlns") != Some(NAMESPACE) {
        return Err(refuse(
            "its root element does not declare the SVG namespace",
        ));
    }

    only_attributes(
        &root,
        "its root element",
        &["xmlns", "width", "height", "viewBox"],
    )?;

    // Millimetres on the root, and a viewBox that matches.
    let length = |name: &str| -> Result<f64> {
        let value = root
            .attribute(name)
            .ok_or_else(|| refuse(format!("its root element has no {name}")))?;
        value
            .strip_suffix("mm")
            .and_then(plain_number)
            .filter(|&length| length > 0.0)
            .ok_or_else(|| {
                refuse(format!(
                    "its {name} is {value:?}, not a length in millimetres such as \"100mm\""
                ))
            })
    };
    let (width, height) = (length("width")?, length("height")?);
    let view_box = root
        .attribute("viewBox")
        .ok_or_else(|| refuse("its root element has no viewBox"))?;
    let numbers: Option<Vec<f64>> = view_box.split(' ').map(plain_number).collect();
    if numbers.as_deref() != Some([0.0, 0.0, width, height].as_slice()) {
        return Err(refuse(format!(
            "its viewBox is {view_box:?}, which does not match its size of {} x {} mm (one unit \
             must be one millimetre)",
            number(width),
            number(height)
        )));
    }

    // Paths only.
    if root.has_text {
        return Err(refuse("it has text outside its paths"));
    }
    let mut layers: Vec<VectorLayer> = Vec::new();
    let mut colors: Vec<String> = Vec::new();
    for (index, element) in root.children.iter().enumerate() {
        let place = format!("element {} of the drawing", index + 1);
        if element.name != "path" {
            return Err(refuse(format!(
                "{place} is a <{}>; only paths are allowed",
                element.name
            )));
        }
        if !element.children.is_empty() || element.has_text {
            return Err(refuse(format!("{place}, a path, has something inside it")));
        }
        only_attributes(
            element,
            &place,
            &["data-layer", "fill", "stroke", "stroke-width", "d"],
        )?;
        let attribute = |name: &str| {
            element
                .attribute(name)
                .ok_or_else(|| refuse(format!("{place}, a path, has no {name}")))
        };
        let name = attribute("data-layer")?;
        let stroke = attribute("stroke")?;
        let color = hex_color(stroke).ok_or_else(|| {
            refuse(format!(
                "{place} has the line colour {stroke:?}, not one written as #RRGGBB"
            ))
        })?;
        let fill = attribute("fill")?;
        let operation = if fill == "none" {
            Operation::Score
        } else if hex_color(fill).is_some() {
            Operation::FillEngrave
        } else {
            return Err(refuse(format!(
                "{place} has the fill {fill:?}, which is neither \"none\" nor a colour written \
                 as #RRGGBB"
            )));
        };
        let contours = contours(attribute("d")?)
            .map_err(|problem| refuse(format!("{place} has path data that {problem}")))?;
        if contours.is_empty() {
            return Err(refuse(format!("{place}, a path, draws nothing")));
        }
        let path = Path::new(contours);

        match layers.last_mut() {
            Some(layer) if layer.name == name => {
                if layer.operation != operation {
                    return Err(refuse(format!(
                        "the layer {name:?} has both filled and unfilled paths"
                    )));
                }
                if colors.last() != Some(&color) {
                    return Err(refuse(format!(
                        "the layer {name:?} has lines of more than one colour"
                    )));
                }
                layer.paths.push(path);
            }
            _ => {
                if layers.iter().any(|layer| layer.name == name) {
                    return Err(refuse(format!(
                        "the layer {name:?} appears in two separate places"
                    )));
                }
                if colors.contains(&color) {
                    return Err(refuse(format!(
                        "the layer {name:?} has the same line colour, {color}, as another layer"
                    )));
                }
                // As many as are ever written; it also keeps the two
                // searches above short however long the file.
                if layers.len() == LAYER_COLORS.len() {
                    return Err(refuse(format!(
                        "it has more than {} layers",
                        LAYER_COLORS.len()
                    )));
                }
                layers.push(VectorLayer {
                    name: name.to_owned(),
                    operation,
                    paths: vec![path],
                });
                colors.push(color);
            }
        }
    }

    let art = VectorArt {
        size_mm: Size::new(width, height),
        layers,
    };
    art.validate()?;
    Ok(Parsed { art, colors })
}

/// The contours of a `d` attribute in the form [`write()`] uses: `M x y` to
/// start a contour, `L x y` and `C x1 y1 x2 y2 x y` for its segments, `Z` to
/// close it, each command written out and everything separated by single
/// spaces. On failure, what is wrong, as the end of a sentence.
fn contours(data: &str) -> std::result::Result<Vec<Contour>, String> {
    let mut tokens = data.split(' ').filter(|token| !token.is_empty());
    let mut done: Vec<Contour> = Vec::new();
    let mut open: Option<Contour> = None;

    fn point<'a>(
        tokens: &mut impl Iterator<Item = &'a str>,
        command: &str,
    ) -> std::result::Result<Point, String> {
        let mut coordinate = || {
            let token = tokens
                .next()
                .ok_or_else(|| format!("ends in the middle of {command}"))?;
            plain_number(token)
                .ok_or_else(|| format!("has {token:?} where {command} needs a number"))
        };
        Ok(Point::new(coordinate()?, coordinate()?))
    }

    while let Some(command) = tokens.next() {
        match command {
            "M" => {
                done.extend(open.take());
                open = Some(Contour::new(point(&mut tokens, "M")?));
            }
            "L" | "C" | "Z" => {
                let Some(contour) = open.take() else {
                    return Err(format!("has {command} before any M"));
                };
                match command {
                    "L" => open = Some(contour.line_to(point(&mut tokens, "L")?)),
                    "C" => {
                        let ctrl1 = point(&mut tokens, "C")?;
                        let ctrl2 = point(&mut tokens, "C")?;
                        let to = point(&mut tokens, "C")?;
                        open = Some(contour.cubic_to(ctrl1, ctrl2, to));
                    }
                    // After a Z the next contour must begin with its own M.
                    _ => done.push(contour.close()),
                }
            }
            other => {
                return Err(format!(
                    "has {other:?} where a command is expected; the commands are M, L, C and Z"
                ));
            }
        }
    }
    done.extend(open);
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::error::ErrorKind;

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Contour {
        Contour::polygon(&[
            pt(x, y),
            pt(x + width, y),
            pt(x + width, y + height),
            pt(x, y + height),
        ])
        .unwrap()
    }

    /// A filled layer with a shape that has a hole, and a shape with a
    /// curved edge standing in the hole; and a scored layer with an open
    /// stroke. Nothing in it overlaps, so it is written as it is.
    fn sample() -> VectorArt {
        let outline = rectangle(10.0, 10.0, 80.0, 42.5);
        // The hole runs the other way round.
        let hole = rectangle(20.0, 15.0, 60.0, 30.0).reversed();
        let curved = Contour::new(pt(50.0, 20.0))
            .cubic_to(pt(60.0, 20.0), pt(70.0, 30.0), pt(70.0, 40.0))
            .line_to(pt(50.0, 40.0))
            .close();
        VectorArt {
            size_mm: Size::new(100.0, 62.5),
            layers: vec![
                VectorLayer {
                    name: "Name".to_owned(),
                    operation: Operation::FillEngrave,
                    paths: vec![Path::new(vec![outline, hole]), Path::from(curved)],
                },
                VectorLayer {
                    name: "Outline".to_owned(),
                    operation: Operation::Score,
                    paths: vec![Path::from(
                        Contour::new(pt(5.0, 5.0)).line_to(pt(95.0, 5.0)),
                    )],
                },
            ],
        }
    }

    fn refusal(text: &str) -> String {
        let error = read(text).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Format, "{error}");
        error.to_string()
    }

    /// A file with the given root attributes and body.
    fn file(root: &str, body: &str) -> String {
        format!("<svg xmlns=\"{NAMESPACE}\" {root}>{body}</svg>")
    }

    const ROOT: &str = "width=\"10mm\" height=\"10mm\" viewBox=\"0 0 10 10\"";
    const PATH: &str = "<path data-layer=\"A\" fill=\"none\" stroke=\"#000000\" \
                        stroke-width=\"0.1\" d=\"M 1 1 L 9 9\"/>";

    #[test]
    fn the_file_is_written_exactly_so() {
        let expected = "\
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100mm\" height=\"62.5mm\" viewBox=\"0 0 100 62.5\">
<path data-layer=\"Name\" fill=\"#000000\" stroke=\"#000000\" stroke-width=\"0.01\" d=\"M 10 10 L 90 10 L 90 52.5 L 10 52.5 Z M 20 45 L 80 45 L 80 15 L 20 15 Z\"/>
<path data-layer=\"Name\" fill=\"#000000\" stroke=\"#000000\" stroke-width=\"0.01\" d=\"M 50 20 C 60 20 70 30 70 40 L 50 40 Z\"/>
<path data-layer=\"Outline\" fill=\"none\" stroke=\"#FF0000\" stroke-width=\"0.1\" d=\"M 5 5 L 95 5\"/>
</svg>
";
        assert_eq!(write(&sample()).unwrap(), expected);
    }

    /// Shapes that overlap in a filled layer are written welded into one,
    /// so that xTool Studio, which fills by the even-odd rule, leaves no
    /// hole where they cross.
    #[test]
    fn overlapping_shapes_are_written_as_one() {
        let art = VectorArt {
            size_mm: Size::new(30.0, 30.0),
            layers: vec![VectorLayer {
                name: "Name".to_owned(),
                operation: Operation::FillEngrave,
                paths: vec![
                    Path::from(rectangle(5.0, 5.0, 10.0, 10.0)),
                    Path::from(rectangle(10.0, 10.0, 10.0, 10.5)),
                ],
            }],
        };
        let expected = "\
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"30mm\" height=\"30mm\" viewBox=\"0 0 30 30\">
<path data-layer=\"Name\" fill=\"#000000\" stroke=\"#000000\" stroke-width=\"0.01\" d=\"M 5 5 L 15 5 L 15 10 L 20 10 L 20 20.5 L 10 20.5 L 10 15 L 5 15 Z\"/>
</svg>
";
        let text = write(&art).unwrap();
        assert_eq!(text, expected);
        assert_eq!(inspect(&text).unwrap().layers[0].paths, 1);
        // What is read back is welded already, and writes the same file.
        let back = read(&text).unwrap();
        assert!(!crate::weld::has_overlaps(&back.layers[0]).unwrap());
        assert_eq!(write(&back).unwrap(), text);
    }

    #[test]
    fn what_is_written_reads_back_as_the_same_artwork() {
        let art = sample();
        let text = write(&art).unwrap();
        // The sample's coordinates have no more than four decimals, so it
        // comes back exactly.
        assert_eq!(read(&text).unwrap(), art);
        // And writing what was read gives the same file again.
        assert_eq!(write(&read(&text).unwrap()).unwrap(), text);
    }

    #[test]
    fn coordinates_are_kept_to_four_decimals() {
        let third = 100.0 / 3.0;
        let art = VectorArt {
            size_mm: Size::new(third, 20.0),
            layers: vec![VectorLayer {
                name: "A".to_owned(),
                operation: Operation::Score,
                paths: vec![Path::from(
                    Contour::new(pt(0.123_456_789, 1e-9)).line_to(pt(third, 19.999_96)),
                )],
            }],
        };
        let text = write(&art).unwrap();
        assert!(
            text.contains("width=\"33.3333mm\" height=\"20mm\" viewBox=\"0 0 33.3333 20\""),
            "{text}"
        );
        assert!(text.contains("d=\"M 0.1235 0 L 33.3333 20\""), "{text}");
        let back = read(&text).unwrap();
        assert_eq!(back.size_mm, Size::new(33.3333, 20.0));
        assert_eq!(
            back.layers[0].paths[0].contours[0],
            Contour::new(pt(0.1235, 0.0)).line_to(pt(33.3333, 20.0))
        );
        // Written again, the file is the same: nothing drifts.
        assert_eq!(write(&back).unwrap(), text);
    }

    #[test]
    fn numbers_are_written_plainly() {
        assert_eq!(number(snap(0.0)), "0");
        assert_eq!(number(snap(-0.0)), "0");
        assert_eq!(number(snap(-0.000_01)), "0");
        assert_eq!(number(snap(12.5)), "12.5");
        assert_eq!(number(snap(100.0)), "100");
        assert_eq!(number(snap(0.000_05)), "0.0001");
        assert_eq!(number(snap(-7.123_46)), "-7.1235");
        assert_eq!(number(snap(498.0)), "498");
        // What is written is read back as the very same number.
        for value in [0.1, 1.0 / 3.0, 62.48, 123.456_789, 0.000_149, 319.999_99] {
            let snapped = snap(value);
            assert_eq!(plain_number(&number(snapped)), Some(snapped), "{value}");
        }
    }

    #[test]
    fn only_plain_numbers_are_read() {
        assert_eq!(plain_number("12"), Some(12.0));
        assert_eq!(plain_number("-0.5"), Some(-0.5));
        assert_eq!(plain_number("007.250"), Some(7.25));
        for bad in [
            "", "-", ".", ".5", "5.", "1e3", "+1", "inf", "NaN", "1,5", " 1", "1 ", "0x10", "--1",
            "1.2.3",
        ] {
            assert_eq!(plain_number(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn layers_take_the_colours_in_order() {
        let layer = |index: usize| VectorLayer {
            name: format!("Layer {index}"),
            operation: Operation::Score,
            paths: vec![Path::from(
                Contour::new(pt(1.0, 1.0 + index as f64)).line_to(pt(9.0, 1.0 + index as f64)),
            )],
        };
        let art = VectorArt {
            size_mm: Size::new(10.0, 12.0),
            layers: (0..8).map(layer).collect(),
        };
        let info = inspect(&write(&art).unwrap()).unwrap();
        let colors: Vec<&str> = info
            .layers
            .iter()
            .map(|layer| layer.color.as_str())
            .collect();
        assert_eq!(
            colors,
            [
                "#000000", "#FF0000", "#0000FF", "#00FF00", "#FFFF00", "#00FFFF", "#800080",
                "#FF8000"
            ]
        );
        let names: Vec<_> = info.layers.iter().map(|layer| layer.color_name).collect();
        assert_eq!(
            names,
            [
                "black", "red", "blue", "green", "yellow", "cyan", "purple", "orange"
            ]
            .map(Some)
        );
        // The colours are all different, and there are eight.
        for (index, color) in LAYER_COLORS.iter().enumerate() {
            assert!(
                LAYER_COLORS[..index]
                    .iter()
                    .all(|other| other.rgb != color.rgb)
            );
        }

        // A ninth layer is more than Studio can keep apart.
        let nine = VectorArt {
            size_mm: Size::new(10.0, 12.0),
            layers: (0..9).map(layer).collect(),
        };
        let error = write(&nine).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        assert!(
            error.to_string().contains("9 layers have artwork"),
            "{error}"
        );
    }

    #[test]
    fn layers_and_paths_with_nothing_to_draw_are_left_out() {
        let mut art = sample();
        art.layers.insert(
            0,
            VectorLayer {
                name: "Empty".to_owned(),
                operation: Operation::FillEngrave,
                paths: Vec::new(),
            },
        );
        art.layers[1].paths.push(Path::default());
        let text = write(&art).unwrap();
        // The empty layer takes no colour: the first layer with artwork is
        // still black.
        assert_eq!(text, write(&sample()).unwrap());
        assert_eq!(read(&text).unwrap(), sample());

        // Nothing at all to draw is still a file, with its size.
        let blank = VectorArt {
            size_mm: Size::new(10.0, 5.0),
            layers: Vec::new(),
        };
        let text = write(&blank).unwrap();
        assert_eq!(read(&text).unwrap(), blank);
        assert_eq!(inspect(&text).unwrap().layers, []);
    }

    #[test]
    fn a_layer_name_is_written_so_that_it_reads_back() {
        for name in [
            "Tom & Jerry <\"fast\">",
            "two\nlines",
            "  spaces  ",
            "caf\u{e9} \u{1F525}",
        ] {
            let mut art = sample();
            art.layers[0].name = name.to_owned();
            let back = read(&write(&art).unwrap()).unwrap();
            assert_eq!(back.layers[0].name, name);
        }
        let mut art = sample();
        art.layers[0].name = "bell\u{7}".to_owned();
        let error = write(&art).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        assert!(error.to_string().contains("cannot carry"), "{error}");
    }

    /// A file from anywhere may be handed to the reader. None of these may
    /// crash it, hang it or take much memory; each is refused.
    #[test]
    fn a_hostile_file_is_refused_and_quickly() {
        let root = "width=\"10mm\" height=\"10mm\" viewBox=\"0 0 10 10\"";
        // Nested far deeper than the stack would bear.
        let deep = file(
            root,
            &format!("{}{}", "<g>".repeat(100_000), "</g>".repeat(100_000)),
        );
        assert!(refusal(&deep).contains("nested more than 32 deep"));
        // An element with a great many attributes.
        let attributes: String = (0..100_000).map(|n| format!(" a{n}=\"\"")).collect();
        let wide = file(root, &format!("<path{attributes}/>"));
        assert!(refusal(&wide).contains("more than 64 attributes"));
        // A layer for every path.
        let paths: String = (0..100_000)
            .map(|n| {
                format!(
                    "<path data-layer=\"L{n}\" fill=\"none\" stroke=\"#{n:06X}\" d=\"M 1 1 L 2 2\"/>"
                )
            })
            .collect();
        let started = std::time::Instant::now();
        assert!(refusal(&file(root, &paths)).contains("more than 8 layers"));
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
        // A number too long to be one.
        let huge = format!(
            "width=\"{}mm\" height=\"10mm\" viewBox=\"0 0 10 10\"",
            "9".repeat(400)
        );
        assert!(refusal(&file(&huge, "")).contains("not a length in millimetres"));
    }

    /// What the reader says of a file must be what a viewer would draw from
    /// it, so anything that changes the drawing is refused.
    #[test]
    fn an_attribute_that_changes_the_drawing_is_refused() {
        let root = "width=\"10mm\" height=\"10mm\" viewBox=\"0 0 10 10\"";
        let path = |extra: &str| {
            format!(
                "<path {extra} data-layer=\"A\" fill=\"none\" stroke=\"#000000\" d=\"M 1 1 L 2 2\"/>"
            )
        };
        for extra in [
            "transform=\"scale(10)\"",
            "style=\"display:none\"",
            "fill-rule=\"evenodd\"",
            "xmlns=\"urn:x\"",
            "opacity=\"0\"",
        ] {
            let said = refusal(&file(root, &path(extra)));
            assert!(
                said.contains("may change how the file is drawn"),
                "{extra}: {said}"
            );
        }
        let turned = format!("{root} transform=\"rotate(90)\"");
        assert!(refusal(&file(&turned, &path(""))).contains("its root element has the attribute"));
        // What draws nothing is passed over.
        read(&file(root, &path("id=\"p\" data-note=\"x\""))).unwrap();
        // A path with no data draws nothing, and the writer never makes one.
        let empty = "<path data-layer=\"A\" fill=\"none\" stroke=\"#000000\" d=\"\"/>";
        assert!(refusal(&file(root, empty)).contains("draws nothing"));
    }

    #[test]
    fn invalid_artwork_is_not_written() {
        // Off its page.
        let mut art = sample();
        art.size_mm = Size::new(50.0, 62.5);
        assert_eq!(write(&art).unwrap_err().kind(), ErrorKind::Invalid);
        // An open contour in a filled layer.
        let mut art = sample();
        art.layers[0].paths[0].contours[0].closed = false;
        assert_eq!(write(&art).unwrap_err().kind(), ErrorKind::Invalid);
        // A raster operation on a vector layer.
        let mut art = sample();
        art.layers[0].operation = Operation::DitherEngrave;
        assert_eq!(write(&art).unwrap_err().kind(), ErrorKind::Invalid);
    }

    #[test]
    fn inspecting_a_file_says_what_is_in_it() {
        let info = inspect(&write(&sample()).unwrap()).unwrap();
        assert_eq!(info.size_mm, Size::new(100.0, 62.5));
        assert_eq!(
            info.layers,
            [
                SvgLayer {
                    name: "Name".to_owned(),
                    operation: Operation::FillEngrave,
                    color: "#000000".to_owned(),
                    color_name: Some("black"),
                    paths: 2,
                },
                SvgLayer {
                    name: "Outline".to_owned(),
                    operation: Operation::Score,
                    color: "#FF0000".to_owned(),
                    color_name: Some("red"),
                    paths: 1,
                },
            ]
        );
        assert_eq!(
            serde_json::to_value(&info).unwrap(),
            serde_json::json!({
                "size_mm": { "width": 100.0, "height": 62.5 },
                "layers": [
                    { "name": "Name", "operation": "fill_engrave", "color": "#000000",
                      "color_name": "black", "paths": 2 },
                    { "name": "Outline", "operation": "score", "color": "#FF0000",
                      "color_name": "red", "paths": 1 }
                ]
            })
        );
    }

    #[test]
    fn a_file_edited_by_hand_still_reads() {
        // Another colour in lower case, an attribute this reader has no use
        // for, a comment, and line breaks between elements.
        let text = format!(
            "<?xml version=\"1.0\"?>\n<!-- edited -->\n<svg xmlns=\"{NAMESPACE}\" \
             width=\"10mm\" height=\"10mm\" viewBox=\"0 0 10 10\" id=\"x\">\n  <path \
             id=\"p1\" data-layer=\"A\" fill=\"#12ab34\" stroke=\"#12ab34\" d=\"M 1 1 L 9 1 L 9 \
             9 Z\"/>\n</svg>\n"
        );
        let info = inspect(&text).unwrap();
        assert_eq!(info.layers[0].color, "#12AB34");
        assert_eq!(info.layers[0].color_name, None);
        assert_eq!(info.layers[0].operation, Operation::FillEngrave);
    }

    #[test]
    fn a_file_that_is_not_xml_or_not_svg_is_refused() {
        assert_eq!(
            refusal("not xml at all"),
            "cannot read SVG: it is not well-formed XML: an element is expected here at line 1 \
             column 1"
        );
        assert!(refusal("<svg><path></svg>").contains("</svg> closes <path>"));
        assert_eq!(
            refusal("<html/>"),
            "cannot read SVG: its root element is <html>, not <svg>"
        );
        assert_eq!(
            refusal("<svg width=\"10mm\" height=\"10mm\" viewBox=\"0 0 10 10\"/>"),
            "cannot read SVG: its root element does not declare the SVG namespace"
        );
    }

    #[test]
    fn the_root_must_declare_millimetres_and_a_matching_view_box() {
        assert_eq!(
            refusal(&file("height=\"10mm\" viewBox=\"0 0 10 10\"", "")),
            "cannot read SVG: its root element has no width"
        );
        for width in ["10", "10px", "10in", "1e1mm", "-10mm", "0mm", "mm", "10 mm"] {
            let message = refusal(&file(
                &format!("width=\"{width}\" height=\"10mm\" viewBox=\"0 0 10 10\""),
                "",
            ));
            assert!(
                message.contains("not a length in millimetres"),
                "{width}: {message}"
            );
        }
        assert_eq!(
            refusal(&file("width=\"10mm\" height=\"10mm\"", "")),
            "cannot read SVG: its root element has no viewBox"
        );
        for view_box in [
            "0 0 100 100",
            "0 0 10",
            "1 0 10 10",
            "0 0 10 10 0",
            "0,0,10,10",
            "0 0 37.8 37.8",
            "",
        ] {
            let message = refusal(&file(
                &format!("width=\"10mm\" height=\"10mm\" viewBox=\"{view_box}\""),
                "",
            ));
            assert!(
                message.contains("does not match its size of 10 x 10 mm"),
                "{view_box:?}: {message}"
            );
        }
    }

    #[test]
    fn anything_but_a_path_is_refused() {
        assert_eq!(
            refusal(&file(ROOT, "<text x=\"1\" y=\"1\">Jeff</text>")),
            "cannot read SVG: element 1 of the drawing is a <text>; only paths are allowed"
        );
        assert_eq!(
            refusal(&file(ROOT, &format!("{PATH}<g>{PATH}</g>"))),
            "cannot read SVG: element 2 of the drawing is a <g>; only paths are allowed"
        );
        for other in ["rect", "circle", "image", "style", "defs", "filter", "font"] {
            let message = refusal(&file(ROOT, &format!("<{other}/>")));
            assert!(message.contains("only paths are allowed"), "{message}");
        }
        assert_eq!(
            refusal(&file(ROOT, "hello")),
            "cannot read SVG: it has text outside its paths"
        );
        assert_eq!(
            refusal(&file(
                ROOT,
                "<path data-layer=\"A\" fill=\"none\" stroke=\"#000000\" d=\"M 1 1 L 2 \
                 2\"><title>x</title></path>"
            )),
            "cannot read SVG: element 1 of the drawing, a path, has something inside it"
        );
    }

    #[test]
    fn a_path_must_say_its_layer_its_colours_and_its_data() {
        let path = |attributes: &str| refusal(&file(ROOT, &format!("<path {attributes}/>")));
        assert_eq!(
            path("fill=\"none\" stroke=\"#000000\" d=\"M 1 1 L 2 2\""),
            "cannot read SVG: element 1 of the drawing, a path, has no data-layer"
        );
        assert_eq!(
            path("data-layer=\"A\" fill=\"none\" d=\"M 1 1 L 2 2\""),
            "cannot read SVG: element 1 of the drawing, a path, has no stroke"
        );
        assert_eq!(
            path("data-layer=\"A\" stroke=\"#000000\" d=\"M 1 1 L 2 2\""),
            "cannot read SVG: element 1 of the drawing, a path, has no fill"
        );
        assert_eq!(
            path("data-layer=\"A\" fill=\"none\" stroke=\"#000000\""),
            "cannot read SVG: element 1 of the drawing, a path, has no d"
        );
        assert!(
            path("data-layer=\"A\" fill=\"none\" stroke=\"red\" d=\"M 1 1 L 2 2\"")
                .contains("has the line colour \"red\", not one written as #RRGGBB")
        );
        assert!(
            path("data-layer=\"A\" fill=\"url(#g)\" stroke=\"#000000\" d=\"M 1 1 L 2 2\"")
                .contains("has the fill \"url(#g)\"")
        );
    }

    #[test]
    fn path_data_in_any_other_form_is_refused() {
        let data = |d: &str| {
            refusal(&file(
                ROOT,
                &format!("<path data-layer=\"A\" fill=\"none\" stroke=\"#000000\" d=\"{d}\"/>"),
            ))
        };
        assert!(data("L 1 1").contains("has path data that has L before any M"));
        assert!(data("M 1 1 L 2").contains("ends in the middle of L"));
        assert!(data("M 1 1 C 2 2 3 3").contains("ends in the middle of C"));
        assert!(data("M 1").contains("ends in the middle of M"));
        assert!(data("M 1 1 L 2 x").contains("has \"x\" where L needs a number"));
        // Forms a general SVG reader takes and this one does not: relative
        // commands, commands run together, repeated coordinates, arcs.
        assert!(data("m 1 1 l 2 2").contains("has \"m\" where a command is expected"));
        assert!(data("M1 1L2 2").contains("has \"M1\" where a command is expected"));
        assert!(data("M 1 1 L 2 2 3 3").contains("has \"3\" where a command is expected"));
        assert!(data("M 1 1 A 1 1 0 0 0 2 2").contains("has \"A\" where a command is expected"));
        assert!(data("M 1 1 H 5").contains("has \"H\" where a command is expected"));
        // After a contour is closed, the next must start with its own M.
        assert!(data("M 1 1 L 2 2 L 2 1 Z L 3 3").contains("has L before any M"));
        // A contour with nothing in it is caught by the artwork's own check.
        let error = read(&file(
            ROOT,
            "<path data-layer=\"A\" fill=\"none\" stroke=\"#000000\" d=\"M 1 1\"/>",
        ))
        .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid, "{error}");
    }

    #[test]
    fn layers_must_be_whole_and_distinct() {
        let path = |layer: &str, fill: &str, stroke: &str| {
            format!(
                "<path data-layer=\"{layer}\" fill=\"{fill}\" stroke=\"{stroke}\" d=\"M 1 1 L 9 \
                 1 L 9 9 Z\"/>"
            )
        };
        let black = "#000000";
        let red = "#FF0000";
        assert_eq!(
            refusal(&file(
                ROOT,
                &format!(
                    "{}{}{}",
                    path("A", "none", black),
                    path("B", "none", red),
                    path("A", "none", black)
                )
            )),
            "cannot read SVG: the layer \"A\" appears in two separate places"
        );
        assert_eq!(
            refusal(&file(
                ROOT,
                &format!("{}{}", path("A", "none", black), path("A", black, black))
            )),
            "cannot read SVG: the layer \"A\" has both filled and unfilled paths"
        );
        assert_eq!(
            refusal(&file(
                ROOT,
                &format!("{}{}", path("A", "none", black), path("A", "none", red))
            )),
            "cannot read SVG: the layer \"A\" has lines of more than one colour"
        );
        assert_eq!(
            refusal(&file(
                ROOT,
                &format!(
                    "{}{}",
                    path("A", "none", black),
                    path("B", "none", "#000000")
                )
            )),
            "cannot read SVG: the layer \"B\" has the same line colour, #000000, as another layer"
        );
    }

    #[test]
    fn artwork_that_does_not_hold_together_is_invalid_not_misformatted() {
        // A path off the page the file declares.
        let error = read(&file(
            ROOT,
            "<path data-layer=\"A\" fill=\"none\" stroke=\"#000000\" d=\"M 1 1 L 90 90\"/>",
        ))
        .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        assert!(
            error.to_string().contains("outside the 10 x 10 mm page"),
            "{error}"
        );
    }

    #[test]
    fn the_colours_are_written_as_six_capital_digits() {
        assert_eq!(LAYER_COLORS[1].hex(), "#FF0000");
        assert_eq!(LAYER_COLORS[7].hex(), "#FF8000");
        assert_eq!(hex_color("#ff8000"), Some("#FF8000".to_owned()));
        for bad in ["FF8000", "#FF800", "#FF80000", "#GG0000", "red", "", "#"] {
            assert_eq!(hex_color(bad), None, "{bad:?}");
        }
    }
}
