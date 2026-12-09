//! Reading and writing the fixture images as PNG files.
//!
//! This is the fixtures' own plumbing, kept deliberately narrow: 8-bit grey
//! and 8-bit RGB, nothing else. The files Emberline hands to the laser are
//! written by `ember-export`.

use std::io::Cursor;
use std::path::Path;

use ember_core::error::{Error, Result};
use ember_core::geometry::PixelSize;
use ember_core::raster::{GrayImage, RgbImage};

/// The pixels of a fixture image, in one of the two forms fixtures come in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pixels {
    /// 8-bit grey, 0 black to 255 white.
    Gray(GrayImage),
    /// 8-bit red, green and blue.
    Rgb(RgbImage),
}

impl Pixels {
    /// The dimensions in pixels.
    pub fn size(&self) -> PixelSize {
        match self {
            Pixels::Gray(image) => image.size(),
            Pixels::Rgb(image) => image.size(),
        }
    }

    /// A short name for the pixel format: `gray8` or `rgb8`.
    pub fn format(&self) -> &'static str {
        match self {
            Pixels::Gray(_) => "gray8",
            Pixels::Rgb(_) => "rgb8",
        }
    }

    /// The samples as bytes, row by row: one byte a pixel for grey, three for
    /// RGB.
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            Pixels::Gray(image) => image.as_slice().to_vec(),
            Pixels::Rgb(image) => image.as_slice().iter().flatten().copied().collect(),
        }
    }

    /// The grey image, if this is one.
    pub fn as_gray(&self) -> Option<&GrayImage> {
        match self {
            Pixels::Gray(image) => Some(image),
            Pixels::Rgb(_) => None,
        }
    }

    /// The RGB image, if this is one.
    pub fn as_rgb(&self) -> Option<&RgbImage> {
        match self {
            Pixels::Gray(_) => None,
            Pixels::Rgb(image) => Some(image),
        }
    }
}

impl From<GrayImage> for Pixels {
    fn from(image: GrayImage) -> Self {
        Pixels::Gray(image)
    }
}

impl From<RgbImage> for Pixels {
    fn from(image: RgbImage) -> Self {
        Pixels::Rgb(image)
    }
}

/// Encodes `pixels` as a PNG file in memory.
pub fn encode(pixels: &Pixels) -> Result<Vec<u8>> {
    let failed = |error: png::EncodingError| Error::other("encoding a PNG image", error);
    let size = pixels.size();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, size.width, size.height);
    encoder.set_color(match pixels {
        Pixels::Gray(_) => png::ColorType::Grayscale,
        Pixels::Rgb(_) => png::ColorType::Rgb,
    });
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(&pixels.bytes()).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(bytes)
}

/// Decodes a PNG file held in memory. Only 8-bit grey and 8-bit RGB images
/// are accepted, because those are the only kinds a fixture can be.
pub fn decode(bytes: &[u8]) -> Result<Pixels> {
    const WHAT: &str = "PNG image";
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .map_err(|e| Error::format(WHAT, e))?;
    let buffer_size = reader
        .output_buffer_size()
        .ok_or_else(|| Error::format(WHAT, "the image is too large to hold in memory"))?;
    let mut buffer = vec![0; buffer_size];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|e| Error::format(WHAT, e))?;
    buffer.truncate(info.buffer_size());

    match (info.color_type, info.bit_depth) {
        (png::ColorType::Grayscale, png::BitDepth::Eight) => Ok(Pixels::Gray(GrayImage::from_vec(
            info.width,
            info.height,
            buffer,
        )?)),
        (png::ColorType::Rgb, png::BitDepth::Eight) => {
            // Three bytes a pixel; `from_vec` rejects a buffer that is not
            // a whole number of pixels of the stated size.
            let (pixels, _) = buffer.as_chunks::<3>();
            Ok(Pixels::Rgb(RgbImage::from_vec(
                info.width,
                info.height,
                pixels.to_vec(),
            )?))
        }
        (color, depth) => Err(Error::format(
            WHAT,
            format!(
                "{color:?} at {depth:?} bits is not a fixture format; expected 8-bit grey or RGB"
            ),
        )),
    }
}

/// Writes `pixels` to a PNG file at `path`, creating its folder if needed.
pub fn write(path: impl AsRef<Path>, pixels: &Pixels) -> Result<()> {
    let path = path.as_ref();
    let bytes = encode(pixels)?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| Error::io(folder, error))?;
    }
    std::fs::write(path, bytes).map_err(|error| Error::io(path, error))
}

/// Reads the PNG file at `path`.
pub fn read(path: impl AsRef<Path>) -> Result<Pixels> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).map_err(|error| Error::io(path, error))?;
    decode(&bytes).map_err(|error| match error {
        Error::Format { what, detail } => Error::Format {
            what,
            detail: format!("{}: {detail}", path.display()),
        },
        other => other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::error::ErrorKind;

    fn gray() -> Pixels {
        Pixels::Gray(GrayImage::from_fn(7, 5, |x, y| (x * 37 + y * 11) as u8).unwrap())
    }

    fn rgb() -> Pixels {
        Pixels::Rgb(
            RgbImage::from_fn(6, 4, |x, y| [(x * 40) as u8, (y * 60) as u8, (x + y) as u8])
                .unwrap(),
        )
    }

    #[test]
    fn grey_and_rgb_round_trip() {
        for pixels in [gray(), rgb()] {
            let bytes = encode(&pixels).unwrap();
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
            assert_eq!(decode(&bytes).unwrap(), pixels);
        }
    }

    #[test]
    fn encoding_is_repeatable() {
        assert_eq!(encode(&gray()).unwrap(), encode(&gray()).unwrap());
    }

    #[test]
    fn describes_itself() {
        assert_eq!(gray().format(), "gray8");
        assert_eq!(rgb().format(), "rgb8");
        assert_eq!(gray().size(), PixelSize::new(7, 5));
        assert_eq!(gray().bytes().len(), 35);
        assert_eq!(rgb().bytes().len(), 72);
        assert_eq!(&rgb().bytes()[3..6], &[40, 0, 1]);
        assert!(gray().as_gray().is_some() && gray().as_rgb().is_none());
        assert!(rgb().as_rgb().is_some() && rgb().as_gray().is_none());
    }

    #[test]
    fn rejects_what_is_not_a_fixture() {
        let error = decode(b"not a png").unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Format);

        // A valid PNG in a format fixtures never use: 16-bit grey.
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Sixteen);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[0, 0]).unwrap();
        writer.finish().unwrap();
        let error = decode(&bytes).unwrap_err();
        assert!(
            error.to_string().contains("not a fixture format"),
            "{error}"
        );
    }

    #[test]
    fn files_round_trip_and_errors_name_the_path() {
        let folder =
            std::env::temp_dir().join(format!("ember-fixtures-png-{}", std::process::id()));
        let path = folder.join("nested").join("image.png");
        write(&path, &rgb()).unwrap();
        let back = read(&path);
        let bad = folder.join("bad.png");
        std::fs::write(&bad, b"nope").unwrap();
        let bad_result = read(&bad);
        let missing = read(folder.join("missing.png"));
        std::fs::remove_dir_all(&folder).unwrap();

        assert_eq!(back.unwrap(), rgb());
        let error = bad_result.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Format);
        assert!(error.to_string().contains("bad.png"), "{error}");
        let error = missing.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Io);
        assert!(error.to_string().contains("missing.png"), "{error}");
    }
}
