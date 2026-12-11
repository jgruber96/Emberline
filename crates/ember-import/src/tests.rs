//! The reader end to end: files are made here, read back, and compared with
//! what they were made from.
//!
//! PNG files come from the `png` crate's encoder and, where a test needs
//! what that encoder cannot write (interlacing, a `cICP` chunk, damage),
//! from the few lines of PNG written out below. JPEG and HEIC files come
//! from the fixtures' own encoders.

use ember_core::error::ErrorKind;
use ember_core::geometry::PixelSize;
use ember_core::raster::{GrayImage, Picture, Raster, RgbImage};
use ember_fixtures::heic::{self as heic_fixture, Axis, Colour, Transform};
use ember_fixtures::jpeg::{self as jpeg_fixture, Options, Subsampling};
use ember_fixtures::png_io::Pixels;
use ember_fixtures::ramps;

use crate::color::testing::{self as icc, TestCurve};
use crate::exif::testing as tiff;
use crate::orient::upright;
use crate::{
    ColorProfile, Image, ImageFormat, MAX_DECODED_BYTES, Orientation, check_size, decode,
    format_of, read,
};

// ---------------------------------------------------------------- helpers

/// A PNG file of `data` as the `png` crate writes it, after `prepare` has
/// set whatever else the test wants in the header.
fn png_file(
    width: u32,
    height: u32,
    color: png::ColorType,
    depth: png::BitDepth,
    data: &[u8],
    prepare: impl FnOnce(&mut png::Info<'static>),
) -> Vec<u8> {
    let mut info = png::Info::with_size(width, height);
    info.color_type = color;
    info.bit_depth = depth;
    prepare(&mut info);
    let mut bytes = Vec::new();
    let mut writer = png::Encoder::with_info(&mut bytes, info)
        .unwrap()
        .write_header()
        .unwrap();
    writer.write_image_data(data).unwrap();
    writer.finish().unwrap();
    bytes
}

/// The checksum every PNG chunk ends with (CRC-32, as in the PNG
/// specification's sample code, without its table).
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// One PNG chunk: length, type, data, checksum.
fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
    out
}

/// `file` with `extra` put in directly after its header chunk, which is
/// where a chunk about colour belongs.
fn with_chunk_after_header(file: &[u8], extra: &[u8]) -> Vec<u8> {
    // Eight bytes of signature, then the header chunk: 4 + 4 + 13 + 4.
    let (start, rest) = file.split_at(8 + 25);
    [start, extra, rest].concat()
}

/// `data` in the zlib format without compression: the stored blocks of
/// DEFLATE, which need nothing but a length and a checksum.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut blocks = data.chunks(65_535).peekable();
    while let Some(block) = blocks.next() {
        out.push(u8::from(blocks.peek().is_none()));
        out.extend_from_slice(&(block.len() as u16).to_le_bytes());
        out.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        out.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

/// An 8-bit grey PNG stored interlaced, by the seven passes of the PNG
/// specification's Adam7 scheme.
fn interlaced_png(image: &GrayImage) -> Vec<u8> {
    let (width, height) = (image.width(), image.height());
    // Each pass: the first column and row it takes, and its steps.
    const PASSES: [(u32, u32, u32, u32); 7] = [
        (0, 0, 8, 8),
        (4, 0, 8, 8),
        (0, 4, 4, 8),
        (2, 0, 4, 4),
        (0, 2, 2, 4),
        (1, 0, 2, 2),
        (0, 1, 1, 2),
    ];
    let mut rows = Vec::new();
    for (first_x, first_y, step_x, step_y) in PASSES {
        if first_x >= width {
            continue;
        }
        for y in (first_y..height).step_by(step_y as usize) {
            rows.push(0); // no filter
            for x in (first_x..width).step_by(step_x as usize) {
                rows.push(image[(x, y)]);
            }
        }
    }
    let mut header = Vec::new();
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 0, 0, 0, 1]); // 8-bit grey, interlaced
    let mut file = crate::png::SIGNATURE.to_vec();
    file.extend(chunk(b"IHDR", &header));
    file.extend(chunk(b"IDAT", &zlib_stored(&rows)));
    file.extend(chunk(b"IEND", &[]));
    file
}

/// A small photograph-like grey picture.
fn photo(width: u32, height: u32) -> GrayImage {
    ramps::synthetic_photo(width, height, 11).unwrap()
}

/// The same scene in colour: the photo with a warm and a cool cast that
/// change slowly across it, as the colour of a real photo does.
fn color_photo(width: u32, height: u32) -> RgbImage {
    let grey = photo(width, height);
    RgbImage::from_fn(width, height, |x, y| {
        let value = i32::from(grey[(x, y)]);
        let warm = (x * 40 / width.max(1)) as i32;
        let cool = (y * 40 / height.max(1)) as i32;
        [
            (value + warm - 10).clamp(0, 255) as u8,
            value.clamp(0, 255) as u8,
            (value + cool - 20).clamp(0, 255) as u8,
        ]
    })
    .unwrap()
}

fn jpeg_file(pixels: &Pixels, options: &Options) -> Vec<u8> {
    jpeg_fixture::encode(pixels, options).unwrap()
}

/// The mean difference between two rows of samples.
fn mean_difference(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let total: u64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    total as f64 / a.len() as f64
}

fn rgb_bytes(image: &RgbImage) -> Vec<u8> {
    image.as_slice().iter().flatten().copied().collect()
}

/// The 64-bit FNV-1a hash: enough to pin a picture's bytes in a test.
fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hash = 0xCBF2_9CE4_8422_2325u64;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

fn refusal(bytes: &[u8]) -> String {
    let error = decode(bytes).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Format, "{error}");
    error.to_string()
}

fn other(name: &str) -> ColorProfile {
    ColorProfile::Other {
        name: name.to_owned(),
    }
}

// -------------------------------------------------------------------- PNG

#[test]
fn every_png_layout_comes_back_exactly() {
    let (width, height) = (5u32, 3u32);
    let count = (width * height) as usize;
    // Sample values that differ in every position and in both bytes.
    let sample8 = |index: usize| (index * 37 % 251) as u8;
    let sample16 = |index: usize| (index * 9_973 % 65_521) as u16;

    for (color, channels) in [
        (png::ColorType::Grayscale, 1usize),
        (png::ColorType::GrayscaleAlpha, 2),
        (png::ColorType::Rgb, 3),
        (png::ColorType::Rgba, 4),
    ] {
        // Eight bits.
        let data: Vec<u8> = (0..count * channels).map(sample8).collect();
        let file = png_file(width, height, color, png::BitDepth::Eight, &data, |_| {});
        let image = decode(&file).unwrap();
        assert_eq!(image.info.format, ImageFormat::Png);
        assert_eq!(image.info.orientation, Orientation::Upright);
        assert_eq!(image.info.color_profile, ColorProfile::None);
        assert_eq!(image.picture.size(), PixelSize::new(width, height));
        assert_eq!(image.picture.bit_depth(), 8);
        let back: Vec<u8> = match &image.picture {
            Picture::Gray8(raster) => raster.as_slice().to_vec(),
            Picture::GrayAlpha8(raster) => raster.as_slice().iter().flatten().copied().collect(),
            Picture::Rgb8(raster) => raster.as_slice().iter().flatten().copied().collect(),
            Picture::Rgba8(raster) => raster.as_slice().iter().flatten().copied().collect(),
            other => panic!("{color:?} at 8 bits came back as {}", other.label()),
        };
        assert_eq!(back, data, "{color:?} at 8 bits");
        assert_eq!(image.picture.has_alpha(), channels % 2 == 0, "{color:?}");
        assert_eq!(image.picture.is_color(), channels >= 3, "{color:?}");

        // Sixteen bits, which a PNG stores with the larger byte first.
        let samples: Vec<u16> = (0..count * channels).map(sample16).collect();
        let data: Vec<u8> = samples
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect();
        let file = png_file(width, height, color, png::BitDepth::Sixteen, &data, |_| {});
        let image = decode(&file).unwrap();
        assert_eq!(image.picture.bit_depth(), 16);
        let back: Vec<u16> = match &image.picture {
            Picture::Gray16(raster) => raster.as_slice().to_vec(),
            Picture::GrayAlpha16(raster) => raster.as_slice().iter().flatten().copied().collect(),
            Picture::Rgb16(raster) => raster.as_slice().iter().flatten().copied().collect(),
            Picture::Rgba16(raster) => raster.as_slice().iter().flatten().copied().collect(),
            other => panic!("{color:?} at 16 bits came back as {}", other.label()),
        };
        assert_eq!(back, samples, "{color:?} at 16 bits");
    }
}

#[test]
fn a_palette_becomes_rgb_and_its_transparency_becomes_alpha() {
    let palette = vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 10, 20, 30];
    let indices = [0u8, 1, 2, 3, 3, 2];
    let file = png_file(
        3,
        2,
        png::ColorType::Indexed,
        png::BitDepth::Eight,
        &indices,
        |info| info.palette = Some(palette.clone().into()),
    );
    let Picture::Rgb8(image) = decode(&file).unwrap().picture else {
        panic!("a palette without transparency is RGB");
    };
    assert_eq!(
        image.as_slice(),
        &[
            [255, 0, 0],
            [0, 255, 0],
            [0, 0, 255],
            [10, 20, 30],
            [10, 20, 30],
            [0, 0, 255]
        ]
    );

    // Entries 0 and 1 are given their own alpha; the rest stay opaque.
    let file = png_file(
        3,
        2,
        png::ColorType::Indexed,
        png::BitDepth::Eight,
        &indices,
        |info| {
            info.palette = Some(palette.clone().into());
            info.trns = Some(vec![0, 128].into());
        },
    );
    let Picture::Rgba8(image) = decode(&file).unwrap().picture else {
        panic!("a palette with transparency is RGBA");
    };
    assert_eq!(image[(0, 0)], [255, 0, 0, 0]);
    assert_eq!(image[(1, 0)], [0, 255, 0, 128]);
    assert_eq!(image[(2, 0)], [0, 0, 255, 255]);
    assert_eq!(image[(0, 1)], [10, 20, 30, 255]);

    // A palette of two entries is stored with one bit a pixel.
    let file = png_file(
        8,
        1,
        png::ColorType::Indexed,
        png::BitDepth::One,
        &[0b1010_0000],
        |info| info.palette = Some(vec![9, 9, 9, 200, 100, 50].into()),
    );
    let Picture::Rgb8(image) = decode(&file).unwrap().picture else {
        panic!("a palette is RGB");
    };
    assert_eq!(image[(0, 0)], [200, 100, 50]);
    assert_eq!(image[(1, 0)], [9, 9, 9]);
    assert_eq!(image[(2, 0)], [200, 100, 50]);
}

#[test]
fn grey_of_fewer_than_eight_bits_is_spread_over_eight() {
    // One bit: black and white.
    let file = png_file(
        8,
        1,
        png::ColorType::Grayscale,
        png::BitDepth::One,
        &[0b1100_1010],
        |_| {},
    );
    let Picture::Gray8(image) = decode(&file).unwrap().picture else {
        panic!("1-bit grey is 8-bit grey once read");
    };
    assert_eq!(image.as_slice(), &[255, 255, 0, 0, 255, 0, 255, 0]);

    // Two bits: four levels, a third of the way apart.
    let file = png_file(
        4,
        1,
        png::ColorType::Grayscale,
        png::BitDepth::Two,
        &[0b00_01_10_11],
        |_| {},
    );
    let Picture::Gray8(image) = decode(&file).unwrap().picture else {
        panic!("2-bit grey is 8-bit grey once read");
    };
    assert_eq!(image.as_slice(), &[0, 85, 170, 255]);

    // Four bits: sixteen levels, 17 apart.
    let file = png_file(
        4,
        1,
        png::ColorType::Grayscale,
        png::BitDepth::Four,
        &[0x0F, 0x7A],
        |_| {},
    );
    let Picture::Gray8(image) = decode(&file).unwrap().picture else {
        panic!("4-bit grey is 8-bit grey once read");
    };
    assert_eq!(image.as_slice(), &[0, 255, 119, 170]);
}

#[test]
fn a_single_transparent_colour_becomes_an_alpha_channel() {
    // Grey value 7 is declared transparent.
    let file = png_file(
        3,
        1,
        png::ColorType::Grayscale,
        png::BitDepth::Eight,
        &[7, 8, 7],
        |info| info.trns = Some(vec![0, 7].into()),
    );
    let Picture::GrayAlpha8(image) = decode(&file).unwrap().picture else {
        panic!("grey with a transparent value has alpha once read");
    };
    assert_eq!(image.as_slice(), &[[7, 0], [8, 255], [7, 0]]);

    // The colour (1, 2, 3) is declared transparent.
    let file = png_file(
        2,
        1,
        png::ColorType::Rgb,
        png::BitDepth::Eight,
        &[1, 2, 3, 3, 2, 1],
        |info| info.trns = Some(vec![0, 1, 0, 2, 0, 3].into()),
    );
    let Picture::Rgba8(image) = decode(&file).unwrap().picture else {
        panic!("colour with a transparent value has alpha once read");
    };
    assert_eq!(image.as_slice(), &[[1, 2, 3, 0], [3, 2, 1, 255]]);
}

#[test]
fn an_interlaced_png_is_read() {
    for (width, height) in [(1, 1), (3, 2), (9, 7), (33, 20)] {
        let image = photo(width, height);
        let Picture::Gray8(back) = decode(&interlaced_png(&image)).unwrap().picture else {
            panic!("8-bit grey");
        };
        assert_eq!(back, image, "{width} x {height}");
    }
}

#[test]
fn a_png_orientation_tag_is_applied() {
    // 3 x 2, numbered row by row.
    let stored = [1u8, 2, 3, 4, 5, 6];
    let tagged = |tag: u16| {
        let exif = tiff::photo(false, Some(tag), None, None);
        png_file(
            3,
            2,
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            &stored,
            |info| info.exif_metadata = Some(exif.into()),
        )
    };
    let image = decode(&tagged(6)).unwrap();
    assert_eq!(image.info.orientation, Orientation::QuarterTurnRight);
    let Picture::Gray8(turned) = image.picture else {
        panic!("8-bit grey");
    };
    assert_eq!(turned.size(), PixelSize::new(2, 3));
    assert_eq!(turned.as_slice(), &[4, 1, 5, 2, 6, 3]);

    let image = decode(&tagged(3)).unwrap();
    assert_eq!(image.info.orientation, Orientation::HalfTurn);
    let Picture::Gray8(turned) = image.picture else {
        panic!("8-bit grey");
    };
    assert_eq!(turned.as_slice(), &[6, 5, 4, 3, 2, 1]);

    // A tag that means nothing leaves the picture as stored.
    let image = decode(&tagged(42)).unwrap();
    assert_eq!(image.info.orientation, Orientation::Upright);
}

#[test]
fn an_orientation_tag_turns_every_layout() {
    // A 2 x 1 picture, turned a quarter turn, in a layout with several
    // bytes a pixel: the bytes of each pixel stay together.
    let exif = tiff::photo(true, Some(8), None, None);
    let file = png_file(
        2,
        1,
        png::ColorType::Rgba,
        png::BitDepth::Sixteen,
        &[0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 7, 0, 8],
        |info| info.exif_metadata = Some(exif.into()),
    );
    let Picture::Rgba16(image) = decode(&file).unwrap().picture else {
        panic!("16-bit RGBA");
    };
    assert_eq!(image.size(), PixelSize::new(1, 2));
    assert_eq!(image.as_slice(), &[[5, 6, 7, 8], [1, 2, 3, 4]]);
}

#[test]
fn what_a_png_says_of_its_colour_is_reported() {
    let base = |prepare: &dyn Fn(&mut png::Info<'static>)| {
        png_file(
            1,
            1,
            png::ColorType::Rgb,
            png::BitDepth::Eight,
            &[1, 2, 3],
            |info| prepare(info),
        )
    };
    let profile = |file: &[u8]| decode(file).unwrap().info.color_profile;

    assert_eq!(profile(&base(&|_| {})), ColorProfile::None);
    assert_eq!(
        profile(&base(&|info| {
            info.srgb = Some(png::SrgbRenderingIntent::Perceptual);
        })),
        ColorProfile::Srgb
    );
    // The usual gamma alone says no more than nothing at all.
    assert_eq!(
        profile(&base(&|info| {
            info.source_gamma = Some(png::ScaledFloat::from_scaled(45_455));
        })),
        ColorProfile::None
    );
    assert_eq!(
        profile(&base(&|info| {
            info.source_gamma = Some(png::ScaledFloat::from_scaled(100_000));
        })),
        other("gamma 1.00")
    );
    assert_eq!(
        profile(&base(&|info| {
            info.source_gamma = Some(png::ScaledFloat::from_scaled(45_455));
            info.source_chromaticities = Some(png::SourceChromaticities::new(
                (0.3127, 0.3290),
                (0.64, 0.33),
                (0.30, 0.60),
                (0.15, 0.06),
            ));
        })),
        ColorProfile::Srgb
    );

    let srgb_profile = icc::rgb(
        "sRGB IEC61966-2.1",
        false,
        icc::SRGB,
        &TestCurve::SrgbFormula,
    );
    let p3_profile = icc::rgb("Display P3", true, icc::DISPLAY_P3, &TestCurve::SrgbFormula);
    assert_eq!(
        profile(&base(
            &|info| info.icc_profile = Some(srgb_profile.clone().into())
        )),
        ColorProfile::Srgb
    );
    let with_p3 = base(&|info| info.icc_profile = Some(p3_profile.clone().into()));
    assert_eq!(profile(&with_p3), other("Display P3"));

    // Code points, which the `png` encoder does not write, added by hand:
    // primaries, transfer function, matrix, full range.
    let srgb_points = with_chunk_after_header(&base(&|_| {}), &chunk(b"cICP", &[1, 13, 0, 1]));
    assert_eq!(profile(&srgb_points), ColorProfile::Srgb);
    let hdr_points = with_chunk_after_header(&base(&|_| {}), &chunk(b"cICP", &[9, 16, 0, 1]));
    assert_eq!(
        profile(&hdr_points),
        other("BT.2020 with the PQ curve (HDR)")
    );
    // Code points are the more specific statement and win over a profile.
    let both = with_chunk_after_header(&with_p3, &chunk(b"cICP", &[1, 13, 0, 1]));
    assert_eq!(profile(&both), ColorProfile::Srgb);
}

#[test]
fn a_damaged_png_is_refused_plainly() {
    let image = photo(40, 30);
    let whole = png_file(
        40,
        30,
        png::ColorType::Grayscale,
        png::BitDepth::Eight,
        image.as_slice(),
        |_| {},
    );
    assert!(decode(&whole).is_ok());

    // Cut short anywhere after the signature, it is damaged, not a picture.
    for length in [
        9,
        20,
        33,
        40,
        whole.len() / 2,
        whole.len() - 13,
        whole.len() - 1,
    ] {
        let message = refusal(&whole[..length]);
        assert!(
            message.starts_with("cannot read image: it is a damaged or incomplete PNG file ("),
            "{length} bytes: {message}"
        );
    }
    let cut = refusal(&whole[..whole.len() / 2]);
    assert!(
        cut.contains("the file ends before the picture does"),
        "{cut}"
    );

    // One byte of the pixel data changed: the chunk's checksum catches it.
    let mut flipped = whole.clone();
    let middle = flipped.len() / 2;
    flipped[middle] ^= 0x55;
    let message = refusal(&flipped);
    assert!(
        message.contains("damaged or incomplete PNG file"),
        "{message}"
    );
}

#[test]
fn a_png_that_claims_an_enormous_size_is_refused_before_it_is_opened() {
    // A header for 100 000 x 100 000 pixels of 16-bit RGBA, and nothing
    // else: 74 gigabytes if it were believed.
    let mut header = Vec::new();
    header.extend_from_slice(&100_000u32.to_be_bytes());
    header.extend_from_slice(&100_000u32.to_be_bytes());
    header.extend_from_slice(&[16, 6, 0, 0, 0]);
    let mut file = crate::png::SIGNATURE.to_vec();
    file.extend(chunk(b"IHDR", &header));
    file.extend(chunk(b"IDAT", &zlib_stored(&[0; 16])));
    file.extend(chunk(b"IEND", &[]));
    let message = refusal(&file);
    assert_eq!(
        message,
        "cannot read image: it is 100000 x 100000 pixels, which takes 76294 MB of memory to \
         open, and the most Emberline opens is 1024 MB"
    );
}

// ------------------------------------------------------------------- JPEG

#[test]
fn jpegs_of_every_kind_are_read() {
    let (width, height) = (97u32, 61u32);
    let grey = photo(width, height);
    let color = color_photo(width, height);
    let mut worst = (0.0f64, String::new());
    for subsampling in [
        Subsampling::None,
        Subsampling::Horizontal,
        Subsampling::Both,
    ] {
        for progressive in [false, true] {
            for restart_interval in [0u16, 5] {
                let options = Options {
                    subsampling,
                    progressive,
                    restart_interval,
                    ..Options::default()
                };
                let label = format!(
                    "{subsampling:?}, progressive {progressive}, restart {restart_interval}"
                );

                let image = decode(&jpeg_file(&Pixels::Gray(grey.clone()), &options)).unwrap();
                assert_eq!(image.info.format, ImageFormat::Jpeg, "{label}");
                assert_eq!(image.info.orientation, Orientation::Upright, "{label}");
                assert_eq!(image.info.color_profile, ColorProfile::None, "{label}");
                let Picture::Gray8(back) = &image.picture else {
                    panic!("a grey JPEG came back as {}", image.picture.label());
                };
                assert_eq!(back.size(), grey.size(), "{label}");
                let difference = mean_difference(back.as_slice(), grey.as_slice());
                if difference > worst.0 {
                    worst = (difference, format!("grey, {label}"));
                }

                let image = decode(&jpeg_file(&Pixels::Rgb(color.clone()), &options)).unwrap();
                let Picture::Rgb8(back) = &image.picture else {
                    panic!("a colour JPEG came back as {}", image.picture.label());
                };
                assert_eq!(back.size(), color.size(), "{label}");
                let difference = mean_difference(&rgb_bytes(back), &rgb_bytes(&color));
                if difference > worst.0 {
                    worst = (difference, format!("colour, {label}"));
                }
            }
        }
    }
    // At quality 90 a photograph comes back within a few levels of itself.
    assert!(
        worst.0 < 4.0,
        "worst mean difference {:.2}: {}",
        worst.0,
        worst.1
    );
}

#[test]
fn a_jpeg_at_full_quality_is_nearly_exact() {
    let grey = photo(64, 48);
    let options = Options {
        quality: 100,
        subsampling: Subsampling::None,
        ..Options::default()
    };
    let Picture::Gray8(back) = decode(&jpeg_file(&Pixels::Gray(grey.clone()), &options))
        .unwrap()
        .picture
    else {
        panic!("8-bit grey");
    };
    let worst = back
        .as_slice()
        .iter()
        .zip(grey.as_slice())
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    assert!(worst <= 2, "worst difference {worst}");
}

#[test]
fn sizes_that_are_not_whole_blocks_are_read_whole() {
    for (width, height) in [(1, 1), (7, 5), (8, 8), (17, 9), (300, 7), (5, 300)] {
        for subsampling in [
            Subsampling::None,
            Subsampling::Horizontal,
            Subsampling::Both,
        ] {
            let options = Options {
                subsampling,
                ..Options::default()
            };
            let file = jpeg_file(&Pixels::Rgb(color_photo(width, height)), &options);
            let image = decode(&file).unwrap();
            assert_eq!(
                image.picture.size(),
                PixelSize::new(width, height),
                "{subsampling:?}"
            );
        }
    }
}

#[test]
fn a_jpeg_orientation_tag_is_applied() {
    let (width, height) = (40u32, 24u32);
    let color = color_photo(width, height);
    let plain = decode(&jpeg_file(&Pixels::Rgb(color.clone()), &Options::default())).unwrap();
    let Picture::Rgb8(stored) = &plain.picture else {
        panic!("8-bit RGB");
    };
    let stored_bytes = rgb_bytes(stored);

    for orientation in Orientation::ALL {
        let options = Options {
            exif: Some(jpeg_fixture::exif_with_orientation(orientation.tag())),
            ..Options::default()
        };
        let image = decode(&jpeg_file(&Pixels::Rgb(color.clone()), &options)).unwrap();
        assert_eq!(image.info.orientation, orientation);
        // The picture is the stored one, turned as the tag says.
        let expected =
            upright(&stored_bytes, width, height, orientation, |&p: &[u8; 3]| p).unwrap();
        assert_eq!(image.picture, Picture::Rgb8(expected), "{orientation:?}");
        let turned = if orientation.swaps_sides() {
            PixelSize::new(height, width)
        } else {
            PixelSize::new(width, height)
        };
        assert_eq!(image.picture.size(), turned, "{orientation:?}");
    }

    // And a grey one, where an upright picture takes a shorter way through
    // the reader than a turned one.
    let grey = photo(width, height);
    let plain = decode(&jpeg_file(&Pixels::Gray(grey.clone()), &Options::default())).unwrap();
    let Picture::Gray8(stored) = &plain.picture else {
        panic!("8-bit grey");
    };
    let options = Options {
        exif: Some(jpeg_fixture::exif_with_orientation(6)),
        ..Options::default()
    };
    let image = decode(&jpeg_file(&Pixels::Gray(grey), &options)).unwrap();
    let Picture::Gray8(turned) = &image.picture else {
        panic!("8-bit grey");
    };
    assert_eq!(turned.size(), PixelSize::new(height, width));
    // A quarter turn clockwise: the stored top-left corner is now at the
    // top right, and the stored bottom-left at the top left.
    assert_eq!(turned[(height - 1, 0)], stored[(0, 0)]);
    assert_eq!(turned[(0, 0)], stored[(0, height - 1)]);
    assert_eq!(turned[(0, width - 1)], stored[(width - 1, height - 1)]);
}

#[test]
fn an_orientation_that_means_nothing_is_ignored() {
    let grey = Pixels::Gray(photo(16, 8));
    for tag in [0u16, 9, 600] {
        let options = Options {
            exif: Some(jpeg_fixture::exif_with_orientation(tag)),
            ..Options::default()
        };
        let image = decode(&jpeg_file(&grey, &options)).unwrap();
        assert_eq!(image.info.orientation, Orientation::Upright, "tag {tag}");
        assert_eq!(image.picture.size(), PixelSize::new(16, 8), "tag {tag}");
    }
    // An Exif block that is not one at all.
    let options = Options {
        exif: Some(b"not a TIFF header".to_vec()),
        ..Options::default()
    };
    let image = decode(&jpeg_file(&grey, &options)).unwrap();
    assert_eq!(image.info.orientation, Orientation::Upright);
}

#[test]
fn what_a_jpeg_says_of_its_colour_is_reported() {
    let color = Pixels::Rgb(color_photo(16, 16));
    let profile = |options: Options| {
        decode(&jpeg_file(&color, &options))
            .unwrap()
            .info
            .color_profile
    };
    let srgb = icc::rgb(
        "sRGB IEC61966-2.1",
        false,
        icc::SRGB,
        &TestCurve::SrgbTable(1024),
    );
    let p3 = icc::rgb("Display P3", true, icc::DISPLAY_P3, &TestCurve::SrgbFormula);

    assert_eq!(profile(Options::default()), ColorProfile::None);
    assert_eq!(
        profile(Options {
            icc_profile: Some(srgb.clone()),
            ..Options::default()
        }),
        ColorProfile::Srgb
    );
    assert_eq!(
        profile(Options {
            icc_profile: Some(p3.clone()),
            ..Options::default()
        }),
        other("Display P3")
    );
    // A camera's own tags, when there is no profile.
    assert_eq!(
        profile(Options {
            exif: Some(tiff::photo(true, Some(1), Some(1), Some(b"R98\0"))),
            ..Options::default()
        }),
        ColorProfile::Srgb
    );
    assert_eq!(
        profile(Options {
            exif: Some(tiff::photo(false, None, Some(0xFFFF), Some(b"R03\0"))),
            ..Options::default()
        }),
        other("Adobe RGB")
    );
    // A profile says more than the tags, and wins.
    assert_eq!(
        profile(Options {
            exif: Some(tiff::photo(true, None, Some(1), None)),
            icc_profile: Some(p3),
            ..Options::default()
        }),
        other("Display P3")
    );
    // A profile too large for one segment is put back together.
    let mut large = icc::rgb("Display P3", true, icc::DISPLAY_P3, &TestCurve::SrgbFormula);
    large.resize(150_000, 0);
    assert_eq!(
        profile(Options {
            icc_profile: Some(large),
            ..Options::default()
        }),
        other("Display P3")
    );
}

#[test]
fn a_jpeg_cut_short_is_refused() {
    let whole = jpeg_file(&Pixels::Rgb(color_photo(120, 80)), &Options::default());
    assert!(decode(&whole).is_ok());
    for (numerator, denominator) in [(1usize, 3usize), (1, 2), (9, 10)] {
        let message = refusal(&whole[..whole.len() * numerator / denominator]);
        assert!(
            message.starts_with("cannot read image: it is a damaged or incomplete JPEG file ("),
            "{message}"
        );
    }
    // Cut at any point of the last tenth: still refused, save for the
    // file's closing bytes, which hold nothing of the picture.
    let refused = (whole.len() * 9 / 10..whole.len() - 8)
        .filter(|&length| decode(&whole[..length]).is_err())
        .count();
    assert_eq!(refused, whole.len() - 8 - whole.len() * 9 / 10);
    // Cut inside its header, before the picture's size is even stated.
    let message = refusal(&whole[..30]);
    assert!(
        message.contains("no picture header where one should be"),
        "{message}"
    );
    // The same for a progressive file, which is read in a different way.
    let progressive = jpeg_file(
        &Pixels::Rgb(color_photo(120, 80)),
        &Options {
            progressive: true,
            ..Options::default()
        },
    );
    let message = refusal(&progressive[..progressive.len() / 2]);
    assert!(
        message.contains("damaged or incomplete JPEG file"),
        "{message}"
    );
}

/// A few hundred bytes that claim to be an enormous picture are refused
/// before memory is taken for them, in both formats.
#[test]
fn a_file_far_too_short_for_what_it_claims_is_refused() {
    let mut small = jpeg_file(&Pixels::Gray(photo(16, 16)), &Options::default());
    // The frame header: marker FF C0, a length, the precision, then the
    // height and the width.
    let at = small
        .windows(2)
        .position(|pair| pair == [0xFF, 0xC0])
        .unwrap();
    small[at + 5..at + 7].copy_from_slice(&18_000u16.to_be_bytes());
    small[at + 7..at + 9].copy_from_slice(&18_000u16.to_be_bytes());
    let started = std::time::Instant::now();
    let message = refusal(&small);
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    assert!(
        message.contains("far too short for the size of picture"),
        "{message}"
    );

    // A PNG of 16 000 pixels a side in under a hundred bytes.
    let header = [
        &16_000u32.to_be_bytes()[..],
        &16_000u32.to_be_bytes(),
        &[8, 0, 0, 0, 0],
    ]
    .concat();
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    file.extend(chunk(b"IHDR", &header));
    file.extend(chunk(b"IDAT", &zlib_stored(&[0; 8])));
    file.extend(chunk(b"IEND", &[]));
    let started = std::time::Instant::now();
    let message = refusal(&file);
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    assert!(
        message.contains("far too short for the size of picture"),
        "{message}"
    );
}

/// Files with bytes changed at random: whatever comes of each, it is a
/// picture or a plain refusal, at once, and never a crash.
#[test]
fn damaged_files_are_read_or_refused_and_never_crash() {
    let originals = [
        jpeg_file(&Pixels::Rgb(color_photo(48, 32)), &Options::default()),
        jpeg_file(
            &Pixels::Rgb(color_photo(48, 32)),
            &Options {
                progressive: true,
                exif: Some(jpeg_fixture::exif_with_orientation(6)),
                ..Options::default()
            },
        ),
        png_file(
            48,
            32,
            png::ColorType::Rgb,
            png::BitDepth::Eight,
            &rgb_bytes(&color_photo(48, 32)),
            |_| {},
        ),
        heic_file(
            &Pixels::Rgb(color_photo(48, 32)),
            &heic_fixture::Options::iphone(),
        ),
    ];
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let started = std::time::Instant::now();
    for original in &originals {
        for _ in 0..400 {
            let mut file = original.clone();
            for _ in 0..1 + next() % 4 {
                let at = (next() % file.len() as u64) as usize;
                file[at] = next() as u8;
            }
            if next() % 5 == 0 {
                file.truncate((next() % file.len() as u64) as usize);
            }
            if let Err(error) = decode(&file) {
                assert_eq!(error.kind(), ErrorKind::Format, "{error}");
                let message = error.to_string();
                assert!(
                    !message.contains("ChunkType") && !message.contains("0x"),
                    "{message}"
                );
            }
        }
    }
    assert!(started.elapsed() < std::time::Duration::from_secs(60));
}

#[test]
fn a_jpeg_of_a_kind_that_is_not_read_is_refused_before_it_is_decoded() {
    // A baseline file relabelled as arithmetic-coded: the marker that says
    // which kind of JPEG this is, changed from 0xC0 to 0xC9.
    let mut file = jpeg_file(&Pixels::Gray(photo(16, 16)), &Options::default());
    let frame = file
        .windows(2)
        .position(|pair| pair == [0xFF, 0xC0])
        .unwrap();
    file[frame + 1] = 0xC9;
    let message = refusal(&file);
    assert!(message.contains("arithmetic coding"), "{message}");

    // And as twelve bits a sample.
    let mut file = jpeg_file(&Pixels::Gray(photo(16, 16)), &Options::default());
    file[frame + 4] = 12;
    let message = refusal(&file);
    assert!(message.contains("12 bits a sample"), "{message}");
}

/// The promise that a decoded photo is the same bytes on every platform,
/// held to a number: these fingerprints were taken on Windows and are
/// checked wherever the tests run. A change of decoder, or a path through
/// it that differs by processor, changes them.
#[test]
fn a_decoded_jpeg_is_the_same_bytes_everywhere() {
    let color = Pixels::Rgb(color_photo(160, 120));
    let grey = Pixels::Gray(photo(160, 120));
    let decoded = |pixels: &Pixels, options: Options| -> u64 {
        match decode(&jpeg_file(pixels, &options)).unwrap().picture {
            Picture::Gray8(image) => fingerprint(image.as_slice()),
            Picture::Rgb8(image) => fingerprint(&rgb_bytes(&image)),
            other => panic!("unexpected {}", other.label()),
        }
    };
    let found = [
        decoded(&grey, Options::default()),
        decoded(&color, Options::default()),
        decoded(
            &color,
            Options {
                subsampling: Subsampling::None,
                ..Options::default()
            },
        ),
        decoded(
            &color,
            Options {
                subsampling: Subsampling::Horizontal,
                progressive: true,
                restart_interval: 7,
                quality: 60,
                ..Options::default()
            },
        ),
    ];
    assert_eq!(found, PINNED_FINGERPRINTS, "{found:#018x?}");
}

const PINNED_FINGERPRINTS: [u64; 4] = [
    0xc9dd_f98c_c9b3_3eb0,
    0xdd7a_2d8c_0ab3_ffe1,
    0x4ed0_56ae_34e5_f84f,
    0x0aaf_5114_e993_2200,
];

// ------------------------------------------------------------------- HEIC

fn heic_file(pixels: &Pixels, options: &heic_fixture::Options) -> Vec<u8> {
    heic_fixture::encode(pixels, options).unwrap()
}

/// `options`, at sRGB, so that what is read back can be compared with what
/// was written without a colour profile coming into it.
fn in_srgb(options: heic_fixture::Options) -> heic_fixture::Options {
    heic_fixture::Options {
        colour: Colour::SRGB,
        ..options
    }
}

/// The 8-bit samples of a picture of any layout, 16-bit ones taken to 8.
fn samples_of(picture: &Picture) -> Vec<u8> {
    let narrow = |value: u16| (value >> 8) as u8;
    match picture {
        Picture::Rgb8(image) => rgb_bytes(image),
        Picture::Rgba8(image) => image
            .as_slice()
            .iter()
            .flat_map(|p| p[..3].to_vec())
            .collect(),
        Picture::Rgb16(image) => image
            .as_slice()
            .iter()
            .flatten()
            .map(|&v| narrow(v))
            .collect(),
        Picture::Rgba16(image) => image
            .as_slice()
            .iter()
            .flat_map(|p| p[..3].iter().map(|&v| narrow(v)).collect::<Vec<_>>())
            .collect(),
        other => panic!("unexpected {}", other.label()),
    }
}

#[test]
fn heics_of_every_kind_are_read() {
    let (width, height) = (96u32, 64u32);
    let color = color_photo(width, height);
    let alpha = GrayImage::from_fn(width, height, |x, _| (x * 255 / (width - 1)) as u8).unwrap();
    let cases = [
        ("one picture", heic_fixture::Options::default(), "8-bit RGB"),
        (
            "tiles",
            heic_fixture::Options {
                tile_size: Some(32),
                ..heic_fixture::Options::default()
            },
            "8-bit RGB",
        ),
        (
            "10 bits",
            heic_fixture::Options {
                bit_depth: 10,
                ..heic_fixture::Options::default()
            },
            "16-bit RGB",
        ),
        (
            "alpha",
            heic_fixture::Options {
                alpha: Some(alpha.clone()),
                ..heic_fixture::Options::default()
            },
            "8-bit RGB with alpha",
        ),
        (
            "10 bits and alpha",
            heic_fixture::Options {
                bit_depth: 10,
                alpha: Some(alpha.clone()),
                tile_size: Some(64),
                ..heic_fixture::Options::default()
            },
            "16-bit RGB with alpha",
        ),
        (
            "no colour stated",
            heic_fixture::Options {
                nclx: false,
                colour: Colour::UNSTATED,
                ..heic_fixture::Options::default()
            },
            "8-bit RGB",
        ),
    ];
    for (name, options, layout) in cases {
        let image = decode(&heic_file(&Pixels::Rgb(color.clone()), &options)).unwrap();
        assert_eq!(image.info.format, ImageFormat::Heic, "{name}");
        assert_eq!(image.info.orientation, Orientation::Upright, "{name}");
        assert_eq!(image.picture.label(), layout, "{name}");
        assert_eq!(
            image.picture.size(),
            PixelSize::new(width, height),
            "{name}"
        );
        // The colour is stored at half the resolution, so the edges in the
        // picture soften a little; it is otherwise what was written.
        let difference = mean_difference(&samples_of(&image.picture), &rgb_bytes(&color));
        assert!(difference < 1.5, "{name}: {difference}");
        if let Some(alpha) = &options.alpha {
            let found: Vec<u8> = match &image.picture {
                Picture::Rgba8(image) => image.as_slice().iter().map(|p| p[3]).collect(),
                Picture::Rgba16(image) => {
                    image.as_slice().iter().map(|p| (p[3] >> 8) as u8).collect()
                }
                other => panic!("{name}: {}", other.label()),
            };
            let difference = mean_difference(&found, alpha.as_slice());
            assert!(difference < 1.0, "{name}: alpha {difference}");
        }
    }
}

#[test]
fn ten_bits_are_read_as_sixteen() {
    // White and black, and a grey: 10-bit samples spread over 16 bits.
    let picture = RgbImage::from_fn(64, 32, |x, _| match x / 16 {
        0 => [255; 3],
        1 => [0; 3],
        _ => [128; 3],
    })
    .unwrap();
    let options = heic_fixture::Options {
        bit_depth: 10,
        ..heic_fixture::Options::default()
    };
    let image = decode(&heic_file(&Pixels::Rgb(picture), &options)).unwrap();
    let Picture::Rgb16(image) = image.picture else {
        panic!("16-bit RGB");
    };
    assert!(
        image[(8, 8)].iter().all(|&v| v >= 0xFF00),
        "{:?}",
        image[(8, 8)]
    );
    assert!(
        image[(24, 8)].iter().all(|&v| v <= 0x00FF),
        "{:?}",
        image[(24, 8)]
    );
    assert!(
        image[(40, 8)].iter().all(|&v| v.abs_diff(128 * 257) < 300),
        "{:?}",
        image[(40, 8)]
    );
}

/// What an iPhone held upright writes: the picture on its side in tiles,
/// with the turn that stands it up both as a HEIF property and as an Exif
/// tag, and a thumbnail, a depth map and a gain map besides.
#[test]
fn an_iphone_photo_is_stood_up_once_and_the_rest_of_the_file_is_left_alone() {
    let (width, height) = (120u32, 160u32);
    let color = color_photo(width, height);
    let options = in_srgb(heic_fixture::Options::iphone());
    assert!(options.exif.is_some() && options.thumbnail && options.depth_map && options.gain_map);
    let image = decode(&heic_file(&Pixels::Rgb(color.clone()), &options)).unwrap();
    assert_eq!(image.info.format, ImageFormat::Heic);
    // A quarter turn clockwise, as Exif's orientation 6 says: once.
    assert_eq!(image.info.orientation, Orientation::QuarterTurnRight);
    assert_eq!(image.picture.size(), PixelSize::new(width, height));
    let difference = mean_difference(&samples_of(&image.picture), &rgb_bytes(&color));
    assert!(difference < 1.5, "{difference}");
    assert_eq!(image.info.color_profile, ColorProfile::Srgb);
}

/// Every orientation a file's properties can give, and orders that matter:
/// the picture comes out as it was given to the writer, and the orientation
/// reported is the turn that was made.
#[test]
fn every_turn_and_mirror_is_applied_in_order_and_reported() {
    let (width, height) = (48u32, 32u32);
    let color = color_photo(width, height);
    let cases = [
        (vec![], Orientation::Upright),
        (vec![Transform::Rotate(1)], Orientation::QuarterTurnLeft),
        (vec![Transform::Rotate(2)], Orientation::HalfTurn),
        (vec![Transform::Rotate(3)], Orientation::QuarterTurnRight),
        (
            vec![Transform::Mirror(Axis::LeftRight)],
            Orientation::Mirrored,
        ),
        (
            vec![Transform::Mirror(Axis::TopBottom)],
            Orientation::MirroredHalfTurn,
        ),
        (
            vec![Transform::Mirror(Axis::LeftRight), Transform::Rotate(1)],
            Orientation::MirroredQuarterTurnLeft,
        ),
        (
            vec![Transform::Rotate(1), Transform::Mirror(Axis::LeftRight)],
            Orientation::MirroredQuarterTurnRight,
        ),
        (
            vec![Transform::Rotate(3), Transform::Mirror(Axis::TopBottom)],
            Orientation::MirroredQuarterTurnRight,
        ),
        (
            vec![Transform::Rotate(2), Transform::Rotate(2)],
            Orientation::Upright,
        ),
    ];
    let mut seen = std::collections::BTreeSet::new();
    for (transforms, expected) in cases {
        let options = heic_fixture::Options {
            transforms: transforms.clone(),
            tile_size: Some(32),
            ..heic_fixture::Options::default()
        };
        let file = heic_file(&Pixels::Rgb(color.clone()), &options);
        let image = decode(&file).unwrap();
        assert_eq!(image.info.orientation, expected, "{transforms:?}");
        seen.insert(expected.tag());
        assert_eq!(
            image.picture.size(),
            PixelSize::new(width, height),
            "{transforms:?}"
        );
        let difference = mean_difference(&samples_of(&image.picture), &rgb_bytes(&color));
        assert!(difference < 1.5, "{transforms:?}: {difference}");

        // The orientation reported, applied to the picture as it is
        // stored, gives exactly the picture that was read.
        let stored = heic_rs::decode(
            &file,
            &heic_rs::DecodeOptions {
                apply_transforms: false,
                ..heic_rs::DecodeOptions::default()
            },
        )
        .unwrap();
        let expected_picture = upright(
            &stored.data,
            stored.width,
            stored.height,
            image.info.orientation,
            |&p: &[u8; 3]| p,
        )
        .unwrap();
        assert_eq!(
            image.picture,
            Picture::Rgb8(expected_picture),
            "{transforms:?}"
        );
    }
    assert_eq!(seen.len(), 8, "every orientation, {seen:?}");
}

/// A file that crops as well as turns: the decoder applies the lot, and
/// the magenta border the writer stores round the picture is never seen.
#[test]
fn a_heic_that_crops_shows_only_what_it_keeps() {
    let (width, height) = (48u32, 32u32);
    let color = color_photo(width, height);
    for (transforms, tiles, expected) in [
        (
            vec![Transform::Crop(6), Transform::Rotate(3)],
            Some(32),
            Orientation::QuarterTurnRight,
        ),
        (
            vec![Transform::Rotate(1), Transform::Crop(4)],
            None,
            Orientation::QuarterTurnLeft,
        ),
    ] {
        let options = heic_fixture::Options {
            transforms: transforms.clone(),
            tile_size: tiles,
            ..heic_fixture::Options::default()
        };
        let image = decode(&heic_file(&Pixels::Rgb(color.clone()), &options)).unwrap();
        assert_eq!(image.info.orientation, expected, "{transforms:?}");
        assert_eq!(
            image.picture.size(),
            PixelSize::new(width, height),
            "{transforms:?}"
        );
        // The colour is stored at half the resolution and smoothed back,
        // so the border tints the outermost pixel or two; inside them the
        // picture is what was written.
        let inside = |samples: &[u8]| -> Vec<u8> {
            samples
                .as_chunks::<3>()
                .0
                .iter()
                .enumerate()
                .filter(|(index, _)| {
                    let (x, y) = (*index as u32 % width, *index as u32 / width);
                    (2..width - 2).contains(&x) && (2..height - 2).contains(&y)
                })
                .flat_map(|(_, pixel)| *pixel)
                .collect()
        };
        let difference = mean_difference(
            &inside(&samples_of(&image.picture)),
            &inside(&rgb_bytes(&color)),
        );
        assert!(difference < 1.5, "{transforms:?}: {difference}");
    }
}

#[test]
fn what_a_heic_says_of_its_colour_is_reported() {
    let pixels = Pixels::Rgb(color_photo(32, 32));
    let profile = |options: heic_fixture::Options| {
        decode(&heic_file(&pixels, &options))
            .unwrap()
            .info
            .color_profile
    };
    let srgb = icc::rgb(
        "sRGB IEC61966-2.1",
        false,
        icc::SRGB,
        &TestCurve::SrgbFormula,
    );
    let p3 = icc::rgb("Display P3", true, icc::DISPLAY_P3, &TestCurve::SrgbFormula);

    // What an iPhone writes: a Display P3 profile, and the same in nclx.
    let iphone = heic_fixture::Options {
        icc_profile: Some(p3.clone()),
        colour: Colour::IPHONE,
        ..heic_fixture::Options::default()
    };
    assert_eq!(profile(iphone.clone()), other("Display P3"));
    // A profile says more than the code points: it wins.
    assert_eq!(
        profile(heic_fixture::Options {
            icc_profile: Some(srgb),
            ..iphone.clone()
        }),
        ColorProfile::Srgb
    );
    // The code points alone.
    assert_eq!(
        profile(heic_fixture::Options {
            icc_profile: None,
            ..iphone
        }),
        other("Display P3")
    );
    assert_eq!(
        profile(heic_fixture::Options::default()),
        ColorProfile::Srgb
    );
    // Nothing stated, and "unspecified" stated, are the same.
    assert_eq!(
        profile(heic_fixture::Options {
            nclx: false,
            colour: Colour::UNSTATED,
            ..heic_fixture::Options::default()
        }),
        ColorProfile::None
    );
    assert_eq!(
        profile(heic_fixture::Options {
            colour: Colour::UNSTATED,
            ..heic_fixture::Options::default()
        }),
        ColorProfile::None
    );
    // The profile is on the grid's tiles, or on the grid: found either way.
    // (The writer puts it on the grid; a OnePlus puts it on each tile, and
    // heic-rs looks there too.)
    assert_eq!(
        profile(heic_fixture::Options {
            tile_size: Some(32),
            icc_profile: Some(p3),
            ..heic_fixture::Options::default()
        }),
        other("Display P3")
    );
}

#[test]
fn a_damaged_heic_is_refused_plainly() {
    let file = heic_file(
        &Pixels::Rgb(color_photo(64, 64)),
        &heic_fixture::Options::iphone(),
    );
    // Cut short in the container, and in the picture's tiles. (A file cut
    // short in its Exif block, which comes last, still shows its picture.)
    for length in [12, 40, 200, file.len() / 4, file.len() / 2] {
        let message = refusal(&file[..length]);
        assert!(
            message.contains("it is a damaged or incomplete HEIC file"),
            "{length}: {message}"
        );
        // In the reader's words, never the decoder's.
        assert!(
            message.ends_with("(the file ends before the picture does)")
                || message.ends_with("(its data does not decode)"),
            "{length}: {message}"
        );
    }
    // Cut in the picture's tiles, it is said that it ends early.
    let message = refusal(&file[..file.len() / 2]);
    assert!(
        message.ends_with("(the file ends before the picture does)"),
        "{message}"
    );
    // The brand alone.
    let message = refusal(b"\0\0\0\x18ftypheic\0\0\0\0mif1");
    assert!(message.contains("damaged or incomplete HEIC"), "{message}");
}

#[test]
fn a_heic_with_a_property_that_cannot_be_acted_on_is_refused() {
    // The turn renamed to a property nobody knows, still marked essential:
    // what is shown would depend on it, so the file is not shown at all.
    let options = heic_fixture::Options {
        transforms: vec![Transform::Rotate(1)],
        ..heic_fixture::Options::default()
    };
    let mut file = heic_file(&Pixels::Rgb(color_photo(32, 32)), &options);
    let at = file.windows(4).position(|w| w == b"irot").unwrap();
    file[at..at + 4].copy_from_slice(b"zrot");
    let message = refusal(&file);
    assert!(
        message.contains("it is a kind of HEIC that Emberline does not read"),
        "{message}"
    );
}

#[test]
fn a_heic_that_claims_an_enormous_size_is_refused_before_it_is_opened() {
    let mut file = heic_file(
        &Pixels::Rgb(color_photo(32, 32)),
        &heic_fixture::Options::default(),
    );
    // The size the picture states: 60000 x 60000.
    let at = file.windows(4).position(|w| w == b"ispe").unwrap() + 8;
    file[at..at + 4].copy_from_slice(&60_000u32.to_be_bytes());
    file[at + 4..at + 8].copy_from_slice(&60_000u32.to_be_bytes());
    let message = refusal(&file);
    assert!(message.contains("60000 x 60000 pixels"), "{message}");
}

/// As for JPEG: the decoded bytes are held to numbers taken on Windows and
/// checked wherever the tests run.
#[test]
fn a_decoded_heic_is_the_same_bytes_everywhere() {
    let color = Pixels::Rgb(color_photo(160, 120));
    let decoded = |options: heic_fixture::Options| -> u64 {
        match decode(&heic_file(&color, &options)).unwrap().picture {
            Picture::Rgb8(image) => fingerprint(&rgb_bytes(&image)),
            Picture::Rgb16(image) => {
                let bytes: Vec<u8> = image
                    .as_slice()
                    .iter()
                    .flatten()
                    .flat_map(|v| v.to_le_bytes())
                    .collect();
                fingerprint(&bytes)
            }
            other => panic!("unexpected {}", other.label()),
        }
    };
    let found = [
        decoded(heic_fixture::Options::iphone()),
        decoded(heic_fixture::Options {
            bit_depth: 10,
            colour: Colour::UNSTATED,
            nclx: false,
            ..heic_fixture::Options::default()
        }),
    ];
    assert_eq!(found, PINNED_HEIC_FINGERPRINTS, "{found:#018x?}");
}

const PINNED_HEIC_FINGERPRINTS: [u64; 2] = [0x67f2_4f45_46be_c085, 0x9ca1_f72c_79e3_e95f];

#[test]
fn the_kind_of_a_file_is_told_from_its_first_bytes() {
    let heic = heic_file(
        &Pixels::Rgb(color_photo(32, 32)),
        &heic_fixture::Options::default(),
    );
    let jpeg = jpeg_file(&Pixels::Gray(photo(16, 16)), &Options::default());
    assert_eq!(
        format_of(&heic[..512.min(heic.len())]),
        Some(ImageFormat::Heic)
    );
    assert_eq!(format_of(&jpeg[..16]), Some(ImageFormat::Jpeg));
    assert_eq!(format_of(b"\x89PNG\r\n\x1a\n"), Some(ImageFormat::Png));
    assert_eq!(format_of(b"\0\0\0\x14ftypavif\0\0\0\0"), None);
    assert_eq!(format_of(b"\0\0\0\x18ftypisom\0\0\0\0mp41"), None);
    assert_eq!(format_of(b"GIF89a"), None);
    assert_eq!(format_of(b""), None);
}

// ---------------------------------------------------------------- general

#[test]
fn a_file_that_is_neither_is_named_for_what_it_is() {
    let cases: [(&[u8], &str); 13] = [
        (
            b"GIF89a\x01\0\x01\0",
            "it is a GIF image, and Emberline reads PNG, JPEG and HEIC",
        ),
        (b"RIFF\x24\0\0\0WEBPVP8 ", "it is a WebP image"),
        (b"\0\0\0\x14ftypavif\0\0\0\0", "it is an AVIF image"),
        // The container's generic brand, with AVIF among the compatible.
        (b"\0\0\0\x18ftypmif1\0\0\0\0avif", "it is an AVIF image"),
        (b"\0\0\0\x18ftypcrx \0\0\0\0", "it is a camera's raw file"),
        (
            b"\0\0\0\x18ftypisom\0\0\0\0",
            "it is a video or another kind of media file",
        ),
        (
            b"II*\0\x08\0\0\0",
            "it is a TIFF image or a camera's raw file",
        ),
        (
            b"MM\0*\0\0\0\x08",
            "it is a TIFF image or a camera's raw file",
        ),
        (b"BM\x36\0\0\0\0\0\0\0\x36\0\0\0", "it is a BMP image"),
        (b"8BPS\0\x01", "it is a Photoshop file"),
        (b"%PDF-1.7", "it is a PDF document"),
        (
            b"\xEF\xBB\xBF  <?xml version=\"1.0\"?><svg/>",
            "it is an SVG drawing or another XML file",
        ),
        (
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
            "it is an SVG drawing or another XML file",
        ),
    ];
    for (bytes, expected) in cases {
        let message = refusal(bytes);
        assert!(
            message.starts_with(&format!("cannot read image: {expected}")),
            "{message}"
        );
        assert!(
            message.ends_with("save it as one of those first"),
            "{message}"
        );
    }
    assert_eq!(refusal(b""), "cannot read image: it is empty");
    assert_eq!(
        refusal(b"just some words"),
        "cannot read image: it is not a PNG, JPEG or HEIC file, which are what Emberline reads"
    );
    // Two letters that happen to begin a BMP are not taken for one.
    assert!(refusal(b"BMW 2002 owners' manual").contains("not a PNG, JPEG or HEIC file"));
}

#[test]
fn the_kind_of_file_is_told_from_its_contents_not_its_name() {
    let folder = std::env::temp_dir().join(format!("ember-import-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    // A JPEG named as a PNG, a PNG with no extension, and words named as a
    // JPEG.
    let jpeg = folder.join("photo.png");
    std::fs::write(
        &jpeg,
        jpeg_file(&Pixels::Gray(photo(8, 8)), &Options::default()),
    )
    .unwrap();
    let png = folder.join("drawing");
    std::fs::write(
        &png,
        png_file(
            1,
            1,
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            &[9],
            |_| {},
        ),
    )
    .unwrap();
    let words = folder.join("words.jpg");
    std::fs::write(&words, b"not a picture").unwrap();

    let results = (
        read(&jpeg).map(|image| image.info.format),
        read(&png).map(|image| image.info.format),
        read(&words),
        read(folder.join("missing.jpg")),
        read(&folder),
    );
    std::fs::remove_dir_all(&folder).unwrap();

    assert_eq!(results.0.unwrap(), ImageFormat::Jpeg);
    assert_eq!(results.1.unwrap(), ImageFormat::Png);
    // A file that cannot be read as a picture: the message names it.
    let error = results.2.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Format);
    let message = error.to_string();
    assert!(message.starts_with("cannot read image: "), "{message}");
    assert!(
        message.contains("words.jpg: it is not a PNG, JPEG or HEIC file"),
        "{message}"
    );
    // A file that is not there, and a folder: the system's own error, with
    // the path.
    for error in [results.3.unwrap_err(), results.4.unwrap_err()] {
        assert_eq!(error.kind(), ErrorKind::Io, "{error}");
        assert!(error.to_string().contains("ember-import-"), "{error}");
    }
}

#[test]
fn the_limit_is_a_gibibyte_of_pixels() {
    assert_eq!(MAX_DECODED_BYTES, 1024 * 1024 * 1024);
    // A 45-megapixel photo fits in every layout, 16-bit RGBA included.
    for bytes_per_pixel in [1, 2, 3, 4, 6, 8] {
        check_size(8192, 5464, bytes_per_pixel).unwrap();
    }
    // Exactly at the limit is allowed; one row more is not.
    check_size(32_768, 32_768, 1).unwrap();
    assert!(check_size(32_768, 32_769, 1).is_err());
    // Sides whose product does not fit in 64 bits are still just too large.
    let error = check_size(u32::MAX, u32::MAX, 8).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Format);
    assert!(
        error.to_string().contains("4294967295 x 4294967295 pixels"),
        "{error}"
    );
}

#[test]
fn what_a_file_said_serializes_for_the_command_line() {
    let options = Options {
        exif: Some(jpeg_fixture::exif_with_orientation(6)),
        icc_profile: Some(icc::rgb(
            "Display P3",
            true,
            icc::DISPLAY_P3,
            &TestCurve::SrgbFormula,
        )),
        ..Options::default()
    };
    let Image { info, .. } = decode(&jpeg_file(&Pixels::Gray(photo(8, 8)), &options)).unwrap();
    assert_eq!(
        serde_json::to_value(&info).unwrap(),
        serde_json::json!({
            "format": "jpeg",
            "orientation": "quarter_turn_right",
            "color_profile": { "profile": "other", "name": "Display P3" }
        })
    );
    assert_eq!(ImageFormat::Png.label(), "PNG");
    assert_eq!(ImageFormat::Jpeg.label(), "JPEG");
    // A raster with nothing in it cannot come out of the reader.
    assert!(Raster::<u8>::from_vec(0, 0, Vec::new()).is_err());
}
