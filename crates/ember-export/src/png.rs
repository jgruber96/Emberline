//! PNG: the raster that goes to xTool Studio, and plain pictures for the
//! screen (brief section 4.7).
//!
//! # The burn raster
//!
//! [`write_burn`] turns a [`BurnRaster`] into the file the laser engraves
//! from:
//!
//! - **Exact pixel size.** One pixel of the raster is one pixel of the file;
//!   nothing is resampled, here or anywhere after `ember-photo`.
//! - **Black means laser on.** A [`BurnRaster`] says what the laser does;
//!   the file says it the way an image for engraving does, with the dark
//!   pixels burned (`docs/xtool-facts.md` lists this as an assumption still
//!   to be confirmed on the machine).
//! - **One bit a pixel for dithered output**: a grey PNG of depth 1, in
//!   which 0 is black. Power-modulated output is a grey PNG of depth 8, 0
//!   for full power and 255 for none.
//! - **The resolution is written into the file**, as the PNG format records
//!   it: whole pixels per metre, the same across and down. The pitch must
//!   therefore be a whole number of pixels per metre, which every interval
//!   Emberline offers is (125 lines per cm is 12 500). Any other pitch is
//!   refused rather than rounded, because a rounded resolution is a file
//!   that claims a size it does not have.
//! - Nothing about colour is written: the values are instructions to a
//!   laser, and an importer that tried to colour-manage them would change
//!   them.
//!
//! [`read_burn`] reads such a file back, pitch included, so that the preview
//! can be made from the actual output file (brief section 4.5).
//!
//! # Plain pictures
//!
//! [`write_picture`] writes any [`Picture`] as an ordinary PNG, marked as
//! sRGB: previews, and anything else meant to be looked at.
//!
//! [`inspect`] reads any PNG whole and says what it is: its size in pixels,
//! its layout, and the resolution it records.

use std::io::Cursor;
use std::path::Path as FilePath;

use serde::Serialize;

use ember_core::error::{Error, Result};
use ember_core::geometry::{PixelSize, Size};
use ember_core::raster::{BurnPixels, BurnRaster, Picture, Raster};
use ember_core::units::LineInterval;

/// The most memory a PNG may take once it is read back: one gibibyte, the
/// same limit `ember-import` applies. A raster for the whole bed at the
/// finest interval is a seventh of that.
const MAX_DECODED_BYTES: u64 = 1 << 30;

/// The most that the compression in a PNG can shrink data, as a ratio: the
/// format's limit is 1032 to 1.
const MAX_COMPRESSION: u64 = 1032;

/// What the file is called in an error.
const WHAT: &str = "PNG";

fn refuse(detail: impl std::fmt::Display) -> Error {
    Error::format(WHAT, detail)
}

fn encoding(error: png::EncodingError) -> Error {
    Error::other("writing a PNG file", error)
}

/// The whole number of pixels per metre that `pitch` is, or a refusal if it
/// is not a whole number of them.
fn pixels_per_metre(pitch: LineInterval) -> Result<u32> {
    let exact = pitch.pixels_per_metre();
    let whole = exact.round();
    // The same latitude `LineInterval` gives an offered interval: enough for
    // the last bits of arithmetic, far too little to move a pixel.
    let is_whole = (exact - whole).abs() <= whole * 1e-9;
    if is_whole && (1.0..=f64::from(u32::MAX)).contains(&whole) {
        // A whole number within the range of `u32`: the cast is exact.
        Ok(whole as u32)
    } else {
        Err(Error::invalid(
            "burn raster",
            "pitch",
            format!(
                "{pitch} is {exact} pixels per metre, and a PNG records a whole number of them; \
                 every whole number of lines per cm, which is what {} offers, is one",
                ember_core::APP_NAME
            ),
        ))
    }
}

/// Encodes one image. `filter` is how rows are prepared for compression.
fn encode(info: png::Info<'_>, data: &[u8], filter: png::Filter) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::with_info(&mut out, info).map_err(encoding)?;
    // Named, so that a change of the crate's default cannot change a file
    // that a golden test holds.
    encoder.set_compression(png::Compression::Balanced);
    encoder.set_filter(filter);
    let mut writer = encoder.write_header().map_err(encoding)?;
    writer.write_image_data(data).map_err(encoding)?;
    writer.finish().map_err(encoding)?;
    Ok(out)
}

/// Writes a burn raster as the PNG file that goes to xTool Studio: see the
/// [module documentation](self) for what the file holds.
///
/// Fails if the raster's pitch is not a whole number of pixels per metre.
pub fn write_burn(raster: &BurnRaster) -> Result<Vec<u8>> {
    let size = raster.size();
    let per_metre = pixels_per_metre(raster.pitch)?;
    let mut info = png::Info::with_size(size.width, size.height);
    info.color_type = png::ColorType::Grayscale;
    info.pixel_dims = Some(png::PixelDimensions {
        xppu: per_metre,
        yppu: per_metre,
        unit: png::Unit::Meter,
    });
    match &raster.pixels {
        BurnPixels::Dithered(image) => {
            info.bit_depth = png::BitDepth::One;
            // Eight pixels to a byte, the leftmost in the highest bit; a row
            // that is not a whole number of bytes is padded with zeros. A
            // set bit is white, so a pixel is set where the laser is off.
            let row_bytes = (size.width as usize).div_ceil(8);
            let mut data = vec![0u8; row_bytes * size.height as usize];
            for (row, packed) in image.rows().zip(data.chunks_exact_mut(row_bytes)) {
                for (x, &laser_on) in row.iter().enumerate() {
                    if !laser_on {
                        packed[x / 8] |= 0x80 >> (x % 8);
                    }
                }
            }
            // Filtering is for bytes that hold one sample each; the format's
            // own advice for fewer than eight bits is to use none.
            encode(info, &data, png::Filter::NoFilter)
        }
        BurnPixels::Grayscale(image) => {
            info.bit_depth = png::BitDepth::Eight;
            let data: Vec<u8> = image
                .as_slice()
                .iter()
                .map(|&burn| u8::MAX - burn)
                .collect();
            encode(info, &data, png::Filter::Adaptive)
        }
    }
}

/// Writes `raster` as a PNG file at `path`; see [`write_burn`] and
/// [`crate::save`].
pub fn write_burn_file(path: impl AsRef<FilePath>, raster: &BurnRaster) -> Result<()> {
    crate::save(path, &write_burn(raster)?)
}

/// Writes any picture as an ordinary PNG, marked as sRGB: a preview, or
/// anything else meant to be looked at. The file has the picture's own
/// layout and depth.
pub fn write_picture(picture: &Picture) -> Result<Vec<u8>> {
    let size = picture.size();
    let mut info = png::Info::with_size(size.width, size.height);
    info.srgb = Some(png::SrgbRenderingIntent::Perceptual);
    let (color, depth) = match picture {
        Picture::Gray8(_) => (png::ColorType::Grayscale, png::BitDepth::Eight),
        Picture::GrayAlpha8(_) => (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight),
        Picture::Rgb8(_) => (png::ColorType::Rgb, png::BitDepth::Eight),
        Picture::Rgba8(_) => (png::ColorType::Rgba, png::BitDepth::Eight),
        Picture::Gray16(_) => (png::ColorType::Grayscale, png::BitDepth::Sixteen),
        Picture::GrayAlpha16(_) => (png::ColorType::GrayscaleAlpha, png::BitDepth::Sixteen),
        Picture::Rgb16(_) => (png::ColorType::Rgb, png::BitDepth::Sixteen),
        Picture::Rgba16(_) => (png::ColorType::Rgba, png::BitDepth::Sixteen),
    };
    info.color_type = color;
    info.bit_depth = depth;
    // A PNG stores sixteen bits with the more significant byte first.
    let wide = |samples: &mut dyn Iterator<Item = u16>| -> Vec<u8> {
        samples.flat_map(u16::to_be_bytes).collect()
    };
    let data: Vec<u8> = match picture {
        Picture::Gray8(image) => image.as_slice().to_vec(),
        Picture::GrayAlpha8(image) => image.as_slice().iter().flatten().copied().collect(),
        Picture::Rgb8(image) => image.as_slice().iter().flatten().copied().collect(),
        Picture::Rgba8(image) => image.as_slice().iter().flatten().copied().collect(),
        Picture::Gray16(image) => wide(&mut image.as_slice().iter().copied()),
        Picture::GrayAlpha16(image) => wide(&mut image.as_slice().iter().flatten().copied()),
        Picture::Rgb16(image) => wide(&mut image.as_slice().iter().flatten().copied()),
        Picture::Rgba16(image) => wide(&mut image.as_slice().iter().flatten().copied()),
    };
    encode(info, &data, png::Filter::Adaptive)
}

/// Writes `picture` as a PNG file at `path`; see [`write_picture`] and
/// [`crate::save`].
pub fn write_picture_file(path: impl AsRef<FilePath>, picture: &Picture) -> Result<()> {
    crate::save(path, &write_picture(picture)?)
}

/// What a PNG file is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PngInfo {
    /// Its size in pixels.
    pub size_px: PixelSize,
    /// How its pixels are laid out: `grey`, `grey with alpha`, `RGB`,
    /// `RGB with alpha` or `palette`.
    pub layout: &'static str,
    /// Bits per sample: 1, 2, 4, 8 or 16.
    pub bit_depth: u8,
    /// The resolution it records, in pixels per metre across and down, if
    /// it records one in metres.
    pub pixels_per_metre: Option<[u32; 2]>,
    /// The physical size that resolution gives it.
    pub size_mm: Option<Size>,
}

/// A PNG decoded as it is stored: no palette expanded, no bits widened.
struct Decoded {
    info: PngInfo,
    color: png::ColorType,
    depth: png::BitDepth,
    /// Bytes in one row of `data`.
    row_bytes: usize,
    /// Whether the file has a transparency chunk.
    has_transparency: bool,
    data: Vec<u8>,
}

fn decode(bytes: &[u8]) -> Result<Decoded> {
    let failed = |error: png::DecodingError| {
        refuse(format!("it is not a PNG file that can be read ({error})"))
    };
    let limits = png::Limits {
        bytes: usize::try_from(MAX_DECODED_BYTES).unwrap_or(usize::MAX),
    };
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits);
    decoder.set_transformations(png::Transformations::IDENTITY);
    decoder.set_ignore_text_chunk(true);
    let mut reader = decoder.read_info().map_err(failed)?;

    // The limit is on pixels as well as on bytes: a 1-bit picture is read
    // back as a byte a pixel, eight times what it takes packed.
    let too_large = |info: &png::Info| {
        refuse(format!(
            "it is {} x {} pixels, more than is read back",
            info.width, info.height
        ))
    };
    if u64::from(reader.info().width) * u64::from(reader.info().height) > MAX_DECODED_BYTES {
        return Err(too_large(reader.info()));
    }
    let size = reader
        .output_buffer_size()
        .filter(|&size| size as u64 <= MAX_DECODED_BYTES)
        .ok_or_else(|| too_large(reader.info()))?;
    // Compression cannot shrink data to less than about a thousandth of its
    // size, so a file much shorter than that for the picture it claims is
    // cut short or made up. Refused before memory is taken for it.
    if size as u64 > (bytes.len() as u64).saturating_mul(MAX_COMPRESSION) {
        return Err(refuse(
            "it is far too short for the size of picture it says it holds",
        ));
    }
    let mut data = Vec::new();
    data.try_reserve_exact(size)
        .map_err(|_| refuse("there is not enough memory to read it"))?;
    data.resize(size, 0);
    let frame = reader.next_frame(&mut data).map_err(failed)?;
    data.truncate(frame.buffer_size());
    reader.finish().map_err(failed)?;

    let info = reader.info();
    let per_metre = info
        .pixel_dims
        .filter(|dims| dims.unit == png::Unit::Meter)
        .map(|dims| [dims.xppu, dims.yppu]);
    let size_mm = per_metre
        .filter(|[across, down]| *across > 0 && *down > 0)
        .map(|[across, down]| {
            Size::new(
                f64::from(frame.width) * 1000.0 / f64::from(across),
                f64::from(frame.height) * 1000.0 / f64::from(down),
            )
        });
    Ok(Decoded {
        info: PngInfo {
            size_px: PixelSize::new(frame.width, frame.height),
            layout: match frame.color_type {
                png::ColorType::Grayscale => "grey",
                png::ColorType::GrayscaleAlpha => "grey with alpha",
                png::ColorType::Rgb => "RGB",
                png::ColorType::Rgba => "RGB with alpha",
                png::ColorType::Indexed => "palette",
            },
            bit_depth: frame.bit_depth as u8,
            pixels_per_metre: per_metre,
            size_mm,
        },
        color: frame.color_type,
        depth: frame.bit_depth,
        row_bytes: frame.line_size,
        has_transparency: info.trns.is_some(),
        data,
    })
}

/// Reads any PNG file whole and says what it is: its size in pixels, its
/// layout and depth, and the resolution it records. This is the check of the
/// export contract of brief section 7 for a raster: "every PNG has the
/// stated pixel size and resolution".
pub fn inspect(bytes: &[u8]) -> Result<PngInfo> {
    Ok(decode(bytes)?.info)
}

/// Reads the PNG file at `path` and inspects it; see [`inspect`].
pub fn inspect_file(path: impl AsRef<FilePath>) -> Result<PngInfo> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).map_err(|error| Error::io(path, error))?;
    inspect(&bytes).map_err(|error| crate::name_the_file(error, path))
}

/// Reads a PNG that [`write_burn`] made back into a burn raster, with its
/// pitch: black pixels are where the laser is on.
///
/// Fails with [`Error::Format`] for a PNG that is not a burn raster: one
/// that is not grey at 1 or 8 bits, or that does not record a resolution in
/// pixels per metre, the same across and down.
pub fn read_burn(bytes: &[u8]) -> Result<BurnRaster> {
    let decoded = decode(bytes)?;
    let info = &decoded.info;
    let not_burn = |why: String| {
        refuse(format!(
            "it is not a raster for the laser as {} writes one: {why}",
            ember_core::APP_NAME
        ))
    };
    if decoded.color != png::ColorType::Grayscale
        || !matches!(decoded.depth, png::BitDepth::One | png::BitDepth::Eight)
    {
        return Err(not_burn(format!(
            "it is {}-bit {}, and a raster for the laser is 1-bit or 8-bit grey",
            info.bit_depth, info.layout
        )));
    }
    if decoded.has_transparency {
        return Err(not_burn(
            "it marks a value as transparent, which a raster for the laser never does".to_owned(),
        ));
    }
    let pitch = match info.pixels_per_metre {
        None => {
            return Err(not_burn(
                "it does not record its resolution, so its size is unknown".to_owned(),
            ));
        }
        Some([across, down]) if across != down || across == 0 => {
            return Err(not_burn(format!(
                "it records {across} pixels per metre across and {down} down, and a raster for \
                 the laser has square pixels"
            )));
        }
        Some([per_metre, _]) => LineInterval::from_mm(1000.0 / f64::from(per_metre))?,
    };

    let PixelSize { width, height } = info.size_px;
    let pixels = match decoded.depth {
        png::BitDepth::One => {
            let mut on = Vec::new();
            on.try_reserve_exact(width as usize * height as usize)
                .map_err(|_| refuse("there is not enough memory to read it"))?;
            for packed in decoded.data.chunks_exact(decoded.row_bytes) {
                // A set bit is white: laser off.
                on.extend((0..width as usize).map(|x| packed[x / 8] & (0x80 >> (x % 8)) == 0));
            }
            BurnPixels::Dithered(Raster::from_vec(width, height, on)?)
        }
        _ => {
            let mut burn = decoded.data;
            for value in &mut burn {
                *value = u8::MAX - *value;
            }
            BurnPixels::Grayscale(Raster::from_vec(width, height, burn)?)
        }
    };
    Ok(BurnRaster { pixels, pitch })
}

/// Reads the burn raster in the PNG file at `path`; see [`read_burn`].
pub fn read_burn_file(path: impl AsRef<FilePath>) -> Result<BurnRaster> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).map_err(|error| Error::io(path, error))?;
    read_burn(&bytes).map_err(|error| crate::name_the_file(error, path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::error::ErrorKind;
    use ember_core::raster::{BitImage, GrayImage};

    fn interval(lines_per_cm: u32) -> LineInterval {
        LineInterval::offered(lines_per_cm).unwrap()
    }

    /// A pattern with no symmetry, so that a flipped or shifted bit shows.
    fn pattern(width: u32, height: u32) -> BitImage {
        BitImage::from_fn(width, height, |x, y| (x * 7 + y * 13 + x * y) % 5 < 2).unwrap()
    }

    /// The file's pixels as the `png` crate decodes them, with nothing of
    /// this module's in between: `(colour type, depth, row bytes, data,
    /// pixel dimensions)`.
    fn independently(
        file: &[u8],
    ) -> (
        png::ColorType,
        png::BitDepth,
        usize,
        Vec<u8>,
        Option<png::PixelDimensions>,
    ) {
        let mut decoder = png::Decoder::new(Cursor::new(file));
        decoder.set_transformations(png::Transformations::IDENTITY);
        let mut reader = decoder.read_info().unwrap();
        let mut data = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut data).unwrap();
        data.truncate(frame.buffer_size());
        (
            frame.color_type,
            frame.bit_depth,
            frame.line_size,
            data,
            reader.info().pixel_dims,
        )
    }

    #[test]
    fn a_dithered_raster_is_one_bit_with_black_for_laser_on() {
        // Laser on at the first and last of ten pixels.
        let mut image = BitImage::new(10, 2, false).unwrap();
        image[(0, 0)] = true;
        image[(9, 0)] = true;
        image[(3, 1)] = true;
        let file = write_burn(&BurnRaster::dithered(image, interval(125))).unwrap();
        let (color, depth, row_bytes, data, dims) = independently(&file);
        assert_eq!(color, png::ColorType::Grayscale);
        assert_eq!(depth, png::BitDepth::One);
        assert_eq!(row_bytes, 2);
        // A set bit is white. Row 0: pixels 0 and 9 black. Row 1: pixel 3
        // black. The six bits past the tenth pixel are padding.
        assert_eq!(data, [0b0111_1111, 0b1000_0000, 0b1110_1111, 0b1100_0000]);
        let dims = dims.expect("the resolution is recorded");
        assert_eq!((dims.xppu, dims.yppu), (12_500, 12_500));
        assert_eq!(dims.unit, png::Unit::Meter);
    }

    #[test]
    fn a_power_raster_is_eight_bits_with_black_for_full_power() {
        let image = GrayImage::from_vec(3, 1, vec![0, 64, 255]).unwrap();
        let file = write_burn(&BurnRaster::grayscale(image, interval(100))).unwrap();
        let (color, depth, _, data, dims) = independently(&file);
        assert_eq!(color, png::ColorType::Grayscale);
        assert_eq!(depth, png::BitDepth::Eight);
        // No burn is white, full burn is black.
        assert_eq!(data, [255, 191, 0]);
        assert_eq!(dims.unwrap().xppu, 10_000);
    }

    #[test]
    fn a_burn_raster_reads_back_as_itself_at_every_width() {
        // Widths on both sides of every byte boundary, and one row or many.
        for width in [1, 2, 7, 8, 9, 15, 16, 17, 31, 33, 100] {
            for height in [1, 3, 20] {
                let dithered = BurnRaster::dithered(pattern(width, height), interval(125));
                let back = read_burn(&write_burn(&dithered).unwrap()).unwrap();
                assert_eq!(back, dithered, "{width} x {height}");
                assert_eq!(back.size(), PixelSize::new(width, height));

                let power = GrayImage::from_fn(width, height, |x, y| (x * 31 + y * 17) as u8);
                let grayscale = BurnRaster::grayscale(power.unwrap(), interval(250));
                let back = read_burn(&write_burn(&grayscale).unwrap()).unwrap();
                assert_eq!(back, grayscale, "{width} x {height}");
            }
        }
    }

    /// The resolution written into the file is exact for every interval
    /// Emberline offers, and comes back as the very same pitch.
    #[test]
    fn every_offered_interval_is_recorded_exactly() {
        for (pitch, lines) in LineInterval::all_offered().zip(10u32..) {
            let raster = BurnRaster::dithered(BitImage::new(3, 2, true).unwrap(), pitch);
            let file = write_burn(&raster).unwrap();
            let info = inspect(&file).unwrap();
            assert_eq!(info.pixels_per_metre, Some([lines * 100; 2]), "{lines}");
            let back = read_burn(&file).unwrap();
            assert_eq!(back.pitch, pitch, "{lines} lines per cm");
            assert_eq!(back.pitch.offered_lines_per_cm(), Some(lines));
        }
    }

    #[test]
    fn a_pitch_that_is_not_whole_pixels_per_metre_is_refused() {
        // 0.06 mm, the blue module's shorter spot axis: 16 666.67 a metre.
        let raster = BurnRaster::dithered(
            BitImage::new(3, 2, true).unwrap(),
            LineInterval::from_mm(0.06).unwrap(),
        );
        let error = write_burn(&raster).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        assert_eq!(error.problems()[0].field, "pitch");
        assert!(
            error
                .to_string()
                .contains("16666.666666666668 pixels per metre, and a PNG records a whole number"),
            "{error}"
        );
        // A pitch that is whole pixels per metre without being an offered
        // interval is still a file that states its size exactly.
        let quarter = BurnRaster::dithered(
            BitImage::new(3, 2, true).unwrap(),
            LineInterval::from_mm(0.25).unwrap(),
        );
        assert_eq!(
            inspect(&write_burn(&quarter).unwrap())
                .unwrap()
                .pixels_per_metre,
            Some([4_000, 4_000])
        );
        // A pitch of more than a metre is no pixel per metre at all.
        let huge = BurnRaster::dithered(
            BitImage::new(1, 1, true).unwrap(),
            LineInterval::from_mm(3_000.0).unwrap(),
        );
        assert!(write_burn(&huge).is_err());
    }

    /// The export contract of brief section 7: "every PNG has the stated
    /// pixel size and resolution".
    #[test]
    fn the_file_has_the_stated_pixel_size_and_resolution() {
        // A 100 x 62.5 mm design at 125 lines per cm: 1250 x 781 pixels.
        let pitch = interval(125);
        let grid = pitch.grid_size(Size::new(100.0, 62.5)).unwrap();
        let raster = BurnRaster::dithered(pattern(grid.width, grid.height), pitch);
        let info = inspect(&write_burn(&raster).unwrap()).unwrap();
        assert_eq!(info.size_px, PixelSize::new(1250, 781));
        assert_eq!(info.layout, "grey");
        assert_eq!(info.bit_depth, 1);
        assert_eq!(info.pixels_per_metre, Some([12_500, 12_500]));
        // The size the file claims is the size the raster engraves at.
        let claimed = info.size_mm.unwrap();
        let engraved = raster.physical_size();
        assert!((claimed.width.get() - engraved.width.get()).abs() < 1e-9);
        assert!((claimed.height.get() - engraved.height.get()).abs() < 1e-9);
        assert_eq!(
            serde_json::to_value(&info).unwrap(),
            serde_json::json!({
                "size_px": { "width": 1250, "height": 781 },
                "layout": "grey",
                "bit_depth": 1,
                "pixels_per_metre": [12_500, 12_500],
                "size_mm": { "width": 100.0, "height": 62.48 }
            })
        );
    }

    #[test]
    fn writing_is_repeatable_and_says_nothing_of_colour() {
        let raster = BurnRaster::dithered(pattern(64, 40), interval(125));
        let file = write_burn(&raster).unwrap();
        assert_eq!(file, write_burn(&raster).unwrap());
        // No chunk that could make an importer adjust the values.
        for chunk in [b"sRGB", b"gAMA", b"cHRM", b"iCCP", b"cICP"] {
            assert!(
                !file.windows(4).any(|window| window == chunk),
                "the burn raster has a {} chunk",
                String::from_utf8_lossy(chunk)
            );
        }
        assert!(file.windows(4).any(|window| window == b"pHYs"));
    }

    #[test]
    fn a_picture_of_every_layout_is_written_as_itself() {
        let pictures = [
            Picture::Gray8(Raster::from_vec(2, 1, vec![0, 200]).unwrap()),
            Picture::GrayAlpha8(Raster::from_vec(2, 1, vec![[1, 2], [3, 4]]).unwrap()),
            Picture::Rgb8(Raster::from_vec(2, 1, vec![[1, 2, 3], [4, 5, 6]]).unwrap()),
            Picture::Rgba8(Raster::from_vec(2, 1, vec![[1, 2, 3, 4], [5, 6, 7, 8]]).unwrap()),
            Picture::Gray16(Raster::from_vec(2, 1, vec![0x0102, 0xFFFE]).unwrap()),
            Picture::GrayAlpha16(Raster::from_vec(2, 1, vec![[0x0102, 3], [4, 0x0506]]).unwrap()),
            Picture::Rgb16(Raster::from_vec(1, 2, vec![[0x0102, 3, 4], [5, 6, 0x0708]]).unwrap()),
            Picture::Rgba16(
                Raster::from_vec(1, 2, vec![[0x0102, 3, 4, 5], [6, 7, 8, 0x090A]]).unwrap(),
            ),
        ];
        let expected: [(&str, u8, Vec<u8>); 8] = [
            ("grey", 8, vec![0, 200]),
            ("grey with alpha", 8, vec![1, 2, 3, 4]),
            ("RGB", 8, vec![1, 2, 3, 4, 5, 6]),
            ("RGB with alpha", 8, vec![1, 2, 3, 4, 5, 6, 7, 8]),
            ("grey", 16, vec![1, 2, 0xFF, 0xFE]),
            ("grey with alpha", 16, vec![1, 2, 0, 3, 0, 4, 5, 6]),
            ("RGB", 16, vec![1, 2, 0, 3, 0, 4, 0, 5, 0, 6, 7, 8]),
            (
                "RGB with alpha",
                16,
                vec![1, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 7, 0, 8, 9, 10],
            ),
        ];
        for (picture, (layout, depth, data)) in pictures.iter().zip(expected) {
            let file = write_picture(picture).unwrap();
            let info = inspect(&file).unwrap();
            assert_eq!(info.size_px, picture.size(), "{}", picture.label());
            assert_eq!(info.layout, layout, "{}", picture.label());
            assert_eq!(info.bit_depth, depth, "{}", picture.label());
            assert_eq!(info.pixels_per_metre, None);
            assert_eq!(info.size_mm, None);
            assert_eq!(independently(&file).3, data, "{}", picture.label());
            // It says it is sRGB, which is what its values are.
            assert!(file.windows(4).any(|window| window == b"sRGB"));
        }
    }

    /// A few bytes that claim to be an enormous picture are refused before
    /// memory is taken for them.
    #[test]
    fn a_file_far_too_short_for_what_it_claims_is_refused() {
        let raster = BurnRaster::grayscale(
            Raster::new(4, 4, 0u8).unwrap(),
            LineInterval::offered(125).unwrap(),
        );
        let mut file = write_burn(&raster).unwrap();
        // The header: 8 bytes of signature, 8 of chunk length and name,
        // then the width and height, with a checksum after 13 bytes.
        file[16..20].copy_from_slice(&30_000u32.to_be_bytes());
        file[20..24].copy_from_slice(&30_000u32.to_be_bytes());
        let mut crc = Crc::new();
        crc.update(&file[12..29]);
        file[29..33].copy_from_slice(&crc.finish().to_be_bytes());
        let (peak_free, error) = (std::time::Instant::now(), inspect(&file).unwrap_err());
        assert!(peak_free.elapsed() < std::time::Duration::from_secs(1));
        assert_eq!(error.kind(), ErrorKind::Format);
        assert!(error.to_string().contains("far too short"), "{error}");
        // And one larger than is read at all, by its pixels.
        file[16..20].copy_from_slice(&100_000u32.to_be_bytes());
        file[20..24].copy_from_slice(&100_000u32.to_be_bytes());
        let mut crc = Crc::new();
        crc.update(&file[12..29]);
        file[29..33].copy_from_slice(&crc.finish().to_be_bytes());
        assert!(
            inspect(&file)
                .unwrap_err()
                .to_string()
                .contains("more than is read back")
        );
    }

    /// The checksum PNG uses, to edit a header in a test.
    struct Crc(u32);

    impl Crc {
        fn new() -> Self {
            Self(u32::MAX)
        }

        fn update(&mut self, bytes: &[u8]) {
            for &byte in bytes {
                self.0 ^= u32::from(byte);
                for _ in 0..8 {
                    self.0 = if self.0 & 1 == 1 {
                        (self.0 >> 1) ^ 0xEDB8_8320
                    } else {
                        self.0 >> 1
                    };
                }
            }
        }

        fn finish(&self) -> u32 {
            !self.0
        }
    }

    #[test]
    fn a_png_that_is_not_a_burn_raster_is_refused_as_one() {
        let refusal = |file: &[u8]| {
            let error = read_burn(file).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Format, "{error}");
            error.to_string()
        };
        // A preview: colour, and no resolution.
        let preview = write_picture(&Picture::Rgb8(Raster::new(2, 2, [1, 2, 3]).unwrap())).unwrap();
        assert_eq!(
            refusal(&preview),
            "cannot read PNG: it is not a raster for the laser as Emberline writes one: it is \
             8-bit RGB, and a raster for the laser is 1-bit or 8-bit grey"
        );
        // Grey, but with no resolution.
        let grey = write_picture(&Picture::Gray8(Raster::new(2, 2, 9).unwrap())).unwrap();
        assert!(refusal(&grey).contains("does not record its resolution"));
        // Grey at sixteen bits.
        let deep = write_picture(&Picture::Gray16(Raster::new(2, 2, 9).unwrap())).unwrap();
        assert!(refusal(&deep).contains("it is 16-bit grey"));
        // Pixels that are not square.
        let mut info = png::Info::with_size(1, 1);
        info.color_type = png::ColorType::Grayscale;
        info.bit_depth = png::BitDepth::Eight;
        info.pixel_dims = Some(png::PixelDimensions {
            xppu: 12_500,
            yppu: 10_000,
            unit: png::Unit::Meter,
        });
        let oblong = encode(info, &[0], png::Filter::NoFilter).unwrap();
        assert!(refusal(&oblong).contains("12500 pixels per metre across and 10000 down"));
        // A resolution in no stated unit is not one in metres.
        let mut info = png::Info::with_size(1, 1);
        info.color_type = png::ColorType::Grayscale;
        info.bit_depth = png::BitDepth::Eight;
        info.pixel_dims = Some(png::PixelDimensions {
            xppu: 1,
            yppu: 1,
            unit: png::Unit::Unspecified,
        });
        let unitless = encode(info, &[0], png::Filter::NoFilter).unwrap();
        assert!(refusal(&unitless).contains("does not record its resolution"));
        assert_eq!(inspect(&unitless).unwrap().pixels_per_metre, None);
    }

    #[test]
    fn a_file_that_is_not_a_whole_png_is_refused() {
        let file = write_burn(&BurnRaster::dithered(pattern(40, 30), interval(125))).unwrap();
        for bytes in [&b"not a png"[..], &file[..file.len() / 2], &file[..20], b""] {
            for result in [inspect(bytes).map(|_| ()), read_burn(bytes).map(|_| ())] {
                let error = result.unwrap_err();
                assert_eq!(error.kind(), ErrorKind::Format, "{error}");
                assert!(
                    error
                        .to_string()
                        .starts_with("cannot read PNG: it is not a PNG file that can be read ("),
                    "{error}"
                );
            }
        }
    }
}
