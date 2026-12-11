//! A HEIC writer, for making test inputs.
//!
//! Emberline reads the photos an iPhone takes, and the repository holds no
//! third-party artwork (brief section 7), so the HEIC files its tests need
//! are made here from the fixtures' own pictures. They are built the way an
//! iPhone builds a photo, as far as a reader can tell: the picture is cut
//! into square tiles and reassembled by a `grid` item, stored as the camera
//! saw it with a rotation for showing it upright, and accompanied by a
//! thumbnail, a depth map, Apple's HDR gain map and an Exif block, any of
//! which a reader must leave alone. Each of those is an option, so a test
//! can make the plain case too.
//!
//! Written from ISO/IEC 23008-12 (HEIF, second edition) for the items and
//! their properties, ISO/IEC 14496-12 for the boxes, ISO/IEC 14496-15
//! clause 8.3.3 for the `hvcC` record, and ITU-T H.273 for the colour
//! description. The pictures themselves are coded by the crate's private
//! `hevc` module, in HEVC's PCM mode.
//!
//! Like every fixture, a file made here is the same on Windows, macOS and
//! Linux: the colour conversion is multiplication, addition and rounding.

use ember_core::error::{Error, Result};
use ember_core::raster::{GrayImage, Raster};

use crate::hevc::{self, BLOCK, Planes, Signal};
use crate::png_io::Pixels;

/// One of the transformative properties: what a reader does to the stored
/// picture, in order, to show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transform {
    /// `irot`: turn it anticlockwise this many quarter turns, 1 to 3.
    Rotate(u8),
    /// `imir`: mirror it.
    Mirror(Axis),
    /// `clap`: show only the middle, this many pixels in from every edge.
    /// The file stores a border of magenta round the picture, which a
    /// reader that applies the crop never shows.
    Crop(u32),
}

/// Which way `imir` mirrors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// About a vertical axis: left and right change places (axis 0).
    LeftRight,
    /// About a horizontal axis: top and bottom change places (axis 1).
    TopBottom,
}

/// How red, green and blue are turned into luma and chroma (ITU-T H.273
/// `MatrixCoefficients`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Matrix {
    /// BT.601, code 6: what phones use.
    Bt601,
    /// BT.709, code 1.
    Bt709,
}

impl Matrix {
    /// `(Kr, Kb)`.
    fn weights(self) -> (f64, f64) {
        match self {
            Matrix::Bt601 => (0.299, 0.114),
            Matrix::Bt709 => (0.2126, 0.0722),
        }
    }

    fn code(self) -> u8 {
        match self {
            Matrix::Bt601 => 6,
            Matrix::Bt709 => 1,
        }
    }
}

/// The colour description of the `nclx` box, which also decides how the
/// picture is converted to luma and chroma.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colour {
    /// H.273 `ColourPrimaries`: 1 for BT.709 and sRGB, 12 for Display P3.
    pub primaries: u16,
    /// H.273 `TransferCharacteristics`: 13 for the sRGB curve.
    pub transfer: u16,
    /// The matrix.
    pub matrix: Matrix,
    /// Full range, rather than the 16 to 235 of television.
    pub full_range: bool,
}

impl Colour {
    /// The same, as the HEVC stream states it.
    fn signal(self) -> Signal {
        Signal {
            primaries: u8::try_from(self.primaries).unwrap_or(2),
            transfer: u8::try_from(self.transfer).unwrap_or(2),
            matrix: self.matrix.code(),
            full_range: self.full_range,
        }
    }

    /// What an iPhone states: Display P3 with the sRGB curve, BT.601, full
    /// range.
    pub const IPHONE: Colour = Colour {
        primaries: 12,
        transfer: 13,
        matrix: Matrix::Bt601,
        full_range: true,
    };

    /// sRGB, with the conversion an iPhone uses.
    pub const SRGB: Colour = Colour {
        primaries: 1,
        transfer: 13,
        ..Colour::IPHONE
    };

    /// What readers assume of a file with no `nclx` box: BT.709 at limited
    /// range.
    pub const UNSTATED: Colour = Colour {
        primaries: 2,
        transfer: 2,
        matrix: Matrix::Bt709,
        full_range: false,
    };
}

/// What kind of HEIC to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Cut the picture into tiles this many pixels square, a multiple of
    /// 32, and assemble it with a `grid` item, as phones do (an iPhone's are
    /// 512). `None` codes it as one picture, which must then be an even
    /// number of pixels each way.
    pub tile_size: Option<u32>,
    /// 8, or 10 (Main 10, as an iPhone's HDR photos are).
    pub bit_depth: u8,
    /// What a reader is to do to show the picture, in order. The picture
    /// given to [`encode`] is what it should then see: the file stores it
    /// with these undone. A thumbnail is given the turns and mirrors, not a
    /// crop.
    pub transforms: Vec<Transform>,
    /// The colour description, and the conversion to luma and chroma.
    pub colour: Colour,
    /// Whether to write the `nclx` box. Without it a reader falls back on
    /// [`Colour::UNSTATED`], so give that as `colour`.
    pub nclx: bool,
    /// An ICC profile to embed in a second `colr` box, as an iPhone does.
    pub icc_profile: Option<Vec<u8>>,
    /// An Exif block, starting at its TIFF header.
    /// [`crate::jpeg::exif_with_orientation`] makes one.
    pub exif: Option<Vec<u8>>,
    /// An alpha plane, the size of the picture, as an auxiliary image.
    pub alpha: Option<GrayImage>,
    /// A thumbnail a quarter of the size, as phones write.
    pub thumbnail: bool,
    /// A depth map, as portrait photos carry.
    pub depth_map: bool,
    /// Apple's HDR gain map, as an iPhone's photos carry.
    pub gain_map: bool,
}

impl Default for Options {
    /// One 8-bit picture in sRGB, upright, with nothing else.
    fn default() -> Self {
        Options {
            tile_size: None,
            bit_depth: 8,
            transforms: Vec::new(),
            colour: Colour::SRGB,
            nclx: true,
            icc_profile: None,
            exif: None,
            alpha: None,
            thumbnail: false,
            depth_map: false,
            gain_map: false,
        }
    }
}

impl Options {
    /// A photo as an iPhone held upright saves it: in tiles (smaller than
    /// an iPhone's 512, to keep the files small), stored on its side with a
    /// quarter turn to stand it up, in Display P3, with an Exif block whose
    /// orientation tag says the same as the turn, a thumbnail, a depth map
    /// and a gain map. The ICC profile an iPhone also embeds is left to the
    /// caller.
    pub fn iphone() -> Self {
        Options {
            tile_size: Some(128),
            // Three quarter turns anticlockwise is one clockwise: Exif's
            // orientation 6.
            transforms: vec![Transform::Rotate(3)],
            colour: Colour::IPHONE,
            exif: Some(crate::jpeg::exif_with_orientation(6)),
            thumbnail: true,
            depth_map: true,
            gain_map: true,
            ..Options::default()
        }
    }
}

/// The auxiliary image types (`auxC`).
const ALPHA: &str = "urn:mpeg:hevc:2015:auxid:1";
const DEPTH: &str = "urn:mpeg:hevc:2015:auxid:2";
const GAIN_MAP: &str = "urn:com:apple:photo:2020:aux:hdrgainmap";

/// Encodes `pixels` as a HEIC file in memory.
pub fn encode(pixels: &Pixels, options: &Options) -> Result<Vec<u8>> {
    let invalid = |detail: String| Error::invalid("HEIC file", "", detail);
    if !matches!(options.bit_depth, 8 | 10) {
        return Err(invalid(format!("{} bits a sample", options.bit_depth)));
    }
    if let Some(tile) = options.tile_size
        && (tile == 0 || tile % BLOCK != 0)
    {
        return Err(invalid(format!("tiles of {tile}")));
    }
    if let Some(&Transform::Rotate(turns)) = options
        .transforms
        .iter()
        .find(|t| matches!(t, Transform::Rotate(turns) if !(1..=3).contains(turns)))
    {
        return Err(invalid(format!("{turns} quarter turns")));
    }

    let shown = match pixels {
        Pixels::Rgb(image) => image.clone(),
        Pixels::Gray(image) => {
            Raster::from_fn(image.width(), image.height(), |x, y| [image[(x, y)]; 3])?
        }
    };
    if let Some(alpha) = &options.alpha
        && alpha.size() != shown.size()
    {
        return Err(invalid(
            "the alpha plane is not the size of the picture".into(),
        ));
    }
    // The file holds the picture as it is before the transforms.
    let stored = undo(&shown, &options.transforms, [255, 0, 255])?;
    let (width, height) = (stored.width(), stored.height());

    let mut file = File::default();
    let depth = options.bit_depth;
    let primary = file.next_id();
    let mut primary_properties = Vec::new();

    match options.tile_size {
        Some(tile) => {
            let (across, down) = (width.div_ceil(tile), height.div_ceil(tile));
            if across > 256
                || down > 256
                || width > u32::from(u16::MAX)
                || height > u32::from(u16::MAX)
            {
                return Err(invalid(format!("{width} x {height} in tiles of {tile}")));
            }
            let mut grid = vec![0, 0, (down - 1) as u8, (across - 1) as u8];
            grid.extend_from_slice(&(width as u16).to_be_bytes());
            grid.extend_from_slice(&(height as u16).to_be_bytes());
            file.items.push(Item::new(primary, *b"grid", grid));
            let mut tiles = Vec::new();
            for row in 0..down {
                for column in 0..across {
                    let planes = colour_planes(
                        &stored,
                        (column * tile, row * tile),
                        (tile, tile),
                        depth,
                        options.colour,
                        options.nclx,
                    )?;
                    let id = file.next_id();
                    let mut item = file.picture(id, &planes, tile, tile, depth, 3)?;
                    item.hidden = true;
                    file.items.push(item);
                    tiles.push(id);
                }
            }
            file.refer(*b"dimg", primary, tiles);
            // A grid states its own size; a coded picture's comes with it.
            primary_properties.push(file.property(ispe(width, height)));
            primary_properties.push(file.property(pixi(3, depth)));
        }
        None => {
            let planes = colour_planes(
                &stored,
                (0, 0),
                (width, height),
                depth,
                options.colour,
                options.nclx,
            )?;
            let item = file.picture(primary, &planes, width, height, depth, 3)?;
            file.items.push(item);
        }
    }
    let colours = file.colours(options);
    primary_properties.extend(colours.iter().copied());
    let transforms = file.transforms(&options.transforms, (width, height));
    primary_properties.extend(transforms.iter().copied());
    let turns: Vec<Transform> = options
        .transforms
        .iter()
        .copied()
        .filter(|transform| !matches!(transform, Transform::Crop(_)))
        .collect();
    file.item(primary)?
        .properties
        .extend(primary_properties.iter().copied());

    if options.thumbnail {
        let (tw, th) = (even(width / 4), even(height / 4));
        let small = Raster::from_fn(tw, th, |x, y| {
            stored[(
                (x * width / tw).min(width - 1),
                (y * height / th).min(height - 1),
            )]
        })?;
        let planes = colour_planes(
            &small,
            (0, 0),
            (tw, th),
            depth,
            options.colour,
            options.nclx,
        )?;
        let id = file.next_id();
        let mut item = file.picture(id, &planes, tw, th, depth, 3)?;
        item.properties.extend(colours.iter().copied());
        let turns = file.transforms(&turns, (tw, th));
        item.properties.extend(turns);
        file.items.push(item);
        file.refer(*b"thmb", id, vec![primary]);
    }
    if let Some(alpha) = &options.alpha {
        let stored_alpha = undo(alpha, &options.transforms, 0)?;
        file.auxiliary(primary, &stored_alpha, ALPHA)?;
    }
    if options.depth_map {
        // Near in the middle, far at the edges.
        let (dw, dh) = (even(width / 4), even(height / 4));
        let map = Raster::from_fn(dw, dh, |x, y| {
            let dx = x.abs_diff(dw / 2) * 255 / dw.max(1);
            let dy = y.abs_diff(dh / 2) * 255 / dh.max(1);
            (dx + dy).min(255) as u8
        })?;
        file.auxiliary(primary, &map, DEPTH)?;
    }
    if options.gain_map {
        let (gw, gh) = (even(width / 4), even(height / 4));
        let map = Raster::from_fn(gw, gh, |x, _| (x * 255 / gw.max(1)) as u8)?;
        file.auxiliary(primary, &map, GAIN_MAP)?;
    }
    if let Some(exif) = &options.exif {
        let id = file.next_id();
        let mut data = vec![0; 4]; // the TIFF header starts straight after
        data.extend_from_slice(exif);
        file.items.push(Item::new(id, *b"Exif", data));
        file.refer(*b"cdsc", id, vec![primary]);
    }

    let brand = if depth == 8 { *b"heic" } else { *b"heix" };
    file.write(primary, brand)
}

/// An even number of pixels, at least two.
fn even(pixels: u32) -> u32 {
    (pixels & !1).max(2)
}

/// `picture` with `transforms` undone: what to store so that a reader that
/// applies them sees `picture`. A crop is undone by a border of `fill`.
fn undo<P: Copy>(picture: &Raster<P>, transforms: &[Transform], fill: P) -> Result<Raster<P>> {
    let mut picture = picture.clone();
    for transform in transforms.iter().rev() {
        picture = match *transform {
            Transform::Rotate(turns) => {
                let mut turned = picture;
                for _ in 0..(4 - turns) % 4 {
                    turned = turn_anticlockwise(&turned)?;
                }
                turned
            }
            Transform::Mirror(axis) => mirror(&picture, axis)?,
            Transform::Crop(border) => {
                let (width, height) = (picture.width(), picture.height());
                Raster::from_fn(width + 2 * border, height + 2 * border, |x, y| {
                    let inside = (border..border + width).contains(&x)
                        && (border..border + height).contains(&y);
                    if inside {
                        picture[(x - border, y - border)]
                    } else {
                        fill
                    }
                })?
            }
        };
    }
    Ok(picture)
}

/// A quarter turn anticlockwise: the top row becomes the left column.
fn turn_anticlockwise<P: Copy>(picture: &Raster<P>) -> Result<Raster<P>> {
    let (width, height) = (picture.width(), picture.height());
    Raster::from_fn(height, width, |x, y| picture[(width - 1 - y, x)])
}

fn mirror<P: Copy>(picture: &Raster<P>, axis: Axis) -> Result<Raster<P>> {
    let (width, height) = (picture.width(), picture.height());
    Raster::from_fn(width, height, |x, y| match axis {
        Axis::LeftRight => picture[(width - 1 - x, y)],
        Axis::TopBottom => picture[(x, height - 1 - y)],
    })
}

/// The `size` region of `picture` at `origin` as luma and chroma, coded
/// whole blocks large. What lies beyond the picture repeats its last row
/// and column, as encoders pad.
fn colour_planes(
    picture: &Raster<[u8; 3]>,
    origin: (u32, u32),
    size: (u32, u32),
    depth: u8,
    colour: Colour,
    stated: bool,
) -> Result<Planes> {
    let (coded_width, coded_height) = (
        size.0.next_multiple_of(BLOCK),
        size.1.next_multiple_of(BLOCK),
    );
    let (kr, kb) = colour.matrix.weights();
    let top = f64::from((1u32 << depth) - 1);
    let mid = f64::from(1u32 << (depth - 1));
    let scale = f64::from(1u32 << (depth - 8));
    let quantize = |value: f64| value.round().clamp(0.0, top) as u16;
    let luma = |e: f64| {
        quantize(if colour.full_range {
            e * top
        } else {
            (219.0 * e + 16.0) * scale
        })
    };
    let chroma = |e: f64| {
        quantize(if colour.full_range {
            e * top + mid
        } else {
            (224.0 * e + 128.0) * scale
        })
    };
    // E'Y, E'PB and E'PR of every coded sample (H.273, equations 38 to 40).
    let signal = |x: u32, y: u32| {
        let px = (origin.0 + x).min(picture.width() - 1);
        let py = (origin.1 + y).min(picture.height() - 1);
        let [r, g, b] = picture[(px, py)].map(|v| f64::from(v) / 255.0);
        let ey = kr * r + (1.0 - kr - kb) * g + kb * b;
        (
            ey,
            (b - ey) / (2.0 * (1.0 - kb)),
            (r - ey) / (2.0 * (1.0 - kr)),
        )
    };
    let mut planes = Planes {
        width: coded_width,
        height: coded_height,
        bit_depth: depth,
        y: Vec::with_capacity((coded_width * coded_height) as usize),
        cb: Vec::with_capacity((coded_width * coded_height / 4) as usize),
        cr: Vec::with_capacity((coded_width * coded_height / 4) as usize),
        signal: stated.then(|| colour.signal()),
    };
    for y in 0..coded_height {
        for x in 0..coded_width {
            planes.y.push(luma(signal(x, y).0));
        }
    }
    // Chroma at half the size each way: the mean of each two by two.
    for y in (0..coded_height).step_by(2) {
        for x in (0..coded_width).step_by(2) {
            let (mut pb, mut pr) = (0.0, 0.0);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (_, b, r) = signal(x + dx, y + dy);
                pb += b;
                pr += r;
            }
            planes.cb.push(chroma(pb / 4.0));
            planes.cr.push(chroma(pr / 4.0));
        }
    }
    Ok(planes)
}

/// A plane of single values, an alpha plane or a map, as a picture whose
/// luma is the values and whose chroma is neutral: 4:2:0, so that it stays
/// within the Main profile, as monochrome would not.
fn value_planes(values: &GrayImage) -> Planes {
    let (width, height) = (
        values.width().next_multiple_of(BLOCK),
        values.height().next_multiple_of(BLOCK),
    );
    let mut y = Vec::with_capacity((width * height) as usize);
    for row in 0..height {
        for column in 0..width {
            let (px, py) = (column.min(values.width() - 1), row.min(values.height() - 1));
            y.push(u16::from(values[(px, py)]));
        }
    }
    let quarter = (width * height / 4) as usize;
    Planes {
        width,
        height,
        bit_depth: 8,
        y,
        cb: vec![128; quarter],
        cr: vec![128; quarter],
        signal: None,
    }
}

/// An item and its properties.
#[derive(Debug)]
struct Item {
    id: u16,
    kind: [u8; 4],
    hidden: bool,
    data: Vec<u8>,
    /// Indices into the property container, from 1, and whether each is
    /// essential.
    properties: Vec<(u8, bool)>,
}

impl Item {
    fn new(id: u16, kind: [u8; 4], data: Vec<u8>) -> Self {
        Item {
            id,
            kind,
            hidden: false,
            data,
            properties: Vec::new(),
        }
    }
}

/// A file being put together.
#[derive(Debug, Default)]
struct File {
    items: Vec<Item>,
    /// The property boxes, each once.
    properties: Vec<Vec<u8>>,
    /// `(type, from, to)`.
    references: Vec<([u8; 4], u16, Vec<u16>)>,
}

impl File {
    fn next_id(&self) -> u16 {
        self.items.len() as u16 + 1
    }

    fn item(&mut self, id: u16) -> Result<&mut Item> {
        self.items
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or_else(|| Error::invalid("HEIC file", "", format!("no item {id}")))
    }

    /// The index of a property box, adding it if it is new. Properties that
    /// change what is shown are essential (ISO/IEC 23008-12, 6.5.1).
    fn property(&mut self, bytes: Vec<u8>) -> (u8, bool) {
        let essential = matches!(&bytes[4..8], b"hvcC" | b"irot" | b"imir" | b"clap");
        let index = match self.properties.iter().position(|known| *known == bytes) {
            Some(index) => index,
            None => {
                self.properties.push(bytes);
                self.properties.len() - 1
            }
        };
        (index as u8 + 1, essential)
    }

    fn refer(&mut self, kind: [u8; 4], from: u16, to: Vec<u16>) {
        self.references.push((kind, from, to));
    }

    /// An `hvc1` item holding `planes`, with its `hvcC`, `ispe` and `pixi`.
    fn picture(
        &mut self,
        id: u16,
        planes: &Planes,
        width: u32,
        height: u32,
        depth: u8,
        channels: u8,
    ) -> Result<Item> {
        let coded = hevc::encode(planes, width, height)?;
        let mut data = (coded.slice.len() as u32).to_be_bytes().to_vec();
        data.extend_from_slice(&coded.slice);
        let mut item = Item::new(id, *b"hvc1", data);
        item.properties.push(self.property(hvcc(&coded, depth)));
        item.properties.push(self.property(ispe(width, height)));
        item.properties.push(self.property(pixi(channels, depth)));
        Ok(item)
    }

    /// An auxiliary image of `kind` for `primary`, holding `values`.
    fn auxiliary(&mut self, primary: u16, values: &GrayImage, kind: &str) -> Result<()> {
        let id = self.next_id();
        let planes = value_planes(values);
        let mut item = self.picture(id, &planes, values.width(), values.height(), 8, 1)?;
        let mut aux = kind.as_bytes().to_vec();
        aux.push(0);
        item.properties
            .push(self.property(full_box(*b"auxC", 0, &aux)));
        self.items.push(item);
        self.refer(*b"auxl", id, vec![primary]);
        Ok(())
    }

    /// The `colr` properties `options` asks for.
    fn colours(&mut self, options: &Options) -> Vec<(u8, bool)> {
        let mut colours = Vec::new();
        if let Some(profile) = &options.icc_profile {
            let mut body = b"prof".to_vec();
            body.extend_from_slice(profile);
            colours.push(self.property(plain_box(*b"colr", &body)));
        }
        if options.nclx {
            let colour = options.colour;
            let mut body = b"nclx".to_vec();
            for code in [
                colour.primaries,
                colour.transfer,
                u16::from(colour.matrix.code()),
            ] {
                body.extend_from_slice(&code.to_be_bytes());
            }
            body.push(if colour.full_range { 0x80 } else { 0 });
            colours.push(self.property(plain_box(*b"colr", &body)));
        }
        colours
    }

    /// The `irot`, `imir` and `clap` properties for `transforms`, in their
    /// order, for a stored picture of `size`.
    fn transforms(&mut self, transforms: &[Transform], size: (u32, u32)) -> Vec<(u8, bool)> {
        let (mut width, mut height) = size;
        transforms
            .iter()
            .map(|transform| {
                self.property(match *transform {
                    Transform::Rotate(turns) => {
                        if turns % 2 == 1 {
                            (width, height) = (height, width);
                        }
                        plain_box(*b"irot", &[turns & 3])
                    }
                    Transform::Mirror(Axis::LeftRight) => plain_box(*b"imir", &[0]),
                    Transform::Mirror(Axis::TopBottom) => plain_box(*b"imir", &[1]),
                    Transform::Crop(border) => {
                        // The clean aperture: its size, and where its centre
                        // lies from the picture's, as fractions; centred.
                        (width, height) = (width - 2 * border, height - 2 * border);
                        let mut body = Vec::new();
                        for value in [width, 1, height, 1, 0, 1, 0, 1] {
                            body.extend_from_slice(&value.to_be_bytes());
                        }
                        plain_box(*b"clap", &body)
                    }
                })
            })
            .collect()
    }

    /// The whole file: `ftyp`, `meta`, and `mdat` with every item's data.
    fn write(&self, primary: u16, brand: [u8; 4]) -> Result<Vec<u8>> {
        let mut ftyp_body = brand.to_vec();
        ftyp_body.extend_from_slice(&0u32.to_be_bytes());
        ftyp_body.extend_from_slice(b"mif1");
        ftyp_body.extend_from_slice(&brand);
        let ftyp = plain_box(*b"ftyp", &ftyp_body);
        // The item locations are file offsets, which depend on the size of
        // `meta`; that size does not depend on them.
        let length = self.meta(primary, 0)?.len();
        let data_start = ftyp.len() + length + 8;
        let meta = self.meta(primary, data_start)?;
        let mut data = Vec::new();
        for item in &self.items {
            data.extend_from_slice(&item.data);
        }
        let mut file = ftyp;
        file.extend_from_slice(&meta);
        file.extend_from_slice(&plain_box(*b"mdat", &data));
        Ok(file)
    }

    fn meta(&self, primary: u16, data_start: usize) -> Result<Vec<u8>> {
        let mut hdlr = vec![0; 4];
        hdlr.extend_from_slice(b"pict");
        hdlr.extend_from_slice(&[0; 13]); // reserved, and an empty name
        let url = full_box_flags(*b"url ", 0, 1, &[]); // flag 1: the data is in this file
        let mut dref = 1u32.to_be_bytes().to_vec();
        dref.extend_from_slice(&url);
        let dinf = plain_box(*b"dinf", &full_box(*b"dref", 0, &dref));

        let mut iinf = (self.items.len() as u16).to_be_bytes().to_vec();
        for item in &self.items {
            let mut infe = item.id.to_be_bytes().to_vec();
            infe.extend_from_slice(&[0, 0]); // item_protection_index
            infe.extend_from_slice(&item.kind);
            infe.push(0); // an empty name
            iinf.extend_from_slice(&full_box_flags(*b"infe", 2, u32::from(item.hidden), &infe));
        }

        let mut iref = Vec::new();
        for (kind, from, to) in &self.references {
            let mut body = from.to_be_bytes().to_vec();
            body.extend_from_slice(&(to.len() as u16).to_be_bytes());
            for id in to {
                body.extend_from_slice(&id.to_be_bytes());
            }
            iref.extend_from_slice(&plain_box(*kind, &body));
        }

        let mut ipco = Vec::new();
        for property in &self.properties {
            ipco.extend_from_slice(property);
        }
        let mut ipma = (self
            .items
            .iter()
            .filter(|i| !i.properties.is_empty())
            .count() as u32)
            .to_be_bytes()
            .to_vec();
        for item in self.items.iter().filter(|i| !i.properties.is_empty()) {
            ipma.extend_from_slice(&item.id.to_be_bytes());
            ipma.push(item.properties.len() as u8);
            for &(index, essential) in &item.properties {
                ipma.push(index | if essential { 0x80 } else { 0 });
            }
        }
        let mut iprp = plain_box(*b"ipco", &ipco);
        iprp.extend_from_slice(&full_box(*b"ipma", 0, &ipma));

        // Version 0: four-byte offsets and lengths, no base offset.
        let mut iloc = vec![0x44, 0x00];
        iloc.extend_from_slice(&(self.items.len() as u16).to_be_bytes());
        let mut offset = data_start;
        for item in &self.items {
            iloc.extend_from_slice(&item.id.to_be_bytes());
            iloc.extend_from_slice(&[0, 0]); // data_reference_index: this file
            iloc.extend_from_slice(&1u16.to_be_bytes()); // one extent
            let start = u32::try_from(offset)
                .map_err(|_| Error::invalid("HEIC file", "", "larger than 4 GB"))?;
            iloc.extend_from_slice(&start.to_be_bytes());
            iloc.extend_from_slice(&(item.data.len() as u32).to_be_bytes());
            offset += item.data.len();
        }

        let mut body = full_box(*b"hdlr", 0, &hdlr);
        body.extend_from_slice(&dinf);
        body.extend_from_slice(&full_box(*b"pitm", 0, &primary.to_be_bytes()));
        body.extend_from_slice(&full_box(*b"iinf", 0, &iinf));
        if !iref.is_empty() {
            body.extend_from_slice(&full_box(*b"iref", 0, &iref));
        }
        body.extend_from_slice(&plain_box(*b"iprp", &iprp));
        body.extend_from_slice(&full_box(*b"iloc", 0, &iloc));
        Ok(full_box(*b"meta", 0, &body))
    }
}

/// A box: its size, its type, its contents.
fn plain_box(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut bytes = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    bytes.extend_from_slice(&kind);
    bytes.extend_from_slice(body);
    bytes
}

/// A full box: a box whose contents begin with a version and flags.
fn full_box(kind: [u8; 4], version: u8, body: &[u8]) -> Vec<u8> {
    full_box_flags(kind, version, 0, body)
}

fn full_box_flags(kind: [u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
    let mut contents = ((u32::from(version) << 24) | (flags & 0x00FF_FFFF))
        .to_be_bytes()
        .to_vec();
    contents.extend_from_slice(body);
    plain_box(kind, &contents)
}

/// `ispe`: the size of the picture an item shows, before any transform.
fn ispe(width: u32, height: u32) -> Vec<u8> {
    let mut body = width.to_be_bytes().to_vec();
    body.extend_from_slice(&height.to_be_bytes());
    full_box(*b"ispe", 0, &body)
}

/// `pixi`: the bits of each channel.
fn pixi(channels: u8, depth: u8) -> Vec<u8> {
    let mut body = vec![channels];
    body.extend(std::iter::repeat_n(depth, usize::from(channels)));
    full_box(*b"pixi", 0, &body)
}

/// `hvcC`: the decoder configuration record, with the parameter sets.
fn hvcc(coded: &hevc::Coded, depth: u8) -> Vec<u8> {
    let profile = coded.profile;
    let mut body = vec![1, profile.idc]; // version; space 0, Main tier
    body.extend_from_slice(&profile.compatibility.to_be_bytes());
    body.extend_from_slice(&hevc::Profile::CONSTRAINTS);
    body.push(profile.level);
    body.extend_from_slice(&[0xF0, 0x00]); // min_spatial_segmentation_idc 0
    body.push(0xFC); // parallelismType 0
    body.push(0xFC | 1); // chroma_format_idc: 4:2:0
    body.push(0xF8 | (depth - 8)); // bit_depth_luma_minus8
    body.push(0xF8 | (depth - 8)); // bit_depth_chroma_minus8
    body.extend_from_slice(&[0, 0]); // avgFrameRate
    // constantFrameRate 0, one temporal layer, nested, four-byte lengths.
    body.push(0b0000_1111);
    body.push(3); // three arrays: VPS, SPS, PPS
    for (unit_type, unit) in [(32u8, &coded.vps), (33, &coded.sps), (34, &coded.pps)] {
        body.push(0x80 | unit_type); // array_completeness
        body.extend_from_slice(&1u16.to_be_bytes());
        body.extend_from_slice(&(unit.len() as u16).to_be_bytes());
        body.extend_from_slice(unit);
    }
    plain_box(*b"hvcC", &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32) -> Pixels {
        Pixels::Rgb(
            Raster::from_fn(width, height, |x, y| [(x * 7) as u8, (y * 5) as u8, 128]).unwrap(),
        )
    }

    /// The four-character types of the boxes at the top of `file`.
    fn top_level(file: &[u8]) -> Vec<String> {
        let mut kinds = Vec::new();
        let mut at = 0;
        while at + 8 <= file.len() {
            let size = u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
            kinds.push(String::from_utf8_lossy(&file[at + 4..at + 8]).into_owned());
            at += size;
        }
        assert_eq!(at, file.len(), "the boxes run past the end or stop short");
        kinds
    }

    #[test]
    fn a_file_is_ftyp_meta_and_mdat() {
        let file = encode(&picture(64, 48), &Options::default()).unwrap();
        assert_eq!(top_level(&file), ["ftyp", "meta", "mdat"]);
        assert_eq!(&file[8..12], b"heic");
        let iphone = encode(&picture(200, 150), &Options::iphone()).unwrap();
        assert_eq!(top_level(&iphone), ["ftyp", "meta", "mdat"]);
        let deep = Options {
            bit_depth: 10,
            ..Options::default()
        };
        assert_eq!(&encode(&picture(64, 48), &deep).unwrap()[8..12], b"heix");
    }

    #[test]
    fn the_same_picture_makes_the_same_file() {
        let options = Options::iphone();
        assert_eq!(
            encode(&picture(100, 60), &options).unwrap(),
            encode(&picture(100, 60), &options).unwrap()
        );
    }

    #[test]
    fn undoing_the_transforms_and_doing_them_again_gives_the_picture_back() {
        let shown = Raster::from_fn(5, 3, |x, y| (y * 5 + x) as u8).unwrap();
        // What a reader does: each transform in order.
        let apply = |mut picture: Raster<u8>, transforms: &[Transform]| {
            for transform in transforms {
                picture = match *transform {
                    Transform::Rotate(turns) => {
                        for _ in 0..turns {
                            picture = turn_anticlockwise(&picture).unwrap();
                        }
                        picture
                    }
                    Transform::Mirror(axis) => mirror(&picture, axis).unwrap(),
                    Transform::Crop(_) => unreachable!("not among these"),
                };
            }
            picture
        };
        for transforms in [
            vec![Transform::Rotate(1)],
            vec![Transform::Rotate(3), Transform::Mirror(Axis::LeftRight)],
            vec![Transform::Mirror(Axis::TopBottom), Transform::Rotate(1)],
        ] {
            let stored = undo(&shown, &transforms, 0).unwrap();
            assert_eq!(apply(stored, &transforms), shown, "{transforms:?}");
        }
        // A quarter turn anticlockwise takes the top-right corner to the
        // top left.
        let turned = turn_anticlockwise(&shown).unwrap();
        assert_eq!((turned.width(), turned.height()), (3, 5));
        assert_eq!(turned[(0, 0)], shown[(4, 0)]);
    }

    #[test]
    fn what_cannot_be_written_is_refused() {
        let odd = encode(&picture(63, 48), &Options::default());
        assert!(odd.is_err(), "one picture of an odd width");
        let tiled = Options {
            tile_size: Some(64),
            ..Options::default()
        };
        assert!(
            encode(&picture(63, 47), &tiled).is_ok(),
            "a grid crops to any size"
        );
        let bad_tiles = Options {
            tile_size: Some(48),
            ..Options::default()
        };
        assert!(encode(&picture(64, 48), &bad_tiles).is_err());
        let bad_turn = Options {
            transforms: vec![Transform::Rotate(4)],
            ..Options::default()
        };
        assert!(encode(&picture(64, 48), &bad_turn).is_err());
        let bad_depth = Options {
            bit_depth: 12,
            ..Options::default()
        };
        assert!(encode(&picture(64, 48), &bad_depth).is_err());
    }
}
