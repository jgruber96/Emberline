//! Reading a PNG file.
//!
//! The decoding is the `png` crate's. What is decided here is what a PNG is
//! turned into: palettes, grey levels of fewer than eight bits and
//! single-colour transparency are all expanded, so that what comes out is
//! one of the eight layouts of [`Picture`]; 16-bit samples are kept at 16
//! bits; and of an animation, the picture a viewer that knows nothing of
//! animations would show.

use std::io::Cursor;

use ember_core::error::{Error, Result};
use ember_core::raster::{Picture, Raster};

use crate::color::{self, ColorProfile};
use crate::exif;
use crate::orient::{Orientation, upright};
use crate::{ImageFormat, ImageInfo, check_size, damaged};

/// The first eight bytes of every PNG file.
pub(crate) const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Decodes a PNG file held in memory.
pub(crate) fn decode(bytes: &[u8]) -> Result<(Picture, ImageInfo)> {
    let failed = |error: png::DecodingError| damaged("PNG", describe(&error));

    // The decoder's own working memory is held to the same limit as the
    // picture, so that a small file cannot ask for a large amount of it.
    let limits = png::Limits {
        bytes: usize::try_from(crate::MAX_DECODED_BYTES).unwrap_or(usize::MAX),
    };
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits);
    // Palette to RGB, fewer than eight bits to eight, and a transparent
    // colour to an alpha channel. Sixteen bits stay sixteen.
    decoder.set_transformations(png::Transformations::EXPAND);
    // Text chunks are of no use here and can be large.
    decoder.set_ignore_text_chunk(true);
    let mut reader = decoder.read_info().map_err(failed)?;

    let (width, height) = {
        let info = reader.info();
        (info.width, info.height)
    };
    let (layout, depth) = reader.output_color_type();
    let channels: u64 = match layout {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        // Expansion leaves no palette; this is here for completeness.
        png::ColorType::Indexed => {
            return Err(damaged(
                "PNG",
                "its palette could not be expanded".to_owned(),
            ));
        }
    };
    let bytes_per_sample: u64 = match depth {
        png::BitDepth::Eight => 1,
        png::BitDepth::Sixteen => 2,
        other => {
            return Err(damaged(
                "PNG",
                format!("its {}-bit samples could not be expanded", other as u8),
            ));
        }
    };
    check_size(width, height, channels * bytes_per_sample)?;

    let size = reader
        .output_buffer_size()
        .ok_or_else(|| damaged("PNG", "its size cannot be worked out".to_owned()))?;
    // A PNG's compression cannot shrink data past 1032 to 1, so a file
    // much shorter than that for the picture it claims is cut short or
    // made up. Refused before memory is taken for it.
    if size as u64 > (bytes.len() as u64).saturating_mul(1032) {
        return Err(damaged(
            "PNG",
            "the file is far too short for the size of picture it says it holds".to_owned(),
        ));
    }
    let mut decoded = Vec::new();
    decoded.try_reserve_exact(size).map_err(|_| {
        Error::format(
            "image",
            format!("there is not enough memory for its {width} x {height} pixels"),
        )
    })?;
    decoded.resize(size, 0);
    let frame = reader.next_frame(&mut decoded).map_err(failed)?;
    decoded.truncate(frame.buffer_size());
    // Read on to the end of the file: an orientation may come after the
    // pixels, and a file that stops short of its end is damaged.
    reader.finish().map_err(failed)?;

    let info = reader.info();
    let tags = info
        .exif_metadata
        .as_deref()
        // Some writers put the six bytes that begin the block in a JPEG
        // here too, where they do not belong.
        .map(|block| block.strip_prefix(b"Exif\0\0").unwrap_or(block))
        .map(exif::parse)
        .unwrap_or_default();
    let orientation = tags
        .orientation
        .and_then(Orientation::from_tag)
        .unwrap_or_default();
    let color_profile = color_profile(info);

    let (w, h) = (frame.width, frame.height);
    let sixteen = |pair: [u8; 2]| u16::from_be_bytes(pair);
    let picture = match (layout, depth) {
        (png::ColorType::Grayscale, png::BitDepth::Eight) => {
            if orientation == Orientation::Upright {
                // The decoder's bytes are the pixels: no copy is needed.
                Picture::Gray8(Raster::from_vec(w, h, decoded)?)
            } else {
                Picture::Gray8(upright(&decoded, w, h, orientation, |&[v]| v)?)
            }
        }
        (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight) => {
            Picture::GrayAlpha8(upright(&decoded, w, h, orientation, |&p: &[u8; 2]| p)?)
        }
        (png::ColorType::Rgb, png::BitDepth::Eight) => {
            Picture::Rgb8(upright(&decoded, w, h, orientation, |&p: &[u8; 3]| p)?)
        }
        (png::ColorType::Rgba, png::BitDepth::Eight) => {
            Picture::Rgba8(upright(&decoded, w, h, orientation, |&p: &[u8; 4]| p)?)
        }
        // A PNG stores sixteen bits with the more significant byte first.
        (png::ColorType::Grayscale, _) => {
            Picture::Gray16(upright(&decoded, w, h, orientation, |&p: &[u8; 2]| {
                sixteen(p)
            })?)
        }
        (png::ColorType::GrayscaleAlpha, _) => {
            Picture::GrayAlpha16(upright(&decoded, w, h, orientation, |p: &[u8; 4]| {
                [sixteen([p[0], p[1]]), sixteen([p[2], p[3]])]
            })?)
        }
        (png::ColorType::Rgb, _) => {
            Picture::Rgb16(upright(&decoded, w, h, orientation, |p: &[u8; 6]| {
                [
                    sixteen([p[0], p[1]]),
                    sixteen([p[2], p[3]]),
                    sixteen([p[4], p[5]]),
                ]
            })?)
        }
        (png::ColorType::Rgba, _) => {
            Picture::Rgba16(upright(&decoded, w, h, orientation, |p: &[u8; 8]| {
                [
                    sixteen([p[0], p[1]]),
                    sixteen([p[2], p[3]]),
                    sixteen([p[4], p[5]]),
                    sixteen([p[6], p[7]]),
                ]
            })?)
        }
        (png::ColorType::Indexed, _) => {
            return Err(damaged(
                "PNG",
                "its palette could not be expanded".to_owned(),
            ));
        }
    };

    Ok((
        picture,
        ImageInfo {
            format: ImageFormat::Png,
            orientation,
            color_profile,
        },
    ))
}

/// What the file says about its colour, taking the most specific statement
/// it makes, in the order the PNG specification gives them: code points,
/// then an embedded profile, then the sRGB chunk, then gamma and
/// chromaticities.
fn color_profile(info: &png::Info<'_>) -> ColorProfile {
    if let Some(points) = info.coding_independent_code_points {
        return color::from_code_points(
            u16::from(points.color_primaries),
            u16::from(points.transfer_function),
        );
    }
    if let Some(profile) = &info.icc_profile {
        return color::from_icc(profile);
    }
    if info.srgb.is_some() {
        return ColorProfile::Srgb;
    }
    if let Some(gamma) = info.gama_chunk {
        let chromaticities = info.chrm_chunk.map(|chromaticities| {
            [
                chromaticities.white,
                chromaticities.red,
                chromaticities.green,
                chromaticities.blue,
            ]
            .map(|(x, y)| (f64::from(x.into_value()), f64::from(y.into_value())))
        });
        return color::from_gamma(f64::from(gamma.into_value()), chromaticities);
    }
    ColorProfile::None
}

/// The decoder's complaint, in words for a person.
fn describe(error: &png::DecodingError) -> String {
    match error {
        png::DecodingError::IoError(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
            "the file ends before the picture does".to_owned()
        }
        png::DecodingError::LimitsExceeded => {
            "it needs more memory than a picture is allowed".to_owned()
        }
        // The decoder's own words are for programmers, and change from
        // one version of it to the next.
        _ => "its data does not decode".to_owned(),
    }
}
