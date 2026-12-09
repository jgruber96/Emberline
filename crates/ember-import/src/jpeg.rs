//! Reading a JPEG file.
//!
//! The decoding is the `zune-jpeg` crate's. What is decided here:
//!
//! - **Which JPEGs are read.** Grey and colour pictures of eight bits a
//!   sample, baseline or progressive: what cameras, phones and nearly all
//!   software write. The rare kinds (twelve bits, arithmetic coding,
//!   lossless, CMYK, colour stored as plain RGB) are recognized from the
//!   file's header and refused in plain words, before the decoder is asked.
//! - **A file that is plainly damaged is refused.** The decoder is run in
//!   its strict mode, in which a file that stops early or whose data does
//!   not decode is an error. In its tolerant mode it would return such a
//!   picture with the missing part filled in grey, and say nothing, which
//!   is no way to find out on a finished tumbler.
//!
//!   **Not all damage can be told.** A JPEG has no checksums: flipped bits
//!   in its picture data often still decode, to a wrong picture, and a file
//!   cut short and then given an end marker reads as a whole one with its
//!   lower part blank. A download that simply stopped has no end marker
//!   and is refused. The preview is where the rest is caught.
//! - **A file too short for the size it claims is refused** before memory
//!   is taken for it: the format cannot hold more than 512 pixels in a
//!   byte, so a few hundred bytes cannot ask for a gigabyte.
//! - **The same bytes on every platform.** The decoder is built without its
//!   processor-specific code (see the workspace's `Cargo.toml`) and is told
//!   not to use any, so its arithmetic is plain integers everywhere, and a
//!   golden file made from a photo on one system matches on another.

use zune_jpeg::JpegDecoder;
use zune_jpeg::errors::DecodeErrors;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use ember_core::error::{Error, Result};
use ember_core::raster::{Picture, Raster};

use crate::color::{self, ColorProfile};
use crate::exif;
use crate::orient::{Orientation, upright};
use crate::{ImageFormat, ImageInfo, check_size, damaged, not_read};

/// The first three bytes of every JPEG file: the start-of-image marker and
/// the first byte of the marker that follows it.
pub(crate) const SIGNATURE: &[u8] = &[0xFF, 0xD8, 0xFF];

/// What a JPEG's header says about how the picture is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Frame {
    /// The second byte of the start-of-frame marker, which names the coding
    /// process: `0xC0` baseline, `0xC2` progressive, and so on.
    process: u8,
    /// Bits per sample.
    precision: u8,
    width: u16,
    height: u16,
    /// The identifier the file gives each component, in order.
    components: Vec<u8>,
    /// The colour transform flag of an Adobe segment, if there is one:
    /// 0 for none, 1 for the usual one, 2 for the four-colour one.
    adobe_transform: Option<u8>,
    /// Whether the file has a JFIF segment, which implies the usual colour
    /// transform.
    jfif: bool,
    /// Whether the file carries an embedded colour profile, in one segment
    /// or several.
    icc: bool,
}

/// Reads the segments of a JPEG up to its first scan and returns what they
/// say about the frame, or `None` if no frame header is found there.
fn frame(bytes: &[u8]) -> Option<Frame> {
    let mut found: Option<Frame> = None;
    let mut adobe_transform = None;
    let mut jfif = false;
    let mut icc = false;
    let mut at = 2;
    loop {
        // A marker is a byte of all ones and a byte that says which; any
        // number of all-ones bytes may come before it as filling. Stray
        // bytes between segments are passed over here; whether they make
        // the file unreadable is the decoder's to say.
        if *bytes.get(at)? != 0xFF {
            at += 1;
            continue;
        }
        while *bytes.get(at + 1)? == 0xFF {
            at += 1;
        }
        let marker = bytes[at + 1];
        at += 2;
        match marker {
            // Markers that stand alone, with no length after them.
            0x01 | 0xD0..=0xD8 => continue,
            // The data begins, or the file ends: the header is over.
            0xDA | 0xD9 => break,
            _ => {}
        }
        let length = usize::from(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
        let body = bytes.get(at + 2..at + length.max(2))?;
        match marker {
            // Start of frame, in all its kinds. 0xC4, 0xC8 and 0xCC share
            // the range and are other things.
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                let count = usize::from(*body.get(5)?);
                let components = body
                    .get(6..6 + count * 3)?
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|component| component[0])
                    .collect();
                // Only the first frame header counts; a second would be a
                // hierarchical file, which the first already rules out.
                found.get_or_insert(Frame {
                    process: marker,
                    precision: body[0],
                    height: u16::from_be_bytes([body[1], body[2]]),
                    width: u16::from_be_bytes([body[3], body[4]]),
                    components,
                    adobe_transform: None,
                    jfif: false,
                    icc: false,
                });
            }
            0xE0 if body.starts_with(b"JFIF\0") => jfif = true,
            0xE2 if body.starts_with(b"ICC_PROFILE\0") => icc = true,
            0xEE if body.starts_with(b"Adobe") && body.len() >= 12 => {
                adobe_transform = Some(body[11]);
            }
            _ => {}
        }
        at += length.max(2);
    }
    found.map(|frame| Frame {
        adobe_transform,
        jfif,
        icc,
        ..frame
    })
}

/// How the components of a frame are to be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    Grey,
    Color,
}

/// Decides whether a frame is of a kind that is read, and how; a plain
/// refusal otherwise.
fn layout(frame: &Frame) -> Result<Layout> {
    let name = ember_core::APP_NAME;
    match frame.process {
        // Baseline, extended sequential and progressive, all with Huffman
        // coding.
        0xC0..=0xC2 => {}
        0xC3 | 0xC7 | 0xCB | 0xCF => {
            return Err(not_read(format!(
                "it is a lossless JPEG, a rare kind that {name} does not read; save it as an \
                 ordinary JPEG or as PNG"
            )));
        }
        0xC9..=0xCE => {
            return Err(not_read(format!(
                "it is a JPEG with arithmetic coding, a rare kind that {name} does not read; \
                 save it again as an ordinary JPEG"
            )));
        }
        _ => {
            return Err(not_read(format!(
                "it is a hierarchical JPEG, a rare kind that {name} does not read; save it again \
                 as an ordinary JPEG"
            )));
        }
    }
    if frame.precision != 8 {
        return Err(not_read(format!(
            "it is a JPEG with {} bits a sample, and {name} reads JPEGs of 8; save it as an \
             8-bit JPEG, or as a 16-bit PNG to keep the extra depth",
            frame.precision
        )));
    }
    if frame.width == 0 || frame.height == 0 {
        return Err(damaged(
            "JPEG",
            "its header does not state its size".to_owned(),
        ));
    }
    match frame.components.len() {
        1 => Ok(Layout::Grey),
        3 => {
            // Colour in a JPEG is brightness and two colour differences
            // unless the file says otherwise. It says otherwise with an
            // Adobe segment whose transform flag is 0, or by naming its
            // components R, G and B. The decoder takes components so named
            // as plain RGB whatever else the file says, so a file that
            // names them so and also claims the usual transform (with a
            // JFIF segment, say) contradicts itself, and is refused with
            // the rest: there is no telling which half to believe.
            let named_rgb = frame.components == *b"RGB";
            let stored_as_rgb = named_rgb || frame.adobe_transform == Some(0);
            if stored_as_rgb {
                Err(not_read(format!(
                    "it is a JPEG that stores its colour as plain red, green and blue, a rare \
                     kind that {name} does not read; save it again as an ordinary JPEG"
                )))
            } else {
                Ok(Layout::Color)
            }
        }
        4 => Err(not_read(format!(
            "it is a CMYK JPEG, made for print, and {name} reads grey and RGB pictures; convert \
             it to RGB and save it again"
        ))),
        count => Err(not_read(format!(
            "it is a JPEG with {count} colour components, and {name} reads those with 1 or 3"
        ))),
    }
}

/// Decodes a JPEG file held in memory.
pub(crate) fn decode(bytes: &[u8]) -> Result<(Picture, ImageInfo)> {
    let Some(frame) = frame(bytes) else {
        return Err(damaged(
            "JPEG",
            "it has no picture header where one should be; or it is a kind of JPEG that is \
             not read"
                .to_owned(),
        ));
    };
    let layout = layout(&frame)?;
    let (width, height) = (u32::from(frame.width), u32::from(frame.height));
    let channels = match layout {
        Layout::Grey => 1,
        Layout::Color => 3,
    };
    check_size(width, height, channels)?;
    // The least a JPEG can spend is a bit on each block of 64 pixels, so a
    // file holds at most 512 pixels a byte. One that claims more is cut
    // short or made up, and is refused before memory is taken for it.
    if u64::from(width) * u64::from(height) > MAX_PIXELS_PER_BYTE * bytes.len() as u64 {
        return Err(damaged(
            "JPEG",
            "the file is far too short for the size of picture it says it holds".to_owned(),
        ));
    }

    let options = DecoderOptions::default()
        // A file that is damaged or stops early is an error, not a picture
        // with a grey patch.
        .set_strict_mode(true)
        // Plain arithmetic only: the same result on every processor.
        .set_use_unsafe(false)
        // The format's own limit. The limit that matters is `check_size`.
        .set_max_width(usize::from(u16::MAX))
        .set_max_height(usize::from(u16::MAX))
        .jpeg_set_out_colorspace(match layout {
            Layout::Grey => ColorSpace::Luma,
            Layout::Color => ColorSpace::RGB,
        });
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.decode_headers().map_err(|error| failed(&error))?;

    let size = decoder
        .output_buffer_size()
        .filter(|&size| size as u64 == u64::from(width) * u64::from(height) * channels)
        .ok_or_else(|| {
            damaged(
                "JPEG",
                "its header and its data disagree about its size".to_owned(),
            )
        })?;
    let mut decoded = Vec::new();
    decoded.try_reserve_exact(size).map_err(|_| {
        Error::format(
            "image",
            format!("there is not enough memory for its {width} x {height} pixels"),
        )
    })?;
    decoded.resize(size, 0);
    decoder
        .decode_into(&mut decoded)
        .map_err(|error| failed(&error))?;

    let tags = decoder
        .exif()
        .map(|block| exif::parse(block))
        .unwrap_or_default();
    let orientation = tags
        .orientation
        .and_then(Orientation::from_tag)
        .unwrap_or_default();
    // An embedded profile says more than the camera's tags do.
    let color_profile: ColorProfile = match decoder.icc_profile() {
        Some(profile) => color::from_icc(&profile),
        // A profile is there, in pieces the decoder could not put together:
        // that is a profile that cannot be read, not the absence of one.
        None if frame.icc => color::from_icc(&[]),
        None => color::from_exif(tags.color),
    };
    // The decoder is done with; what it held is freed before the one copy
    // that follows is made.
    drop(decoder);

    let picture = match layout {
        Layout::Grey if orientation == Orientation::Upright => {
            // The decoder's bytes are the pixels: no copy is needed.
            Picture::Gray8(Raster::from_vec(width, height, decoded)?)
        }
        Layout::Grey => Picture::Gray8(upright(&decoded, width, height, orientation, |&[v]| v)?),
        Layout::Color => Picture::Rgb8(upright(
            &decoded,
            width,
            height,
            orientation,
            |&pixel: &[u8; 3]| pixel,
        )?),
    };

    Ok((
        picture,
        ImageInfo {
            format: ImageFormat::Jpeg,
            orientation,
            color_profile,
        },
    ))
}

/// The decoder's complaint, as an error a person can read.
fn failed(error: &DecodeErrors) -> Error {
    let detail = match error {
        DecodeErrors::ExhaustedData => "the file ends before the picture does".to_owned(),
        DecodeErrors::FormatStatic(message) if message.contains("Premature end") => {
            "the file ends before the picture does".to_owned()
        }
        DecodeErrors::Unsupported(scheme) => {
            return not_read(format!(
                "it is a JPEG of a kind that {} does not read ({scheme:?})",
                ember_core::APP_NAME
            ));
        }
        // The decoder's own words are for programmers, and change from
        // one version of it to the next.
        _ => "its picture data does not decode".to_owned(),
    };
    damaged("JPEG", detail)
}

/// The most pixels a JPEG can hold in a byte of file: a block of 64 pixels
/// costs at least one bit.
const MAX_PIXELS_PER_BYTE: u64 = 512;

#[cfg(test)]
mod tests {
    use super::*;

    /// A JPEG header made of the given segments, each `(marker, body)`,
    /// ending where the data would begin.
    fn header(segments: &[(u8, Vec<u8>)]) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8];
        for (marker, body) in segments {
            bytes.extend_from_slice(&[0xFF, *marker]);
            bytes.extend_from_slice(&(body.len() as u16 + 2).to_be_bytes());
            bytes.extend_from_slice(body);
        }
        bytes.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x02]);
        bytes
    }

    fn start_of_frame(precision: u8, width: u16, height: u16, components: &[u8]) -> Vec<u8> {
        let mut body = vec![precision];
        body.extend_from_slice(&height.to_be_bytes());
        body.extend_from_slice(&width.to_be_bytes());
        body.push(components.len() as u8);
        for &id in components {
            body.extend_from_slice(&[id, 0x11, 0]);
        }
        body
    }

    fn jfif() -> (u8, Vec<u8>) {
        (0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0".to_vec())
    }

    fn adobe(transform: u8) -> (u8, Vec<u8>) {
        let mut body = b"Adobe\0\x64\0\0\0\0".to_vec();
        body.push(transform);
        (0xEE, body)
    }

    fn refusal(segments: &[(u8, Vec<u8>)]) -> String {
        let frame = frame(&header(segments)).expect("the header has a frame");
        layout(&frame).unwrap_err().to_string()
    }

    #[test]
    fn the_header_is_read_up_to_the_data() {
        let bytes = header(&[
            jfif(),
            (0xDB, vec![0; 65]),
            (0xC0, start_of_frame(8, 640, 480, &[1, 2, 3])),
        ]);
        assert_eq!(
            frame(&bytes),
            Some(Frame {
                process: 0xC0,
                precision: 8,
                width: 640,
                height: 480,
                components: vec![1, 2, 3],
                adobe_transform: None,
                jfif: true,
                icc: false,
            })
        );
    }

    #[test]
    fn filling_before_a_marker_and_an_adobe_segment_after_the_frame_are_understood() {
        let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xFF, 0xFF, 0xC2];
        let body = start_of_frame(8, 10, 20, &[1]);
        bytes.extend_from_slice(&(body.len() as u16 + 2).to_be_bytes());
        bytes.extend_from_slice(&body);
        let (marker, body) = adobe(1);
        bytes.extend_from_slice(&[0xFF, marker]);
        bytes.extend_from_slice(&(body.len() as u16 + 2).to_be_bytes());
        bytes.extend_from_slice(&body);
        bytes.extend_from_slice(&[0xFF, 0xDA]);
        let found = frame(&bytes).unwrap();
        assert_eq!((found.process, found.width, found.height), (0xC2, 10, 20));
        assert_eq!(found.adobe_transform, Some(1));
        assert!(!found.jfif);
    }

    #[test]
    fn a_header_with_no_frame_or_cut_short_has_none() {
        assert_eq!(frame(&header(&[jfif()])), None);
        assert_eq!(frame(&[0xFF, 0xD8]), None);
        assert_eq!(frame(&[0xFF, 0xD8, 0x00, 0x00]), None);
        let whole = header(&[jfif(), (0xC0, start_of_frame(8, 4, 4, &[1]))]);
        // Cut anywhere before the frame header is complete, there is none.
        for length in 0..whole.len() - 4 {
            assert_eq!(frame(&whole[..length]), None, "{length} bytes");
        }
        // A length that claims less than its own two bytes does not stall
        // the reading.
        assert_eq!(
            frame(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x00, 0xFF, 0xD9]),
            None
        );
    }

    #[test]
    fn grey_and_colour_frames_are_read() {
        for process in [0xC0, 0xC1, 0xC2] {
            let grey = frame(&header(&[(process, start_of_frame(8, 4, 4, &[1]))])).unwrap();
            assert_eq!(layout(&grey).unwrap(), Layout::Grey);
            let color = frame(&header(&[
                jfif(),
                (process, start_of_frame(8, 4, 4, &[1, 2, 3])),
            ]))
            .unwrap();
            assert_eq!(layout(&color).unwrap(), Layout::Color);
        }
        // An Adobe segment that says the usual transform is used.
        let adobe_ycc = frame(&header(&[
            adobe(1),
            (0xC0, start_of_frame(8, 4, 4, &[1, 2, 3])),
        ]))
        .unwrap();
        assert_eq!(layout(&adobe_ycc).unwrap(), Layout::Color);
        // Components named R, G and B in a file with a JFIF segment: the
        // names say plain RGB and the segment says not, and the decoder
        // would go by the names. Refused, as plain RGB is.
        let jfif_rgb = frame(&header(&[jfif(), (0xC0, start_of_frame(8, 4, 4, b"RGB"))])).unwrap();
        let error = layout(&jfif_rgb).unwrap_err();
        assert!(
            error.to_string().contains("plain red, green and blue"),
            "{error}"
        );
    }

    #[test]
    fn stray_bytes_between_segments_do_not_hide_the_header() {
        let mut bytes = vec![0xFF, 0xD8, 0x00, 0x41];
        bytes.extend_from_slice(&header(&[(0xC0, start_of_frame(8, 4, 4, &[1]))])[2..]);
        let found = frame(&bytes).unwrap();
        assert_eq!((found.width, found.height), (4, 4));
        // And a profile's segments are noticed.
        let mut profile = b"ICC_PROFILE\0".to_vec();
        profile.extend_from_slice(&[1, 3, 0, 0]);
        let with = frame(&header(&[
            (0xE2, profile),
            (0xC0, start_of_frame(8, 4, 4, &[1])),
        ]));
        assert!(with.unwrap().icc);
        assert!(!found.icc);
    }

    #[test]
    fn the_rare_kinds_are_refused_in_plain_words() {
        let colour = |process: u8, precision: u8| {
            refusal(&[
                jfif(),
                (process, start_of_frame(precision, 4, 4, &[1, 2, 3])),
            ])
        };
        assert!(
            colour(0xC3, 8).contains("lossless JPEG"),
            "{}",
            colour(0xC3, 8)
        );
        assert!(
            colour(0xC9, 8).contains("arithmetic coding"),
            "{}",
            colour(0xC9, 8)
        );
        assert!(colour(0xCA, 8).contains("arithmetic coding"));
        assert!(colour(0xCB, 8).contains("lossless JPEG"));
        assert!(
            colour(0xC5, 8).contains("hierarchical JPEG"),
            "{}",
            colour(0xC5, 8)
        );
        assert!(
            colour(0xC1, 12).contains("12 bits a sample"),
            "{}",
            colour(0xC1, 12)
        );

        let cmyk = refusal(&[adobe(2), (0xC0, start_of_frame(8, 4, 4, &[1, 2, 3, 4]))]);
        assert!(cmyk.contains("CMYK JPEG"), "{cmyk}");
        let two = refusal(&[(0xC0, start_of_frame(8, 4, 4, &[1, 2]))]);
        assert!(two.contains("2 colour components"), "{two}");

        // Colour stored as plain RGB: said by Adobe's flag, or by the
        // components' names when nothing else is said.
        let by_flag = refusal(&[adobe(0), (0xC0, start_of_frame(8, 4, 4, &[1, 2, 3]))]);
        assert!(by_flag.contains("plain red, green and blue"), "{by_flag}");
        let by_name = refusal(&[(0xC0, start_of_frame(8, 4, 4, b"RGB"))]);
        assert!(by_name.contains("plain red, green and blue"), "{by_name}");

        let no_size = refusal(&[(0xC0, start_of_frame(8, 0, 4, &[1]))]);
        assert!(no_size.contains("does not state its size"), "{no_size}");

        // Every refusal is of the kind for a file that is not what was
        // expected, and names the product once.
        for message in [&cmyk, &by_flag, &colour(0xC9, 8)] {
            assert!(
                message.starts_with("cannot read image: it is a"),
                "{message}"
            );
            assert_eq!(message.matches("Emberline").count(), 1, "{message}");
        }
    }
}
