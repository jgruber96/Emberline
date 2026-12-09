//! A small JPEG encoder, for making test inputs.
//!
//! Emberline reads JPEG files, so it has to be tested on JPEG files, and the
//! repository holds no third-party artwork (brief section 7). The JPEGs a
//! test needs are therefore made here, from the fixtures' own pictures, with
//! whatever a test wants to vary: the quality (the block artifacts a tracer
//! has to cope with), how the colour is subsampled, baseline or progressive
//! coding, restart markers, an orientation tag, an embedded colour profile.
//!
//! It is written from the standard (ITU-T T.81): the baseline sequential
//! process with the example Huffman tables of its Annex K, and the simplest
//! progressive form, in which one scan carries every block's first
//! coefficient and one scan per component carries the rest. The colour
//! conversion is the one JFIF defines.
//!
//! Like every fixture, a file made here is the same on Windows, macOS and
//! Linux: the transform's cosines come from [`crate::math`], and everything
//! else is integer arithmetic, multiplication and rounding.
//!
//! Decoding is not here. Emberline reads files through `ember-import`, and
//! that crate's tests are what show these files are sound.

use std::sync::OnceLock;

use ember_core::error::{Error, Result};

use crate::math;
use crate::png_io::Pixels;

/// How much coarser than the brightness the colour is stored. A grey picture
/// has no colour to subsample, and ignores this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subsampling {
    /// Colour at full resolution, known as 4:4:4.
    None,
    /// Colour at half the horizontal resolution, known as 4:2:2. Cameras
    /// often write this.
    Horizontal,
    /// Colour at half the resolution both ways, known as 4:2:0. The usual
    /// choice of phones and of most software.
    Both,
}

/// What kind of JPEG to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// From 1 (smallest file, heaviest artifacts) to 100 (largest, nearly
    /// lossless), on the scale the Independent JPEG Group's software made
    /// customary. Values outside the range are brought into it.
    pub quality: u8,
    /// How the colour of a colour picture is subsampled.
    pub subsampling: Subsampling,
    /// Progressive coding instead of baseline.
    pub progressive: bool,
    /// Restart markers every this many coded units, as cameras write them;
    /// 0 for none.
    pub restart_interval: u16,
    /// An Exif block to embed, starting at its TIFF header.
    /// [`exif_with_orientation`] makes one that holds an orientation tag.
    pub exif: Option<Vec<u8>>,
    /// A colour profile to embed, as the bytes of an ICC profile. It is
    /// stored and not looked at, so a test may pass anything.
    pub icc_profile: Option<Vec<u8>>,
}

impl Default for Options {
    /// Quality 90, colour halved both ways, baseline, and nothing embedded:
    /// what a phone or a camera typically writes.
    fn default() -> Self {
        Self {
            quality: 90,
            subsampling: Subsampling::Both,
            progressive: false,
            restart_interval: 0,
            exif: None,
            icc_profile: None,
        }
    }
}

/// A minimal Exif block that says which way up the picture is: one tag,
/// Orientation, with the value `orientation`. The values that mean something
/// are 1 to 8; a test may pass any other to see it ignored.
pub fn exif_with_orientation(orientation: u16) -> Vec<u8> {
    let mut exif = Vec::with_capacity(26);
    exif.extend_from_slice(b"II"); // least significant byte first
    exif.extend_from_slice(&42u16.to_le_bytes());
    exif.extend_from_slice(&8u32.to_le_bytes()); // where the first directory starts
    exif.extend_from_slice(&1u16.to_le_bytes()); // one entry
    exif.extend_from_slice(&0x0112u16.to_le_bytes()); // Orientation
    exif.extend_from_slice(&3u16.to_le_bytes()); // a 16-bit number
    exif.extend_from_slice(&1u32.to_le_bytes()); // one of them
    exif.extend_from_slice(&orientation.to_le_bytes());
    exif.extend_from_slice(&[0, 0]); // the rest of the 4-byte value field
    exif.extend_from_slice(&0u32.to_le_bytes()); // no further directory
    exif
}

/// Encodes `pixels` as a JPEG file in memory.
///
/// Fails for a picture wider or taller than 65 535 pixels, the most a JPEG
/// can state, and for an Exif block too large for one segment.
pub fn encode(pixels: &Pixels, options: &Options) -> Result<Vec<u8>> {
    let size = pixels.size();
    let (Ok(width), Ok(height)) = (u16::try_from(size.width), u16::try_from(size.height)) else {
        return Err(Error::invalid(
            "JPEG image",
            "",
            format!("{size} is more than the 65535 pixels a side a JPEG can state"),
        ));
    };
    let frame = Frame::new(pixels, options.subsampling);
    let quality = options.quality.clamp(1, 100);
    let tables = [
        quantization_table(&LUMINANCE_QUANTIZATION, quality),
        quantization_table(&CHROMINANCE_QUANTIZATION, quality),
    ];
    let table_count = if frame.components.len() == 1 { 1 } else { 2 };

    let mut out = Vec::new();
    out.extend_from_slice(&[0xFF, 0xD8]); // start of image
    segment(
        &mut out,
        0xE0,
        &[b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0],
    )?;
    if let Some(exif) = &options.exif {
        let mut body = b"Exif\0\0".to_vec();
        body.extend_from_slice(exif);
        segment(&mut out, 0xE1, &body)?;
    }
    if let Some(profile) = &options.icc_profile {
        write_profile(&mut out, profile)?;
    }

    for (index, table) in tables.iter().take(table_count).enumerate() {
        let mut body = vec![index as u8];
        body.extend(ZIGZAG.iter().map(|&natural| table[natural] as u8));
        segment(&mut out, 0xDB, &body)?;
    }

    let mut body = vec![8];
    body.extend_from_slice(&height.to_be_bytes());
    body.extend_from_slice(&width.to_be_bytes());
    body.push(frame.components.len() as u8);
    for component in &frame.components {
        body.extend_from_slice(&[
            component.id,
            (component.across << 4) | component.down,
            component.table as u8,
        ]);
    }
    segment(
        &mut out,
        if options.progressive { 0xC2 } else { 0xC0 },
        &body,
    )?;

    let codes = CodeTables::standard();
    for index in 0..table_count {
        for (class, spec) in [(0u8, &codes.dc[index].spec), (1, &codes.ac[index].spec)] {
            let mut body = vec![(class << 4) | index as u8];
            body.extend_from_slice(&spec.counts);
            body.extend_from_slice(spec.symbols);
            segment(&mut out, 0xC4, &body)?;
        }
    }
    if options.restart_interval > 0 {
        segment(&mut out, 0xDD, &options.restart_interval.to_be_bytes())?;
    }

    let coder = Coder {
        frame: &frame,
        tables: &tables,
        codes,
        restart_interval: usize::from(options.restart_interval),
    };
    if options.progressive {
        let all: Vec<usize> = (0..frame.components.len()).collect();
        coder.scan(&mut out, &all, Band::First)?;
        for index in 0..frame.components.len() {
            coder.scan(&mut out, &[index], Band::Rest)?;
        }
    } else {
        let all: Vec<usize> = (0..frame.components.len()).collect();
        coder.scan(&mut out, &all, Band::All)?;
    }

    out.extend_from_slice(&[0xFF, 0xD9]); // end of image
    Ok(out)
}

/// Appends one marker segment: the marker, the length of what follows
/// (itself included), and the body.
fn segment(out: &mut Vec<u8>, marker: u8, body: &[u8]) -> Result<()> {
    let Ok(length) = u16::try_from(body.len() + 2) else {
        return Err(Error::invalid(
            "JPEG image",
            "",
            format!(
                "{} bytes do not fit in one segment, which holds at most 65533",
                body.len()
            ),
        ));
    };
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(body);
    Ok(())
}

/// Embeds a colour profile the way the ICC specifies for JPEG: in as many
/// APP2 segments as it takes, each numbered.
fn write_profile(out: &mut Vec<u8>, profile: &[u8]) -> Result<()> {
    const HEADER: &[u8] = b"ICC_PROFILE\0";
    // What is left of a segment after its length, the header and two
    // numbers.
    const ROOM: usize = 65_533 - HEADER.len() - 2;
    let chunks: Vec<&[u8]> = if profile.is_empty() {
        vec![profile]
    } else {
        profile.chunks(ROOM).collect()
    };
    let Ok(count) = u8::try_from(chunks.len()) else {
        return Err(Error::invalid(
            "JPEG image",
            "icc_profile",
            "is too large to embed",
        ));
    };
    for (index, chunk) in chunks.iter().enumerate() {
        let mut body = HEADER.to_vec();
        body.push(index as u8 + 1);
        body.push(count);
        body.extend_from_slice(chunk);
        segment(out, 0xE2, &body)?;
    }
    Ok(())
}

/// One channel of the picture as the file stores it.
struct Component {
    /// The number the file knows it by: 1 brightness, 2 and 3 colour.
    id: u8,
    /// How many blocks of it there are across one coded unit, and down one.
    across: u8,
    down: u8,
    /// Which quantization table and pair of Huffman tables it uses: 0 for
    /// brightness, 1 for colour.
    table: usize,
    width: usize,
    height: usize,
    samples: Vec<u8>,
}

impl Component {
    /// The 8 x 8 block whose top-left sample is `(8 * block_x, 8 * block_y)`,
    /// with 128 taken off each sample. Past the edge of the picture the last
    /// row and column are repeated.
    fn block(&self, block_x: usize, block_y: usize) -> [f64; 64] {
        let mut block = [0.0; 64];
        for y in 0..8 {
            let row = (block_y * 8 + y).min(self.height - 1) * self.width;
            for x in 0..8 {
                let column = (block_x * 8 + x).min(self.width - 1);
                block[y * 8 + x] = f64::from(self.samples[row + column]) - 128.0;
            }
        }
        block
    }

    /// How many blocks the component itself is wide and high, without the
    /// padding that fills up a coded unit.
    fn own_blocks(&self) -> (usize, usize) {
        (self.width.div_ceil(8), self.height.div_ceil(8))
    }
}

/// The picture split into the channels a JPEG stores.
struct Frame {
    components: Vec<Component>,
    /// How many coded units the picture is wide and high when its channels
    /// are interleaved.
    units_across: usize,
    units_down: usize,
}

impl Frame {
    fn new(pixels: &Pixels, subsampling: Subsampling) -> Self {
        let size = pixels.size();
        let (width, height) = (size.width as usize, size.height as usize);
        match pixels {
            Pixels::Gray(image) => Self {
                components: vec![Component {
                    id: 1,
                    across: 1,
                    down: 1,
                    table: 0,
                    width,
                    height,
                    samples: image.as_slice().to_vec(),
                }],
                units_across: width.div_ceil(8),
                units_down: height.div_ceil(8),
            },
            Pixels::Rgb(image) => {
                let mut luma = Vec::with_capacity(width * height);
                let mut blue = Vec::with_capacity(width * height);
                let mut red = Vec::with_capacity(width * height);
                for &[r, g, b] in image.as_slice() {
                    let [y, cb, cr] = to_ycbcr(r, g, b);
                    luma.push(y);
                    blue.push(cb);
                    red.push(cr);
                }
                let (across, down) = match subsampling {
                    Subsampling::None => (1, 1),
                    Subsampling::Horizontal => (2, 1),
                    Subsampling::Both => (2, 2),
                };
                let (chroma_width, chroma_height) = (width.div_ceil(across), height.div_ceil(down));
                let shrink = |plane: &[u8]| shrink(plane, width, height, across, down);
                let chroma = |id, samples| Component {
                    id,
                    across: 1,
                    down: 1,
                    table: 1,
                    width: chroma_width,
                    height: chroma_height,
                    samples,
                };
                Self {
                    components: vec![
                        Component {
                            id: 1,
                            across: across as u8,
                            down: down as u8,
                            table: 0,
                            width,
                            height,
                            samples: luma,
                        },
                        chroma(2, shrink(&blue)),
                        chroma(3, shrink(&red)),
                    ],
                    units_across: width.div_ceil(8 * across),
                    units_down: height.div_ceil(8 * down),
                }
            }
        }
    }
}

/// Red, green and blue as the brightness and two colour differences that a
/// JFIF file stores, each from 0 to 255.
fn to_ycbcr(r: u8, g: u8, b: u8) -> [u8; 3] {
    let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
    // The JFIF weights times 65 536, rounded, each row adding up exactly.
    const HALF: i32 = 1 << 15;
    const MIDDLE: i32 = 128 << 16;
    let y = (19_595 * r + 38_470 * g + 7_471 * b + HALF) >> 16;
    let cb = (-11_059 * r - 21_709 * g + 32_768 * b + MIDDLE + HALF) >> 16;
    let cr = (32_768 * r - 27_439 * g - 5_329 * b + MIDDLE + HALF) >> 16;
    [y, cb, cr].map(|value| value.clamp(0, 255) as u8)
}

/// A plane at `1 / across` of its width and `1 / down` of its height, each
/// new sample the rounded mean of the samples it replaces. At the right and
/// bottom edges the last sample is repeated to fill the group.
fn shrink(plane: &[u8], width: usize, height: usize, across: usize, down: usize) -> Vec<u8> {
    if across == 1 && down == 1 {
        return plane.to_vec();
    }
    let (new_width, new_height) = (width.div_ceil(across), height.div_ceil(down));
    let count = (across * down) as u32;
    let mut out = Vec::with_capacity(new_width * new_height);
    for new_y in 0..new_height {
        for new_x in 0..new_width {
            let mut sum = 0u32;
            for dy in 0..down {
                let y = (new_y * down + dy).min(height - 1);
                for dx in 0..across {
                    let x = (new_x * across + dx).min(width - 1);
                    sum += u32::from(plane[y * width + x]);
                }
            }
            out.push(((sum + count / 2) / count) as u8);
        }
    }
    out
}

/// The order in which a block's 64 coefficients are stored: entry `k` is the
/// position, counted row by row, of the `k`-th coefficient of the zigzag
/// that runs from the lowest frequency to the highest.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// The example quantization table for brightness of the standard's Annex K,
/// row by row.
const LUMINANCE_QUANTIZATION: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

/// The example quantization table for colour of the standard's Annex K, row
/// by row.
const CHROMINANCE_QUANTIZATION: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

/// An example table scaled for `quality` the way the Independent JPEG
/// Group's software does: unchanged at 50, all ones at 100, and growing
/// without limit towards 1, with every entry kept within one byte.
fn quantization_table(base: &[u16; 64], quality: u8) -> [u16; 64] {
    let quality = u32::from(quality.clamp(1, 100));
    let scale = if quality < 50 {
        5_000 / quality
    } else {
        200 - 2 * quality
    };
    base.map(|value| ((u32::from(value) * scale + 50) / 100).clamp(1, 255) as u16)
}

/// The transform's basis: `BASIS[u][x]` is the weight of sample `x` in
/// coefficient `u` of a row of eight, scaled so that applying it to the rows
/// and then to the columns gives the standard's coefficients.
fn basis() -> &'static [[f64; 8]; 8] {
    static BASIS: OnceLock<[[f64; 8]; 8]> = OnceLock::new();
    BASIS.get_or_init(|| {
        let mut basis = [[0.0; 8]; 8];
        for (u, row) in basis.iter_mut().enumerate() {
            // The standard's C(u) / 2: a square root, which is exact
            // everywhere, for the first row.
            let scale = if u == 0 { 0.5 / 2f64.sqrt() } else { 0.5 };
            for (x, weight) in row.iter_mut().enumerate() {
                let turns = ((2 * x + 1) * u) as f64 / 32.0;
                let (_, cosine) = math::sin_cos(turns * std::f64::consts::TAU);
                *weight = scale * cosine;
            }
        }
        basis
    })
}

/// The forward transform of the standard's section A.3.3 on one block: from
/// 64 samples, row by row, to 64 coefficients, row by row.
fn transform(block: &[f64; 64]) -> [f64; 64] {
    let basis = basis();
    let mut rows = [0.0; 64];
    for y in 0..8 {
        for u in 0..8 {
            let mut sum = 0.0;
            for x in 0..8 {
                sum += block[y * 8 + x] * basis[u][x];
            }
            rows[y * 8 + u] = sum;
        }
    }
    let mut out = [0.0; 64];
    for v in 0..8 {
        for u in 0..8 {
            let mut sum = 0.0;
            for y in 0..8 {
                sum += rows[y * 8 + u] * basis[v][y];
            }
            out[v * 8 + u] = sum;
        }
    }
    out
}

/// The standard's example Huffman tables: how many codes there are of each
/// length from 1 to 16 bits, and the symbols in order of code.
struct TableSpec {
    counts: [u8; 16],
    symbols: &'static [u8],
}

const DC_LUMINANCE: TableSpec = TableSpec {
    counts: [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
    symbols: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
};

const DC_CHROMINANCE: TableSpec = TableSpec {
    counts: [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0],
    symbols: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
};

const AC_LUMINANCE: TableSpec = TableSpec {
    counts: [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7D],
    symbols: &[
        0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61,
        0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52,
        0xD1, 0xF0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x25,
        0x26, 0x27, 0x28, 0x29, 0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45,
        0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64,
        0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x83,
        0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99,
        0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6,
        0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3,
        0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8,
        0xE9, 0xEA, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA,
    ],
};

const AC_CHROMINANCE: TableSpec = TableSpec {
    counts: [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77],
    symbols: &[
        0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61,
        0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xA1, 0xB1, 0xC1, 0x09, 0x23, 0x33,
        0x52, 0xF0, 0x15, 0x62, 0x72, 0xD1, 0x0A, 0x16, 0x24, 0x34, 0xE1, 0x25, 0xF1, 0x17, 0x18,
        0x19, 0x1A, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44,
        0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63,
        0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A,
        0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97,
        0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4,
        0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA,
        0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7,
        0xE8, 0xE9, 0xEA, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA,
    ],
};

/// A Huffman table ready for writing: for each symbol, its code and the
/// code's length in bits (0 for a symbol the table does not have).
struct Codes {
    spec: &'static TableSpec,
    code: [u16; 256],
    length: [u8; 256],
}

impl Codes {
    /// Assigns codes as the standard's Annex C does: in order of length,
    /// counting up, with a zero appended at each step to a longer length.
    fn new(spec: &'static TableSpec) -> Self {
        let mut codes = Self {
            spec,
            code: [0; 256],
            length: [0; 256],
        };
        let mut next = 0u32;
        let mut symbols = spec.symbols.iter();
        for (index, &count) in spec.counts.iter().enumerate() {
            for _ in 0..count {
                if let Some(&symbol) = symbols.next() {
                    codes.code[usize::from(symbol)] = next as u16;
                    codes.length[usize::from(symbol)] = index as u8 + 1;
                }
                next += 1;
            }
            next <<= 1;
        }
        codes
    }
}

/// The four example tables, brightness first.
struct CodeTables {
    dc: [Codes; 2],
    ac: [Codes; 2],
}

impl CodeTables {
    fn standard() -> &'static CodeTables {
        static TABLES: OnceLock<CodeTables> = OnceLock::new();
        TABLES.get_or_init(|| CodeTables {
            dc: [Codes::new(&DC_LUMINANCE), Codes::new(&DC_CHROMINANCE)],
            ac: [Codes::new(&AC_LUMINANCE), Codes::new(&AC_CHROMINANCE)],
        })
    }
}

/// The entropy-coded bits of one scan, with the byte stuffing the standard
/// asks for: a zero byte after every byte of all ones, so that data is never
/// mistaken for a marker.
struct BitWriter<'a> {
    out: &'a mut Vec<u8>,
    /// Bits not yet written, in the low end of the word.
    pending: u32,
    count: u32,
}

impl<'a> BitWriter<'a> {
    fn new(out: &'a mut Vec<u8>) -> Self {
        Self {
            out,
            pending: 0,
            count: 0,
        }
    }

    /// Writes the lowest `length` bits of `bits`, most significant first.
    /// `length` is at most 16.
    fn write(&mut self, bits: u32, length: u32) {
        self.pending = (self.pending << length) | (bits & ((1 << length) - 1));
        self.count += length;
        while self.count >= 8 {
            self.count -= 8;
            let byte = (self.pending >> self.count) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0);
            }
        }
    }

    fn symbol(&mut self, codes: &Codes, symbol: u8) {
        let length = codes.length[usize::from(symbol)];
        debug_assert!(length > 0, "symbol {symbol:#04x} has no code");
        self.write(
            u32::from(codes.code[usize::from(symbol)]),
            u32::from(length),
        );
    }

    /// Fills the last byte with ones, as the standard asks before a marker.
    fn finish(&mut self) {
        if self.count > 0 {
            let fill = 8 - self.count;
            self.write((1 << fill) - 1, fill);
        }
    }
}

/// How a coefficient is written after its Huffman-coded size: the size in
/// bits of its magnitude, and that many bits, which for a negative value are
/// those of the value less one.
fn magnitude(value: i32) -> (u8, u32) {
    let size = 32 - value.unsigned_abs().leading_zeros();
    let bits = if value < 0 {
        (value - 1) as u32
    } else {
        value as u32
    };
    (size as u8, bits & ((1u32 << size) - 1))
}

/// Which coefficients of a block a scan carries.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Band {
    /// All 64: the one scan of a baseline file.
    All,
    /// The first only (a progressive file's first scan).
    First,
    /// The other 63 (a progressive file's later scans, one per component).
    Rest,
}

/// What it takes to write the scans of one picture.
struct Coder<'a> {
    frame: &'a Frame,
    tables: &'a [[u16; 64]; 2],
    codes: &'static CodeTables,
    restart_interval: usize,
}

impl Coder<'_> {
    /// The quantized coefficients of one block, in zigzag order.
    fn coefficients(&self, component: &Component, block_x: usize, block_y: usize) -> [i32; 64] {
        let transformed = transform(&component.block(block_x, block_y));
        let table = &self.tables[component.table];
        let mut out = [0; 64];
        for (slot, &natural) in out.iter_mut().zip(&ZIGZAG) {
            // Rounded half away from zero, and kept within what the
            // example Huffman tables have sizes for.
            let quantized = (transformed[natural] / f64::from(table[natural])).round();
            *slot = (quantized as i32).clamp(-1_023, 1_023);
        }
        out
    }

    /// Writes one scan: its header, then every block of the components in
    /// `indices`.
    ///
    /// With more than one component the blocks are interleaved, one coded
    /// unit after another, and the picture is padded to whole units. With
    /// one, the standard has the scan carry that component's own blocks
    /// only, row by row.
    fn scan(&self, out: &mut Vec<u8>, indices: &[usize], band: Band) -> Result<()> {
        let (first, last) = match band {
            Band::All => (0, 63),
            Band::First => (0, 0),
            Band::Rest => (1, 63),
        };
        let mut header = vec![indices.len() as u8];
        for &index in indices {
            let component = &self.frame.components[index];
            let table = component.table as u8;
            header.extend_from_slice(&[component.id, (table << 4) | table]);
        }
        header.extend_from_slice(&[first, last, 0]);
        segment(out, 0xDA, &header)?;

        // The blocks of the scan, in the order they are written, grouped
        // into the units that restart markers count.
        let mut units: Vec<Vec<(usize, usize, usize)>> = Vec::new();
        if let [index] = *indices {
            let (across, down) = self.frame.components[index].own_blocks();
            for block_y in 0..down {
                for block_x in 0..across {
                    units.push(vec![(index, block_x, block_y)]);
                }
            }
        } else {
            for unit_y in 0..self.frame.units_down {
                for unit_x in 0..self.frame.units_across {
                    let mut unit = Vec::new();
                    for &index in indices {
                        let component = &self.frame.components[index];
                        let (across, down) =
                            (usize::from(component.across), usize::from(component.down));
                        for y in 0..down {
                            for x in 0..across {
                                unit.push((index, unit_x * across + x, unit_y * down + y));
                            }
                        }
                    }
                    units.push(unit);
                }
            }
        }

        let mut writer = BitWriter::new(out);
        let mut previous = vec![0i32; self.frame.components.len()];
        for (number, unit) in units.iter().enumerate() {
            if self.restart_interval > 0 && number > 0 && number % self.restart_interval == 0 {
                writer.finish();
                let marker = 0xD0 + ((number / self.restart_interval - 1) % 8) as u8;
                writer.out.extend_from_slice(&[0xFF, marker]);
                previous.fill(0);
            }
            for &(index, block_x, block_y) in unit {
                let component = &self.frame.components[index];
                let coefficients = self.coefficients(component, block_x, block_y);
                if band != Band::Rest {
                    let difference = coefficients[0] - previous[index];
                    previous[index] = coefficients[0];
                    let (size, bits) = magnitude(difference);
                    writer.symbol(&self.codes.dc[component.table], size);
                    writer.write(bits, u32::from(size));
                }
                if band != Band::First {
                    let codes = &self.codes.ac[component.table];
                    let mut zeros = 0u8;
                    for &value in &coefficients[1..] {
                        if value == 0 {
                            zeros += 1;
                            continue;
                        }
                        while zeros > 15 {
                            writer.symbol(codes, 0xF0); // sixteen zeros
                            zeros -= 16;
                        }
                        let (size, bits) = magnitude(value);
                        writer.symbol(codes, (zeros << 4) | size);
                        writer.write(bits, u32::from(size));
                        zeros = 0;
                    }
                    if zeros > 0 {
                        writer.symbol(codes, 0x00); // the rest of the block is zero
                    }
                }
            }
        }
        writer.finish();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::raster::{GrayImage, RgbImage};

    fn gray(width: u32, height: u32) -> Pixels {
        Pixels::Gray(
            GrayImage::from_fn(width, height, |x, y| ((x * 7 + y * 13) % 256) as u8).unwrap(),
        )
    }

    fn rgb(width: u32, height: u32) -> Pixels {
        Pixels::Rgb(
            RgbImage::from_fn(width, height, |x, y| {
                [
                    (x * 9 % 256) as u8,
                    (y * 5 % 256) as u8,
                    ((x + y) * 3 % 256) as u8,
                ]
            })
            .unwrap(),
        )
    }

    /// The segments of a file up to its first scan, as `(marker, body)`.
    fn segments(file: &[u8]) -> Vec<(u8, &[u8])> {
        assert_eq!(&file[..2], &[0xFF, 0xD8], "no start of image");
        let mut found = Vec::new();
        let mut at = 2;
        loop {
            assert_eq!(file[at], 0xFF, "no marker at byte {at}");
            let marker = file[at + 1];
            let length = usize::from(u16::from_be_bytes([file[at + 2], file[at + 3]]));
            found.push((marker, &file[at + 4..at + 2 + length]));
            at += 2 + length;
            if marker == 0xDA {
                return found;
            }
        }
    }

    fn markers(file: &[u8]) -> Vec<u8> {
        segments(file)
            .into_iter()
            .map(|(marker, _)| marker)
            .collect()
    }

    #[test]
    fn the_zigzag_visits_every_coefficient_once() {
        let mut seen = [false; 64];
        for &position in &ZIGZAG {
            assert!(!seen[position], "position {position} comes twice");
            seen[position] = true;
        }
        // It starts along the top row and ends in the far corner.
        assert_eq!(&ZIGZAG[..4], &[0, 1, 8, 16]);
        assert_eq!(ZIGZAG[63], 63);
        // Each step moves to a neighbour along an anti-diagonal or its end.
        for pair in ZIGZAG.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let diagonal = |p: usize| p / 8 + p % 8;
            assert!(diagonal(b) == diagonal(a) || diagonal(b) == diagonal(a) + 1);
        }
    }

    /// Whatever tables are written into a file, a reader can use them only if
    /// they are sound: every symbol the encoder writes has a code, no symbol
    /// is listed twice, and the lengths can be a prefix code.
    #[test]
    fn the_huffman_tables_are_complete_and_sound() {
        let tables = CodeTables::standard();
        for (name, codes, expected) in [
            (
                "DC brightness",
                &tables.dc[0],
                (0..=11u8).collect::<Vec<_>>(),
            ),
            ("DC colour", &tables.dc[1], (0..=11u8).collect::<Vec<_>>()),
            ("AC brightness", &tables.ac[0], ac_symbols()),
            ("AC colour", &tables.ac[1], ac_symbols()),
        ] {
            let spec = codes.spec;
            let total: usize = spec.counts.iter().map(|&count| usize::from(count)).sum();
            assert_eq!(
                total,
                spec.symbols.len(),
                "{name}: counts and symbols disagree"
            );

            let mut listed = spec.symbols.to_vec();
            listed.sort_unstable();
            assert_eq!(listed, expected, "{name}: the wrong set of symbols");

            // Kraft's inequality, strictly: a code of all ones is not
            // allowed, so the lengths must leave room.
            let used: u32 = spec
                .counts
                .iter()
                .enumerate()
                .map(|(index, &count)| u32::from(count) << (15 - index))
                .sum();
            assert!(used < 1 << 16, "{name}: too many short codes");

            // No code is the beginning of another.
            let assigned: Vec<(u16, u8)> = expected
                .iter()
                .map(|&symbol| {
                    (
                        codes.code[usize::from(symbol)],
                        codes.length[usize::from(symbol)],
                    )
                })
                .collect();
            for (index, &(code, length)) in assigned.iter().enumerate() {
                assert!((1..=16).contains(&length), "{name}: a symbol has no code");
                for &(other, other_length) in &assigned[index + 1..] {
                    let shorter = length.min(other_length);
                    assert_ne!(
                        code >> (length - shorter),
                        other >> (other_length - shorter),
                        "{name}: one code begins another"
                    );
                }
            }
        }
    }

    /// Every symbol a scan can contain for the coefficients after the
    /// first: a run of 0 to 15 zeros with a size of 1 to 10 bits, the end of
    /// the block, and sixteen zeros.
    fn ac_symbols() -> Vec<u8> {
        let mut symbols = vec![0x00, 0xF0];
        for zeros in 0..16u8 {
            for size in 1..=10u8 {
                symbols.push((zeros << 4) | size);
            }
        }
        symbols.sort_unstable();
        symbols
    }

    /// The first codes of the standard's table K.3, which any correct
    /// assignment reproduces.
    #[test]
    fn codes_are_assigned_as_the_standard_does() {
        let dc = &CodeTables::standard().dc[0];
        let code = |symbol: usize| (dc.code[symbol], dc.length[symbol]);
        assert_eq!(code(0), (0b00, 2));
        assert_eq!(code(1), (0b010, 3));
        assert_eq!(code(5), (0b110, 3));
        assert_eq!(code(6), (0b1110, 4));
        assert_eq!(code(11), (0b1_1111_1110, 9));
        // And of table K.5: the end of a block is 1010.
        let ac = &CodeTables::standard().ac[0];
        assert_eq!((ac.code[0x00], ac.length[0x00]), (0b1010, 4));
        assert_eq!((ac.code[0x01], ac.length[0x01]), (0b00, 2));
    }

    #[test]
    fn a_value_is_written_as_its_size_and_that_many_bits() {
        assert_eq!(magnitude(0), (0, 0));
        assert_eq!(magnitude(1), (1, 0b1));
        assert_eq!(magnitude(-1), (1, 0b0));
        assert_eq!(magnitude(2), (2, 0b10));
        assert_eq!(magnitude(-2), (2, 0b01));
        assert_eq!(magnitude(5), (3, 0b101));
        assert_eq!(magnitude(-5), (3, 0b010));
        assert_eq!(magnitude(1_023), (10, 0b11_1111_1111));
        assert_eq!(magnitude(-1_023), (10, 0));
        assert_eq!(magnitude(2_047), (11, 0b111_1111_1111));
    }

    #[test]
    fn quality_scales_the_tables() {
        assert_eq!(
            quantization_table(&LUMINANCE_QUANTIZATION, 50),
            LUMINANCE_QUANTIZATION
        );
        assert_eq!(quantization_table(&LUMINANCE_QUANTIZATION, 100), [1; 64]);
        let fine = quantization_table(&LUMINANCE_QUANTIZATION, 90);
        let coarse = quantization_table(&LUMINANCE_QUANTIZATION, 10);
        assert_eq!(fine[0], 3);
        assert_eq!(coarse[0], 80);
        // Every entry fits the one byte a baseline file gives it.
        assert!(
            quantization_table(&CHROMINANCE_QUANTIZATION, 1)
                .iter()
                .all(|&v| v == 255)
        );
        for quality in 1..=100 {
            for base in [&LUMINANCE_QUANTIZATION, &CHROMINANCE_QUANTIZATION] {
                assert!(
                    quantization_table(base, quality)
                        .iter()
                        .all(|&v| (1..=255).contains(&v))
                );
            }
        }
    }

    #[test]
    fn the_transform_keeps_the_energy_of_a_block() {
        // The basis is orthonormal: its rows have length one and are at
        // right angles to each other.
        let basis = basis();
        for u in 0..8 {
            for v in 0..8 {
                let dot: f64 = (0..8).map(|x| basis[u][x] * basis[v][x]).sum();
                let expected = if u == v { 1.0 } else { 0.0 };
                assert!((dot - expected).abs() < 1e-15, "rows {u} and {v}: {dot}");
            }
        }
        // A flat block is all in the first coefficient: eight times its
        // level.
        let flat = transform(&[10.0; 64]);
        assert!((flat[0] - 80.0).abs() < 1e-12);
        assert!(flat[1..].iter().all(|value| value.abs() < 1e-12));
        // A block that alternates along its rows is all in the highest
        // horizontal frequencies and in no vertical one.
        let mut stripes = [0.0; 64];
        for (index, value) in stripes.iter_mut().enumerate() {
            *value = if index % 2 == 0 { 50.0 } else { -50.0 };
        }
        let striped = transform(&stripes);
        assert!(striped[7].abs() > 100.0);
        assert!(striped[8..].iter().all(|value| value.abs() < 1e-9));
    }

    #[test]
    fn colour_is_converted_as_jfif_defines() {
        assert_eq!(to_ycbcr(0, 0, 0), [0, 128, 128]);
        assert_eq!(to_ycbcr(255, 255, 255), [255, 128, 128]);
        assert_eq!(to_ycbcr(128, 128, 128), [128, 128, 128]);
        assert_eq!(to_ycbcr(255, 0, 0), [76, 85, 255]);
        assert_eq!(to_ycbcr(0, 255, 0), [150, 44, 21]);
        assert_eq!(to_ycbcr(0, 0, 255), [29, 255, 107]);
    }

    #[test]
    fn shrinking_averages_and_repeats_the_edge() {
        // 3 x 3, halved both ways: the last column and row stand alone.
        let plane = [10, 20, 31, 30, 40, 51, 71, 81, 91];
        assert_eq!(shrink(&plane, 3, 3, 2, 2), [25, 41, 76, 91]);
        assert_eq!(shrink(&plane, 3, 3, 2, 1), [15, 31, 35, 51, 76, 91]);
        assert_eq!(shrink(&plane, 3, 3, 1, 1), plane);
    }

    #[test]
    fn a_file_has_the_segments_a_reader_expects() {
        let file = encode(&rgb(20, 12), &Options::default()).unwrap();
        assert_eq!(&file[file.len() - 2..], &[0xFF, 0xD9], "no end of image");
        assert_eq!(
            markers(&file),
            [0xE0, 0xDB, 0xDB, 0xC0, 0xC4, 0xC4, 0xC4, 0xC4, 0xDA]
        );
        let found = segments(&file);
        assert_eq!(&found[0].1[..5], b"JFIF\0");
        // The frame header: 8 bits, 12 high, 20 wide, three components, the
        // first with two blocks each way to a unit.
        assert_eq!(
            found[3].1,
            [8, 0, 12, 0, 20, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]
        );

        let grey = encode(&gray(20, 12), &Options::default()).unwrap();
        assert_eq!(markers(&grey), [0xE0, 0xDB, 0xC0, 0xC4, 0xC4, 0xDA]);
        assert_eq!(segments(&grey)[2].1, [8, 0, 12, 0, 20, 1, 1, 0x11, 0]);
    }

    #[test]
    fn subsampling_sets_the_sampling_factors() {
        for (subsampling, factors) in [
            (Subsampling::None, 0x11),
            (Subsampling::Horizontal, 0x21),
            (Subsampling::Both, 0x22),
        ] {
            let options = Options {
                subsampling,
                ..Options::default()
            };
            let file = encode(&rgb(17, 9), &options).unwrap();
            let frame = segments(&file)[3].1;
            assert_eq!(frame[7], factors, "{subsampling:?}");
        }
    }

    #[test]
    fn what_is_asked_for_is_embedded() {
        let options = Options {
            progressive: true,
            restart_interval: 4,
            exif: Some(exif_with_orientation(6)),
            icc_profile: Some(vec![7; 100]),
            ..Options::default()
        };
        let file = encode(&rgb(40, 24), &options).unwrap();
        let found = segments(&file);
        let marker_list: Vec<u8> = found.iter().map(|(marker, _)| *marker).collect();
        assert_eq!(
            marker_list,
            [
                0xE0, 0xE1, 0xE2, 0xDB, 0xDB, 0xC2, 0xC4, 0xC4, 0xC4, 0xC4, 0xDD, 0xDA
            ]
        );
        assert_eq!(&found[1].1[..6], b"Exif\0\0");
        assert_eq!(&found[1].1[6..], exif_with_orientation(6));
        assert_eq!(&found[2].1[..12], b"ICC_PROFILE\0");
        assert_eq!(&found[2].1[12..14], &[1, 1]);
        assert_eq!(&found[2].1[14..], &[7; 100]);
        assert_eq!(found[10].1, [0, 4]);
        // A progressive file has one scan for the first coefficients and
        // one per component for the rest: four in all.
        let scans = file.windows(2).filter(|pair| pair == &[0xFF, 0xDA]).count();
        assert_eq!(scans, 4);
        // Restart markers appear in the data, numbered from zero.
        assert!(file.windows(2).any(|pair| pair == [0xFF, 0xD0]));
    }

    #[test]
    fn a_large_profile_is_split_across_segments() {
        let options = Options {
            icc_profile: Some(vec![1; 150_000]),
            ..Options::default()
        };
        let file = encode(&gray(8, 8), &options).unwrap();
        let chunks: Vec<&[u8]> = segments(&file)
            .into_iter()
            .filter(|(marker, _)| *marker == 0xE2)
            .map(|(_, body)| body)
            .collect();
        assert_eq!(chunks.len(), 3);
        for (index, chunk) in chunks.iter().enumerate() {
            assert_eq!(&chunk[12..14], &[index as u8 + 1, 3]);
        }
        let total: usize = chunks.iter().map(|chunk| chunk.len() - 14).sum();
        assert_eq!(total, 150_000);
    }

    #[test]
    fn the_orientation_block_is_a_tiny_tiff() {
        let exif = exif_with_orientation(8);
        assert_eq!(exif.len(), 26);
        assert_eq!(&exif[..4], b"II*\0");
        assert_eq!(&exif[10..12], &[0x12, 0x01]);
        assert_eq!(&exif[18..20], &[8, 0]);
    }

    #[test]
    fn encoding_is_repeatable_and_quality_sets_the_size() {
        let picture = rgb(64, 48);
        let fine = encode(&picture, &Options::default()).unwrap();
        assert_eq!(fine, encode(&picture, &Options::default()).unwrap());
        let coarse = encode(
            &picture,
            &Options {
                quality: 20,
                ..Options::default()
            },
        )
        .unwrap();
        assert!(
            coarse.len() < fine.len(),
            "{} vs {}",
            coarse.len(),
            fine.len()
        );
        // A quality out of range is brought into it.
        let over = Options {
            quality: 200,
            ..Options::default()
        };
        let best = Options {
            quality: 100,
            ..Options::default()
        };
        assert_eq!(
            encode(&picture, &over).unwrap(),
            encode(&picture, &best).unwrap()
        );
    }

    #[test]
    fn data_never_looks_like_a_marker() {
        // Noise at the highest quality fills the data with every byte
        // value; each byte of all ones in it must be followed by a zero.
        let mut state = 1u32;
        let noise = Pixels::Gray(
            GrayImage::from_fn(64, 64, |_, _| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 24) as u8
            })
            .unwrap(),
        );
        let file = encode(
            &noise,
            &Options {
                quality: 100,
                ..Options::default()
            },
        )
        .unwrap();
        let start = file
            .windows(2)
            .position(|pair| pair == [0xFF, 0xDA])
            .unwrap();
        let length = usize::from(u16::from_be_bytes([file[start + 2], file[start + 3]]));
        let data = &file[start + 2 + length..file.len() - 2];
        assert!(data.len() > 4_000);
        let mut stuffed = 0;
        for pair in data.windows(2) {
            if pair[0] == 0xFF {
                assert_eq!(pair[1], 0, "a marker inside the data");
                stuffed += 1;
            }
        }
        assert!(
            stuffed > 0,
            "the test picture never produced a byte of all ones"
        );
    }

    #[test]
    fn a_picture_too_large_for_the_format_is_refused() {
        let wide = Pixels::Gray(GrayImage::new(65_536, 1, 0).unwrap());
        let error = encode(&wide, &Options::default()).unwrap_err();
        assert!(error.to_string().contains("65535"), "{error}");
        let exif = Options {
            exif: Some(vec![0; 70_000]),
            ..Options::default()
        };
        assert!(encode(&gray(8, 8), &exif).is_err());
    }
}
