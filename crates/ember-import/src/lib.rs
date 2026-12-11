#![doc = include_str!("../README.md")]

mod color;
mod exif;
mod heic;
mod jpeg;
mod orient;
mod png;
#[cfg(test)]
mod tests;

use std::path::Path;

use serde::Serialize;

use ember_core::error::{Error, Result};
use ember_core::raster::Picture;

pub use color::ColorProfile;
pub use orient::Orientation;

/// The most memory a picture may take once it is opened: one gibibyte.
///
/// A 45-megapixel photo is 135 megabytes as 8-bit RGB and 360 as 16-bit RGB
/// with alpha, so this is room to spare for anything a camera makes. The
/// limit is there for the file that is not what it seems: a few hundred
/// bytes can claim to be a picture of a hundred thousand pixels a side, and
/// the claim is refused before any memory is asked for.
///
/// It is the size of the opened picture, not of the work of opening it:
/// while a colour JPEG is being opened there are two copies, the decoder's
/// and the upright one, so the most that is ever held is twice this. A
/// file is also refused, before memory is taken, when it is far too short
/// to hold the picture it claims, so reaching that takes a file of
/// megabytes, not of bytes.
pub const MAX_DECODED_BYTES: u64 = 1 << 30;

/// The largest file that is read at all. No picture file of a picture within
/// [`MAX_DECODED_BYTES`] comes near it.
const MAX_FILE_BYTES: u64 = 2 * MAX_DECODED_BYTES;

/// The kinds of file that are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFormat {
    /// Portable Network Graphics.
    Png,
    /// JPEG, as cameras and phones write it.
    Jpeg,
    /// HEIC: HEIF with HEVC pictures, as an iPhone writes it.
    Heic,
}

impl ImageFormat {
    /// The format's name as people write it.
    pub const fn label(self) -> &'static str {
        match self {
            ImageFormat::Png => "PNG",
            ImageFormat::Jpeg => "JPEG",
            ImageFormat::Heic => "HEIC",
        }
    }
}

/// What a file said about itself, beyond its pixels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImageInfo {
    /// The kind of file it was.
    pub format: ImageFormat,
    /// How the stored picture was turned to stand it upright. This has been
    /// done: the picture that comes with this is the right way up.
    pub orientation: Orientation,
    /// The colour space the file declares. The values are read as sRGB
    /// whatever it is; [`ColorProfile::warning`] says when a person should
    /// be told.
    pub color_profile: ColorProfile,
}

/// A picture read from a file, with what the file said about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// The pixels, upright, in the layout the file had.
    pub picture: Picture,
    /// What else the file said.
    pub info: ImageInfo,
}

/// Reads the PNG, JPEG or HEIC file at `path`.
///
/// The kind of file is told from its contents, not its name. Fails with
/// [`Error::Io`] if the file cannot be opened, and with [`Error::Format`],
/// in words meant for the person who chose the file, for anything that is
/// not a PNG, JPEG or HEIC that can be read: another kind of image, a
/// damaged or incomplete file, a rare kind of JPEG or HEIC, or a picture
/// larger than [`MAX_DECODED_BYTES`].
pub fn read(path: impl AsRef<Path>) -> Result<Image> {
    let path = path.as_ref();
    let name_the_file = |error: Error| match error {
        Error::Format { what, detail } => Error::Format {
            what,
            detail: format!("{}: {detail}", path.display()),
        },
        other => other,
    };
    let length = std::fs::metadata(path)
        .map_err(|error| Error::io(path, error))?
        .len();
    if length > MAX_FILE_BYTES {
        return Err(name_the_file(not_read(format!(
            "it is {}, and no picture that {} opens comes in a file that large",
            megabytes(u128::from(length)),
            ember_core::APP_NAME
        ))));
    }
    let bytes = std::fs::read(path).map_err(|error| Error::io(path, error))?;
    decode(&bytes).map_err(name_the_file)
}

/// Reads a PNG, JPEG or HEIC file that is already in memory. Fails as
/// [`read`] does, without a file name to give.
pub fn decode(bytes: &[u8]) -> Result<Image> {
    let (picture, info) = match format_of(bytes) {
        Some(ImageFormat::Png) => png::decode(bytes)?,
        Some(ImageFormat::Jpeg) => jpeg::decode(bytes)?,
        Some(ImageFormat::Heic) => heic::decode(bytes)?,
        None => return Err(not_read(not_an_image(bytes))),
    };
    Ok(Image { picture, info })
}

/// The kind of file `head`, the first bytes of a file, begins, if it is a
/// kind this crate reads. The first 512 bytes are enough for any of them.
///
/// This is how [`decode`] tells what it has been given, so a file this
/// says is a PNG, a JPEG or a HEIC is read as one; whether the rest of it
/// is sound is not known until it is.
pub fn format_of(head: &[u8]) -> Option<ImageFormat> {
    if head.starts_with(png::SIGNATURE) {
        Some(ImageFormat::Png)
    } else if head.starts_with(jpeg::SIGNATURE) {
        Some(ImageFormat::Jpeg)
    } else if heic::is_heic(head) {
        Some(ImageFormat::Heic)
    } else {
        None
    }
}

/// An error for a file that is not one this crate reads. `detail` is a
/// clause about the file that begins "it is" or "it has".
pub(crate) fn not_read(detail: String) -> Error {
    Error::format("image", detail)
}

/// An error for a file of the right kind whose contents are broken.
pub(crate) fn damaged(format: &str, detail: String) -> Error {
    Error::format(
        "image",
        format!("it is a damaged or incomplete {format} file ({detail})"),
    )
}

/// A number of bytes in the unit people know a picture's size by.
fn megabytes(bytes: u128) -> String {
    let megabytes = bytes as f64 / (1024.0 * 1024.0);
    if megabytes >= 10.0 {
        format!("{megabytes:.0} MB")
    } else {
        format!("{megabytes:.1} MB")
    }
}

/// Refuses a picture that would take more than [`MAX_DECODED_BYTES`] to
/// open. Called with what a file's header claims, before anything is
/// allocated.
pub(crate) fn check_size(width: u32, height: u32, bytes_per_pixel: u64) -> Result<()> {
    // Two 32-bit sides and a few bytes a pixel can exceed 64 bits.
    let needed = u128::from(width) * u128::from(height) * u128::from(bytes_per_pixel);
    if needed <= u128::from(MAX_DECODED_BYTES) {
        return Ok(());
    }
    Err(not_read(format!(
        "it is {width} x {height} pixels, which takes {} of memory to open, and the most {} \
         opens is {}",
        megabytes(needed),
        ember_core::APP_NAME,
        megabytes(u128::from(MAX_DECODED_BYTES)),
    )))
}

/// What to say of a file that is not a PNG, a JPEG or a HEIC: what it is,
/// where that can be told from its first bytes, so that the person knows
/// what to convert.
fn not_an_image(bytes: &[u8]) -> String {
    let name = ember_core::APP_NAME;
    if bytes.is_empty() {
        return "it is empty".to_owned();
    }
    let kind = recognize(bytes);
    match kind {
        Some(kind) => {
            format!(
                "it is {kind}, and {name} reads PNG, JPEG and HEIC; save it as one of those first"
            )
        }
        None => format!("it is not a PNG, JPEG or HEIC file, which are what {name} reads"),
    }
}

/// The kind of file `bytes` begins, for the kinds a person might well try to
/// open, as a phrase with its article.
fn recognize(bytes: &[u8]) -> Option<&'static str> {
    let starts = |prefix: &[u8]| bytes.starts_with(prefix);
    let at = |offset: usize, expected: &[u8]| {
        bytes.get(offset..offset + expected.len()) == Some(expected)
    };
    if starts(b"GIF87a") || starts(b"GIF89a") {
        return Some("a GIF image");
    }
    if starts(b"RIFF") && at(8, b"WEBP") {
        return Some("a WebP image");
    }
    // The container that HEIC, AVIF, videos and some cameras' raw files
    // share: a box named "ftyp" whose brands say which it is. A HEIC is
    // read, and does not come here.
    if at(4, b"ftyp") {
        return Some(if heic::is_avif(bytes) {
            "an AVIF image"
        } else if bytes.get(8..12) == Some(b"crx ") {
            "a camera's raw file"
        } else {
            "a video or another kind of media file"
        });
    }
    // TIFF, which is also what most cameras' raw files are built on.
    if starts(b"II*\0") || starts(b"MM\0*") {
        return Some("a TIFF image or a camera's raw file");
    }
    if starts(b"BM") && bytes.len() >= 14 && at(6, &[0, 0, 0, 0]) {
        return Some("a BMP image");
    }
    if starts(b"8BPS") {
        return Some("a Photoshop file");
    }
    if starts(b"%PDF") {
        return Some("a PDF document");
    }
    if starts(&[0, 0, 0, 0x0C, b'j', b'P', b' ', b' ']) || starts(&[0xFF, 0x4F, 0xFF, 0x51]) {
        return Some("a JPEG 2000 image");
    }
    if starts(&[0xFF, 0x0A]) || starts(&[0, 0, 0, 0x0C, b'J', b'X', b'L', b' ']) {
        return Some("a JPEG XL image");
    }
    // Text that begins like a drawing: an SVG, with or without the XML
    // declaration, after an optional byte-order mark and white space.
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = &text[text
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .unwrap_or(text.len())..];
    if text.starts_with(b"<svg") || text.starts_with(b"<?xml") {
        return Some("an SVG drawing or another XML file");
    }
    None
}
