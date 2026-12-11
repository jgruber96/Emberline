//! Reading HEIC: the format an iPhone saves its photos in unless it is set
//! to "Most Compatible".
//!
//! The decoding is the `heic-rs` crate's (decision 33): pure Rust, no unsafe
//! code and, built as it is here, nothing else of its own. What this module
//! adds is what every format gets: the choice of layout, the size limit, the
//! orientation and colour profile to report, and errors in words for a
//! person.
//!
//! **Orientation.** A HEIC states how to show its picture in its `irot`
//! (rotate) and `imir` (mirror) properties, to be applied in the order the
//! file lists them (ISO/IEC 23008-12). Their sum is one of Exif's eight
//! orientations, and the reader applies it as it does a JPEG's: in the one
//! pass that also makes the decoder's bytes into pixels, so that a photo
//! taken upright is not copied twice. A file that also crops (`clap`) is
//! the exception: `heic-rs` then applies every property, and the reader
//! copies its result. An iPhone also writes the same turn as an Exif
//! orientation tag. That tag is not applied as well: HEIF leaves Exif's orientation to describe the picture,
//! not to transform it, and applying both would turn a photo twice. What
//! [`ImageInfo::orientation`] reports is the turn the properties made, in
//! the terms of Exif's eight values.
//!
//! **What is left alone.** An iPhone's file holds more than its photo: a
//! thumbnail, a depth map in portrait photos, a gain map for showing it in
//! HDR. Only the primary image is read. A Live Photo's movement is a
//! separate `.MOV` file, and its `.HEIC` is an ordinary still.
//!
//! **Depth.** An iPhone's photos are 8-bit, its HDR ones 10-bit; 10 bits
//! are read as 16, like a 16-bit PNG.

use ember_core::error::{Error, Result};
use ember_core::raster::Picture;
use heic_rs::{DecodeOptions, Mirror, PixelLayout, Rotation, Transform};

use crate::color::{self, ColorProfile};
use crate::orient::upright;
use crate::{ImageFormat, ImageInfo, Orientation, check_size, damaged, not_read};

/// The brands of a HEIF file whose pictures are HEVC-coded: what an iPhone
/// writes (`heic`, `mif1`) and its relatives. A file of the container that
/// says it is any of these, and does not say it is AVIF, is read as a HEIC.
const HEVC_BRANDS: [&[u8; 4]; 8] = [
    b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1",
];

/// The brands of AVIF: the same container, with AV1 pictures.
const AVIF_BRANDS: [&[u8; 4]; 2] = [b"avif", b"avis"];

/// The brands a file of the HEIF container lists in its `ftyp` box, the
/// major one first, if `bytes` begin with one.
pub(crate) fn brands(bytes: &[u8]) -> Option<Vec<[u8; 4]>> {
    if bytes.get(4..8) != Some(b"ftyp") {
        return None;
    }
    let size = u32::from_be_bytes(bytes.get(0..4)?.try_into().ok()?) as usize;
    // The major brand, the minor version, then the compatible brands, to
    // the end of the box or of what was given.
    let end = size.min(bytes.len());
    let mut brands = vec![bytes.get(8..12)?.try_into().ok()?];
    let mut at = 16;
    while at + 4 <= end {
        brands.push(bytes[at..at + 4].try_into().ok()?);
        at += 4;
    }
    Some(brands)
}

/// Whether `bytes` begin as a HEIC: a HEIF file with HEVC pictures.
pub(crate) fn is_heic(bytes: &[u8]) -> bool {
    brands(bytes).is_some_and(|brands| {
        brands.iter().any(|brand| HEVC_BRANDS.contains(&brand))
            && !brands.iter().any(|brand| AVIF_BRANDS.contains(&brand))
    })
}

/// Whether `bytes` begin as an AVIF.
pub(crate) fn is_avif(bytes: &[u8]) -> bool {
    brands(bytes).is_some_and(|brands| brands.iter().any(|brand| AVIF_BRANDS.contains(&brand)))
}

/// Decodes a HEIC file held in memory.
pub(crate) fn decode(bytes: &[u8]) -> Result<(Picture, ImageInfo)> {
    let about = heic_rs::probe(bytes).map_err(|error| failed(&error))?;
    let deep = about.bit_depth > 8;
    let layout = match (deep, about.has_alpha) {
        (false, false) => PixelLayout::Rgb8,
        (false, true) => PixelLayout::Rgba8,
        (true, false) => PixelLayout::Rgb16,
        (true, true) => PixelLayout::Rgba16,
    };
    check_size(about.width, about.height, layout.bytes_per_pixel() as u64)?;

    // What the file says about itself, from its container alone.
    let context = heic_rs::context::Context::open(bytes).map_err(|error| failed(&error))?;
    let primary = about.primary_item;
    let transforms = context
        .props(primary)
        .map_err(|error| failed(&error))?
        .transforms;
    let orientation = orientation(&transforms);
    let color_profile = match context
        .declared_icc(primary)
        .map_err(|error| failed(&error))?
    {
        Some(profile) => color::from_icc(profile),
        None => match context
            .declared_nclx(primary)
            .map_err(|error| failed(&error))?
        {
            // H.273's "unspecified", both ways, says no more than no box.
            Some(nclx) if nclx.primaries == 2 && nclx.transfer == 2 => ColorProfile::None,
            Some(nclx) => color::from_code_points(nclx.primaries, nclx.transfer),
            None => ColorProfile::None,
        },
    };
    drop(context);

    let crops = transforms
        .iter()
        .any(|transform| matches!(transform, Transform::Crop(_)));
    let options = DecodeOptions {
        layout,
        apply_transforms: crops,
        // A property the decoder cannot act on would change what is shown,
        // so the file is refused rather than shown wrong.
        strict: true,
        ..DecodeOptions::default()
    };
    let image = heic_rs::decode(bytes, &options).map_err(|error| failed(&error))?;
    let (width, height) = (image.width, image.height);
    let data = image.data;
    // The decoder's bytes become pixels, stood upright as they go, unless
    // the decoder has done that already: one copy, after which its own are
    // freed.
    let turn = if crops {
        Orientation::Upright
    } else {
        orientation
    };
    let picture = match layout {
        PixelLayout::Rgb8 => Picture::Rgb8(upright(&data, width, height, turn, |&p: &[u8; 3]| p)?),
        PixelLayout::Rgba8 => {
            Picture::Rgba8(upright(&data, width, height, turn, |&p: &[u8; 4]| p)?)
        }
        PixelLayout::Rgb16 => Picture::Rgb16(upright(&data, width, height, turn, wide::<6, 3>)?),
        _ => Picture::Rgba16(upright(&data, width, height, turn, wide::<8, 4>)?),
    };
    drop(data);
    let size = picture.size();
    if (size.width, size.height) != (about.width, about.height) {
        return Err(damaged(
            "HEIC",
            "its picture is not the size the file says it is".to_owned(),
        ));
    }
    Ok((
        picture,
        ImageInfo {
            format: ImageFormat::Heic,
            orientation,
            color_profile,
        },
    ))
}

/// A pixel of `C` 16-bit samples, from its `B` bytes in the machine's own
/// byte order, which is how the decoder gives them.
fn wide<const B: usize, const C: usize>(bytes: &[u8; B]) -> [u16; C] {
    std::array::from_fn(|channel| u16::from_ne_bytes([bytes[2 * channel], bytes[2 * channel + 1]]))
}

/// What the file's transformative properties did to the stored picture, in
/// the terms of Exif's eight orientations. A crop (`clap`) changes no
/// orientation and is passed over.
///
/// An orientation here is "mirror left to right or not, then turn this
/// many quarter turns clockwise", which is how [`Orientation`]'s own
/// documentation states each of the eight.
fn orientation(transforms: &[Transform]) -> Orientation {
    let (mut mirrored, mut turns) = (false, 0u8);
    for transform in transforms {
        match *transform {
            // irot turns anticlockwise.
            Transform::Rotate(rotation) => {
                let anticlockwise = match rotation {
                    Rotation::None => 0,
                    Rotation::Ccw90 => 1,
                    Rotation::Ccw180 => 2,
                    Rotation::Ccw270 => 3,
                };
                turns = (turns + 4 - anticlockwise) % 4;
            }
            // Mirroring after a turn is mirroring first and turning the
            // other way.
            Transform::Mirror(axis) => {
                mirrored = !mirrored;
                turns = (4 - turns) % 4;
                // Top to bottom is left to right and a half turn.
                if axis == Mirror::TopBottom {
                    turns = (turns + 2) % 4;
                }
            }
            Transform::Crop(_) => {}
        }
    }
    match (mirrored, turns) {
        (false, 0) => Orientation::Upright,
        (false, 1) => Orientation::QuarterTurnRight,
        (false, 2) => Orientation::HalfTurn,
        (false, _) => Orientation::QuarterTurnLeft,
        (true, 0) => Orientation::Mirrored,
        (true, 1) => Orientation::MirroredQuarterTurnRight,
        (true, 2) => Orientation::MirroredHalfTurn,
        (true, _) => Orientation::MirroredQuarterTurnLeft,
    }
}

/// An error from the decoder, in the words used for every format.
fn failed(error: &heic_rs::Error) -> Error {
    match error {
        heic_rs::Error::Unsupported(what) => not_read(format!(
            "it is a kind of HEIC that {} does not read ({what})",
            ember_core::APP_NAME
        )),
        heic_rs::Error::PixelLimit { pixels, max_pixels } => not_read(format!(
            "it is a picture of {} megapixels, and the most {} opens is {}",
            pixels / 1_000_000,
            ember_core::APP_NAME,
            max_pixels / 1_000_000
        )),
        heic_rs::Error::Truncated(_) => {
            damaged("HEIC", "the file ends before the picture does".to_owned())
        }
        // The decoder's own words are for programmers, and change from one
        // version of it to the next.
        _ => damaged("HEIC", "its data does not decode".to_owned()),
    }
}
