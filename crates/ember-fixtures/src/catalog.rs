//! The catalog: every fixture kept under `testdata/fixtures`, with its ground
//! truth.
//!
//! A fixture's id is its path without the extension, `family/name`. The
//! first four families are the ones section 7 of the brief asks for; the
//! fifth came with subject isolation (brief section 4.2):
//!
//! - `shapes` — clean filled artwork for outline tracing: corners, curves,
//!   holes, thin features.
//! - `ramps` — tone for dithering: gradients, flat patches, a synthetic photo.
//! - `text` — lettering drawn with a pen, for centreline tracing.
//! - `paper` — a drawing "photographed" on paper, with shadow, noise and
//!   slant.
//! - `subject` — a photograph with a subject to tell from its background:
//!   on a busy background, with fine strands of hair, and at low contrast.
//!
//! Images that show artwork are drawn at [`PIXELS_PER_MM`], so one pixel is a
//! tenth of a millimetre, and [`Truth::art`] holds the exact artwork in
//! millimetres.
//!
//! Beside the fixtures, which are pictures kept as PNG, are a few
//! [`encoded_files`]: files kept as a camera writes them, for the tests
//! that read such files end to end.

use ember_core::error::{Error, Result};
use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::raster::{GrayImage, RgbImage};
use ember_core::vector::{Contour, Path, Point, VectorArt, VectorLayer};

use crate::font::text_strokes;
use crate::paper::{Lighting, Shot, photograph};
use crate::png_io::Pixels;
use crate::ramps::{self, Patch};
use crate::render::{RasterizeOptions, rasterize, to_gray};
use crate::rng::Rng;
use crate::shapes;

/// The scale of every fixture that shows artwork: pixels per millimetre.
pub const PIXELS_PER_MM: f64 = 10.0;

/// The bar widths and the gap widths in `shapes/thin-lines`, in millimetres,
/// left to right. The laser's spot is about 0.08 mm, so the last ones are
/// thinner than it can hold.
pub const THIN_FEATURES_MM: [f64; 5] = [0.8, 0.4, 0.2, 0.1, 0.05];

/// What is known for certain about a fixture, for a test to check a result
/// against.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Truth {
    /// The artwork the image was drawn from, in millimetres. Filled layers
    /// were filled; scored layers were drawn with a pen
    /// [`Truth::pen_width_mm`] wide, and are the true centrelines.
    pub art: Option<VectorArt>,
    /// The width of the pen that drew the scored layers of `art`.
    pub pen_width_mm: Option<f64>,
    /// The flat regions of a tone fixture and the grey level of each.
    pub patches: Vec<Patch>,
    /// Where the corners of the page are in the image, in pixels (top-left,
    /// top-right, bottom-right, bottom-left), when the page was photographed
    /// at an angle.
    pub page_corners: Option<[Point; 4]>,
    /// A box round the subject of a photograph, as a person would draw
    /// one: left, top, width and height, in fractions of the picture. The
    /// subject itself, pixel by pixel, is the [`crate::subject`] scene the
    /// fixture was drawn from, which its description names.
    pub subject_box: Option<[f64; 4]>,
}

/// One fixture: its image and what is known about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Fixture {
    /// The id, `family/name`; the image is at `testdata/fixtures/<id>.png`.
    pub id: &'static str,
    /// What the fixture shows and what it is for.
    pub description: &'static str,
    /// The image.
    pub pixels: Pixels,
    /// The ground truth.
    pub truth: Truth,
}

type Built = Result<(Pixels, Truth)>;

struct Entry {
    id: &'static str,
    description: &'static str,
    build: fn() -> Built,
}

const ENTRIES: &[Entry] = &[
    Entry {
        id: "shapes/disc",
        description: "A filled circle 18 mm across: the simplest curve to trace.",
        build: disc,
    },
    Entry {
        id: "shapes/ring",
        description: "A ring 20 mm across with a 12 mm hole: one shape with a hole in it.",
        build: ring,
    },
    Entry {
        id: "shapes/square",
        description: "A 16 mm square on the pixel grid: four right-angle corners, crisp edges.",
        build: square,
    },
    Entry {
        id: "shapes/rotated-square",
        description: "A 14 mm square turned 30 degrees: sharp corners with anti-aliased edges.",
        build: rotated_square,
    },
    Entry {
        id: "shapes/triangle",
        description: "An equilateral triangle: three 60-degree corners.",
        build: triangle,
    },
    Entry {
        id: "shapes/star",
        description: "A five-pointed star: five sharp tips and five inward corners.",
        build: star,
    },
    Entry {
        id: "shapes/rounded-rectangle",
        description: "An 18 x 12 mm rectangle with 3 mm round corners: straight runs meeting curves.",
        build: rounded_rectangle,
    },
    Entry {
        id: "shapes/blob",
        description: "A lopsided blob with no corners or straight edges: curve fitting alone.",
        build: blob,
    },
    Entry {
        id: "shapes/badge",
        description: "A logo-like badge: a ring round a star with a hole in it. Shapes nested three deep.",
        build: badge,
    },
    Entry {
        id: "shapes/thin-lines",
        description: "Bars 0.8 to 0.05 mm wide, and pairs of bars 0.8 to 0.05 mm apart: the minimum-feature check.",
        build: thin_lines,
    },
    Entry {
        id: "shapes/checkerboard",
        description: "An 8 x 8 board of 4 mm squares: a grid for checking warps.",
        build: checkerboard,
    },
    Entry {
        id: "shapes/logo-on-colour",
        description: "A navy logo on a cream background with blocky compression noise: clip art that is not black on white.",
        build: logo_on_colour,
    },
    Entry {
        id: "ramps/gradient",
        description: "A smooth ramp from black to white, left to right, through all 256 levels.",
        build: gradient,
    },
    Entry {
        id: "ramps/steps-16",
        description: "A step wedge of 16 flat bands from black to white.",
        build: steps_16,
    },
    Entry {
        id: "ramps/patches",
        description: "Flat patches at 0, 10, 25, 50, 75, 90 and 100 percent: mean tone per region.",
        build: patches,
    },
    Entry {
        id: "ramps/radial",
        description: "A radial ramp, white at the centre: shows up a dither with a preferred direction.",
        build: radial,
    },
    Entry {
        id: "ramps/photo",
        description: "A synthetic photograph: soft masses, a sweep of tone, a hard edge and grain.",
        build: photo,
    },
    Entry {
        id: "subject/figure",
        description: "A standing figure in a striped shirt in front of crowded shelves, some of what is on them in the figure's own colours (subject::figure, seed 1).",
        build: subject_figure,
    },
    Entry {
        id: "subject/portrait",
        description: "A head and shoulders that run off the bottom of the picture, with strands of hair standing out, in front of a background out of focus (subject::portrait, seed 1).",
        build: subject_portrait,
    },
    Entry {
        id: "subject/pale-dog",
        description: "A tan dog on a carpet of nearly its own colour: little contrast between the subject and what is behind it (subject::pale_dog, seed 1).",
        build: subject_pale_dog,
    },
    Entry {
        id: "text/block-caps",
        description: "ENGRAVING in 6.6 mm capitals drawn with a 1.2 mm pen.",
        build: block_caps,
    },
    Entry {
        id: "text/fine-print",
        description: "Every glyph of the fixture font in 3 mm capitals drawn with a 0.3 mm pen.",
        build: fine_print,
    },
    Entry {
        id: "paper/drawing-even",
        description: "A pen drawing on paper in even light, slightly soft, with a little noise.",
        build: drawing_even,
    },
    Entry {
        id: "paper/drawing-shadow",
        description: "The same drawing with a shadow falling across the page and a vignette.",
        build: drawing_shadow,
    },
    Entry {
        id: "paper/drawing-perspective",
        description: "The same drawing photographed at an angle, the page lying on a dark desk.",
        build: drawing_perspective,
    },
    Entry {
        id: "paper/pencil-faint",
        description: "The same drawing in faint pencil, soft and noisy: low contrast.",
        build: pencil_faint,
    },
];

/// A file kept in the fixtures folder as a camera writes it, rather than as
/// a picture in a PNG: what the command line's tests and the app's smoke
/// test open, to read the format end to end.
#[derive(Debug, Clone, Copy)]
pub struct EncodedFile {
    /// The path in the fixtures folder, with forward slashes.
    pub file: &'static str,
    /// What the file is, in a sentence.
    pub description: &'static str,
    /// Writes the file's bytes.
    pub build: fn() -> Result<Vec<u8>>,
}

const ENCODED_FILES: &[EncodedFile] = &[EncodedFile {
    file: "phone/photo.heic",
    description: "A colour photo, 288 x 384 upright, as an iPhone held upright writes it: HEIC, \
                  stored on its side in tiles, with a thumbnail, a depth map and a gain map.",
    build: phone_photo,
}];

/// The files kept as a camera writes them, in order.
pub fn encoded_files() -> &'static [EncodedFile] {
    ENCODED_FILES
}

fn phone_photo() -> Result<Vec<u8>> {
    let (width, height) = (288u32, 384u32);
    let grey = ramps::synthetic_photo(width, height, 5)?;
    // A warm cast across it and a cool one down it, as in a photo's colour.
    let photo = RgbImage::from_fn(width, height, |x, y| {
        let value = i32::from(grey[(x, y)]);
        let warm = (x * 40 / width) as i32;
        let cool = (y * 40 / height) as i32;
        [
            (value + warm - 10).clamp(0, 255) as u8,
            value.clamp(0, 255) as u8,
            (value + cool - 20).clamp(0, 255) as u8,
        ]
    })?;
    crate::heic::encode(&Pixels::Rgb(photo), &crate::heic::Options::iphone())
}

/// The ids of every fixture, in catalog order.
pub fn ids() -> Vec<&'static str> {
    ENTRIES.iter().map(|entry| entry.id).collect()
}

/// The description of the fixture `id`, or `None` if there is no such
/// fixture.
pub fn description(id: &str) -> Option<&'static str> {
    ENTRIES
        .iter()
        .find(|entry| entry.id == id)
        .map(|entry| entry.description)
}

/// Generates the fixture `id`. Fails if there is no such fixture.
pub fn build(id: &str) -> Result<Fixture> {
    let entry = ENTRIES.iter().find(|entry| entry.id == id).ok_or_else(|| {
        Error::invalid(
            "fixture",
            "id",
            format!("there is no fixture called {id:?}"),
        )
    })?;
    build_entry(entry)
}

/// Generates every fixture, in catalog order.
pub fn build_all() -> Result<Vec<Fixture>> {
    ENTRIES.iter().map(build_entry).collect()
}

fn build_entry(entry: &Entry) -> Result<Fixture> {
    let (pixels, truth) = (entry.build)()?;
    Ok(Fixture {
        id: entry.id,
        description: entry.description,
        pixels,
        truth,
    })
}

// ---- Helpers

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// Artwork with one filled layer.
fn filled(size_mm: Size, paths: Vec<Path>) -> VectorArt {
    let layer = VectorLayer {
        name: "Ink".to_owned(),
        operation: Operation::FillEngrave,
        paths,
    };
    VectorArt {
        size_mm,
        layers: vec![layer],
    }
}

/// Artwork with one scored layer, each contour a stroke of its own.
fn scored(size_mm: Size, contours: Vec<Contour>) -> VectorArt {
    let layer = VectorLayer {
        name: "Pen".to_owned(),
        operation: Operation::Score,
        paths: contours.into_iter().map(Path::from).collect(),
    };
    VectorArt {
        size_mm,
        layers: vec![layer],
    }
}

/// An open contour of straight lines through `points`.
fn polyline(points: &[Point]) -> Contour {
    let (first, rest) = points
        .split_first()
        .expect("a stroke has at least one point");
    rest.iter().fold(Contour::new(*first), |contour, &point| {
        contour.line_to(point)
    })
}

fn options(pen_width_mm: f64) -> RasterizeOptions {
    RasterizeOptions {
        pixels_per_mm: PIXELS_PER_MM,
        stroke_width_mm: pen_width_mm,
    }
}

/// Black ink on white paper, with nothing else done to it.
fn ink_on_white(art: &VectorArt, pen_width_mm: f64) -> Result<GrayImage> {
    let coverage = rasterize(art, options(pen_width_mm))?;
    Ok(to_gray(&coverage.map(|&cover| 1.0 - cover)))
}

/// A fixture of filled shapes on a page `width_mm` by `height_mm`.
fn shape_fixture(width_mm: f64, height_mm: f64, paths: Vec<Path>) -> Built {
    let art = filled(Size::new(width_mm, height_mm), paths);
    // Filled artwork has no strokes; the pen width is not used.
    let image = ink_on_white(&art, 0.1)?;
    Ok((
        image.into(),
        Truth {
            art: Some(art),
            ..Truth::default()
        },
    ))
}

/// A fixture of pen strokes on a page `width_mm` by `height_mm`.
fn pen_fixture(size_mm: Size, contours: Vec<Contour>, pen_width_mm: f64) -> Built {
    let art = scored(size_mm, contours);
    let image = ink_on_white(&art, pen_width_mm)?;
    let truth = Truth {
        art: Some(art),
        pen_width_mm: Some(pen_width_mm),
        ..Truth::default()
    };
    Ok((image.into(), truth))
}

/// The side of the square page most shape fixtures use, and its centre.
const SMALL_PAGE_MM: f64 = 25.6;
const SMALL_CENTRE: Point = Point::new(12.8, 12.8);

fn small(paths: Vec<Path>) -> Built {
    shape_fixture(SMALL_PAGE_MM, SMALL_PAGE_MM, paths)
}

// ---- Shapes

fn disc() -> Built {
    small(vec![shapes::circle(SMALL_CENTRE, 9.0).into()])
}

fn ring() -> Built {
    small(vec![Path::new(vec![
        shapes::circle(SMALL_CENTRE, 10.0),
        shapes::circle(SMALL_CENTRE, 6.0).reversed(),
    ])])
}

fn square() -> Built {
    small(vec![shapes::rectangle(4.8, 4.8, 16.0, 16.0).into()])
}

fn rotated_square() -> Built {
    let upright = shapes::rectangle(5.8, 5.8, 14.0, 14.0);
    small(vec![shapes::rotated(&upright, SMALL_CENTRE, 30.0).into()])
}

fn triangle() -> Built {
    small(vec![
        shapes::regular_polygon(pt(12.8, 14.4), 10.0, 3, -90.0).into(),
    ])
}

fn star() -> Built {
    small(vec![shapes::star(SMALL_CENTRE, 11.0, 4.6, 5, -90.0).into()])
}

fn rounded_rectangle() -> Built {
    small(vec![
        shapes::rounded_rectangle(3.8, 6.8, 18.0, 12.0, 3.0).into(),
    ])
}

fn blob() -> Built {
    small(vec![shapes::blob(SMALL_CENTRE, 9.5, 4).into()])
}

fn badge() -> Built {
    let centre = pt(25.6, 25.6);
    let band = Path::new(vec![
        shapes::circle(centre, 23.0),
        shapes::circle(centre, 19.0).reversed(),
    ]);
    let emblem = Path::new(vec![
        shapes::star(centre, 15.0, 6.5, 5, -90.0),
        shapes::circle(centre, 3.0).reversed(),
    ]);
    shape_fixture(51.2, 51.2, vec![band, emblem])
}

fn thin_lines() -> Built {
    let mut paths = Vec::new();
    for (index, &feature) in THIN_FEATURES_MM.iter().enumerate() {
        let column = index as f64;
        // Top row: one bar of each width.
        paths.push(shapes::rectangle(4.0 + 6.4 * column, 3.0, feature, 8.0).into());
        // Bottom row: two 2 mm bars with a gap of each width between them.
        let left = 3.0 + 6.8 * column;
        paths.push(shapes::rectangle(left, 14.5, 2.0, 8.0).into());
        paths.push(shapes::rectangle(left + 2.0 + feature, 14.5, 2.0, 8.0).into());
    }
    shape_fixture(38.4, 25.6, paths)
}

fn checkerboard() -> Built {
    let mut paths = Vec::new();
    for row in 0..8u32 {
        for column in 0..8u32 {
            if (row + column) % 2 == 0 {
                let (x, y) = (f64::from(column) * 4.0, f64::from(row) * 4.0);
                paths.push(shapes::rectangle(x, y, 4.0, 4.0).into());
            }
        }
    }
    shape_fixture(32.0, 32.0, paths)
}

fn logo_on_colour() -> Built {
    const CREAM: [f64; 3] = [244.0, 236.0, 214.0];
    const NAVY: [f64; 3] = [24.0, 32.0, 96.0];
    const BLOCK: u32 = 8;

    let band = Path::new(vec![
        shapes::circle(SMALL_CENTRE, 10.8),
        shapes::circle(SMALL_CENTRE, 8.8).reversed(),
    ]);
    let emblem = shapes::star(SMALL_CENTRE, 7.0, 3.0, 5, -90.0).into();
    let art = filled(Size::new(SMALL_PAGE_MM, SMALL_PAGE_MM), vec![band, emblem]);
    let coverage = rasterize(&art, options(0.1))?;

    // Compression noise: each 8 x 8 block is shifted a little as a whole, and
    // every pixel a little more on its own.
    let mut rng = Rng::new(12);
    let blocks_across = coverage.width().div_ceil(BLOCK);
    let blocks_down = coverage.height().div_ceil(BLOCK);
    let shifts: Vec<[f64; 3]> = (0..blocks_across * blocks_down)
        .map(|_| {
            [
                rng.range(-3.0, 3.0),
                rng.range(-3.0, 3.0),
                rng.range(-3.0, 3.0),
            ]
        })
        .collect();
    let image = RgbImage::from_fn(coverage.width(), coverage.height(), |x, y| {
        let cover = coverage[(x, y)];
        let shift = shifts[((y / BLOCK) * blocks_across + x / BLOCK) as usize];
        let mut pixel = [0u8; 3];
        let channels = CREAM.iter().zip(&NAVY).zip(&shift);
        for (value, ((&cream, &navy), &shift)) in pixel.iter_mut().zip(channels) {
            let clean = cream * (1.0 - cover) + navy * cover;
            let noisy = clean + shift + 1.2 * rng.normal();
            *value = (noisy.clamp(0.0, 255.0) + 0.5).floor() as u8;
        }
        pixel
    })?;
    Ok((
        image.into(),
        Truth {
            art: Some(art),
            ..Truth::default()
        },
    ))
}

// ---- Ramps

fn gradient() -> Built {
    Ok((ramps::gradient(1024, 64)?.into(), Truth::default()))
}

fn steps_16() -> Built {
    let (image, patches) = ramps::step_wedge(512, 64, 16)?;
    Ok((
        image.into(),
        Truth {
            patches,
            ..Truth::default()
        },
    ))
}

fn patches() -> Built {
    let (image, patches) = ramps::tone_patches(64, &[0, 10, 25, 50, 75, 90, 100])?;
    Ok((
        image.into(),
        Truth {
            patches,
            ..Truth::default()
        },
    ))
}

fn radial() -> Built {
    Ok((ramps::radial(256)?.into(), Truth::default()))
}

fn photo() -> Built {
    Ok((
        ramps::synthetic_photo(512, 384, 1)?.into(),
        Truth::default(),
    ))
}

// ---- Subjects

/// A photograph with a subject, and the box a person would draw round it.
fn subject_fixture(scene: crate::subject::Scene) -> Built {
    let truth = Truth {
        subject_box: Some(scene.region),
        ..Truth::default()
    };
    Ok((scene.picture.into(), truth))
}

fn subject_figure() -> Built {
    subject_fixture(crate::subject::figure(384, 512, 1)?)
}

fn subject_portrait() -> Built {
    subject_fixture(crate::subject::portrait(384, 512, 1)?)
}

fn subject_pale_dog() -> Built {
    subject_fixture(crate::subject::pale_dog(512, 384, 1)?)
}

// ---- Text

/// The page the text fixtures are set on.
const TEXT_PAGE_MM: Size = Size::new(64.0, 16.0);

/// The word on `text/block-caps`. Any word would do; it is not the product's
/// name, so that a change of name never touches the fixtures.
const BLOCK_CAPS_TEXT: &str = "ENGRAVING";

/// The lines of `text/fine-print`: between them, every glyph of the fixture
/// font.
const FINE_PRINT_LINES: [&str; 2] = ["ABCDEFGHIJKLMNOPQRS", "TUVWXYZ 0123456789-."];

fn lettering(lines: &[(&str, Point, f64)]) -> Result<Vec<Contour>> {
    let mut contours = Vec::new();
    for &(text, origin, cap_height) in lines {
        for stroke in text_strokes(text, origin, cap_height)? {
            contours.push(polyline(&stroke));
        }
    }
    Ok(contours)
}

fn block_caps() -> Built {
    pen_fixture(
        TEXT_PAGE_MM,
        lettering(&[(BLOCK_CAPS_TEXT, pt(5.6, 4.7), 6.6)])?,
        1.2,
    )
}

fn fine_print() -> Built {
    let lines = [
        (FINE_PRINT_LINES[0], pt(4.5, 3.5), 3.0),
        (FINE_PRINT_LINES[1], pt(4.5, 9.5), 3.0),
    ];
    pen_fixture(TEXT_PAGE_MM, lettering(&lines)?, 0.3)
}

// ---- Paper

/// The page of the paper fixtures: 48 x 36 mm, which is 480 x 360 pixels.
const PAPER_PAGE_MM: Size = Size::new(48.0, 36.0);
const PAPER_WIDTH_PX: u32 = 480;
const PAPER_HEIGHT_PX: u32 = 360;

/// The drawing on the paper fixtures: a word, a little house, a wavy line and
/// a sun. Straight strokes, closed strokes and true curves.
fn drawing() -> Result<VectorArt> {
    let mut contours = lettering(&[("HELLO", pt(5.0, 5.0), 6.0)])?;
    // The house: walls, roof and door.
    let walls = [pt(8.0, 18.0), pt(20.0, 18.0), pt(20.0, 30.0), pt(8.0, 30.0)];
    contours.push(Contour::polygon(&walls).expect("four corners make a polygon"));
    contours.push(polyline(&[pt(8.0, 18.0), pt(14.0, 12.0), pt(20.0, 18.0)]));
    contours.push(polyline(&[
        pt(12.5, 30.0),
        pt(12.5, 24.0),
        pt(15.5, 24.0),
        pt(15.5, 30.0),
    ]));
    // The wavy line.
    contours.push(Contour::new(pt(25.0, 27.0)).cubic_to(
        pt(29.0, 17.0),
        pt(35.0, 35.0),
        pt(42.0, 23.0),
    ));
    // The sun.
    contours.push(shapes::circle(pt(37.5, 9.5), 4.0));
    Ok(scored(PAPER_PAGE_MM, contours))
}

fn paper_fixture(pen_width_mm: f64, shot: Shot) -> Built {
    let art = drawing()?;
    let page = rasterize(&art, options(pen_width_mm))?;
    let photo = photograph(&page, &shot)?;
    let truth = Truth {
        art: Some(art),
        pen_width_mm: Some(pen_width_mm),
        page_corners: shot.corners,
        ..Truth::default()
    };
    Ok((photo.into(), truth))
}

/// A photo the size of the page, of pen on white paper; the fixtures vary it.
fn pen_shot(seed: u64) -> Shot {
    Shot {
        width: PAPER_WIDTH_PX,
        height: PAPER_HEIGHT_PX,
        paper: 0.93,
        ink: 0.18,
        desk: 0.22,
        lighting: Lighting::EVEN,
        blur_passes: 1,
        noise: 0.012,
        corners: None,
        seed,
    }
}

fn drawing_even() -> Built {
    paper_fixture(0.5, pen_shot(20))
}

fn drawing_shadow() -> Built {
    let lighting = Lighting {
        near: 1.0,
        far: 0.5,
        direction: pt(1.0, 0.6),
        vignette: 0.18,
    };
    paper_fixture(
        0.5,
        Shot {
            lighting,
            noise: 0.02,
            ..pen_shot(21)
        },
    )
}

fn drawing_perspective() -> Built {
    let corners = [
        pt(70.0, 40.0),
        pt(420.0, 62.0),
        pt(446.0, 318.0),
        pt(38.0, 300.0),
    ];
    let lighting = Lighting {
        near: 1.0,
        far: 0.7,
        direction: pt(-1.0, 1.0),
        vignette: 0.1,
    };
    paper_fixture(
        0.5,
        Shot {
            lighting,
            noise: 0.02,
            corners: Some(corners),
            ..pen_shot(22)
        },
    )
}

fn pencil_faint() -> Built {
    let lighting = Lighting {
        near: 1.0,
        far: 0.8,
        direction: pt(0.0, 1.0),
        vignette: 0.05,
    };
    let shot = Shot {
        paper: 0.88,
        ink: 0.55,
        lighting,
        blur_passes: 2,
        noise: 0.03,
        ..pen_shot(23)
    };
    paper_fixture(0.35, shot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::geometry::PixelSize;

    fn gray(id: &str) -> GrayImage {
        build(id)
            .unwrap()
            .pixels
            .as_gray()
            .unwrap_or_else(|| panic!("{id} is not grey"))
            .clone()
    }

    fn mean(image: &GrayImage, x: std::ops::Range<u32>, y: std::ops::Range<u32>) -> f64 {
        let mut sum = 0.0;
        let count = f64::from(x.len() as u32 * y.len() as u32);
        for row in y {
            for column in x.clone() {
                sum += f64::from(image[(column, row)]);
            }
        }
        sum / count
    }

    #[test]
    fn ids_are_unique_and_well_formed() {
        // No count is pinned here: a workstream may add a fixture.
        let ids = ids();
        for (index, id) in ids.iter().enumerate() {
            assert!(!ids[..index].contains(id), "{id} is listed twice");
            let (family, name) = id
                .split_once('/')
                .unwrap_or_else(|| panic!("{id} has no family"));
            assert!(
                ["shapes", "ramps", "subject", "text", "paper"].contains(&family),
                "{id}"
            );
            assert!(!name.is_empty(), "{id}");
            assert!(
                name.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "{id}"
            );
            assert!(description(id).unwrap().ends_with('.'), "{id}");
        }
        assert_eq!(description("shapes/no-such-thing"), None);
        assert!(build("shapes/no-such-thing").is_err());
    }

    #[test]
    fn every_family_is_present() {
        for family in ["shapes/", "ramps/", "subject/", "text/", "paper/"] {
            assert!(
                ids().iter().any(|id| id.starts_with(family)),
                "no {family} fixtures"
            );
        }
    }

    /// The same catalog entry always gives the same pixels. This is checked
    /// on every platform in CI, against the committed files, by
    /// `tests/committed.rs`.
    #[test]
    fn building_twice_gives_the_same_fixture() {
        for id in [
            "shapes/star",
            "shapes/logo-on-colour",
            "ramps/photo",
            "paper/drawing-perspective",
        ] {
            assert_eq!(build(id).unwrap(), build(id).unwrap(), "{id}");
        }
    }

    #[test]
    fn build_all_follows_the_catalog_order() {
        let built: Vec<&str> = build_all()
            .unwrap()
            .iter()
            .map(|fixture| fixture.id)
            .collect();
        assert_eq!(built, ids());
    }

    #[test]
    fn artwork_fixtures_match_their_truth_in_size_and_are_valid() {
        for fixture in build_all().unwrap() {
            let family = fixture.id.split('/').next().unwrap();
            let Some(art) = &fixture.truth.art else {
                assert!(
                    ["ramps", "subject"].contains(&family),
                    "{} has no artwork",
                    fixture.id
                );
                // A photograph with a subject says where the subject is.
                assert_eq!(
                    fixture.truth.subject_box.is_some(),
                    family == "subject",
                    "{}",
                    fixture.id
                );
                continue;
            };
            art.validate()
                .unwrap_or_else(|error| panic!("{}: {error}", fixture.id));
            let expected = PixelSize::new(
                (art.size_mm.width.get() * PIXELS_PER_MM).round() as u32,
                (art.size_mm.height.get() * PIXELS_PER_MM).round() as u32,
            );
            assert_eq!(fixture.pixels.size(), expected, "{}", fixture.id);
            // Everything drawn lies on the page.
            let bounds = art.bounds().unwrap();
            assert!(bounds.min.x >= 0.0 && bounds.min.y >= 0.0, "{}", fixture.id);
            assert!(bounds.max.x <= art.size_mm.width.get(), "{}", fixture.id);
            assert!(bounds.max.y <= art.size_mm.height.get(), "{}", fixture.id);
            // Pen fixtures say how wide the pen was; filled ones have none.
            let scored = art
                .layers
                .iter()
                .any(|layer| layer.operation == Operation::Score);
            assert_eq!(
                fixture.truth.pen_width_mm.is_some(),
                scored,
                "{}",
                fixture.id
            );
        }
    }

    #[test]
    fn filled_shapes_have_the_area_of_their_truth() {
        for id in [
            "shapes/disc",
            "shapes/ring",
            "shapes/square",
            "shapes/star",
            "shapes/blob",
        ] {
            let fixture = build(id).unwrap();
            let art = fixture.truth.art.as_ref().unwrap();
            let area_mm2: f64 = art.layers[0]
                .paths
                .iter()
                .flat_map(|path| &path.contours)
                .map(Contour::signed_area)
                .sum();
            let image = fixture.pixels.as_gray().unwrap();
            let ink_px: f64 = image
                .as_slice()
                .iter()
                .map(|&value| 1.0 - f64::from(value) / 255.0)
                .sum();
            let expected = area_mm2 * PIXELS_PER_MM * PIXELS_PER_MM;
            assert!(
                (ink_px - expected).abs() < expected * 0.005,
                "{id}: {ink_px} px of ink for {expected} px of shape"
            );
        }
    }

    #[test]
    fn the_square_is_crisp_and_the_rotated_one_is_not() {
        let square = gray("shapes/square");
        assert!(
            square
                .as_slice()
                .iter()
                .all(|&value| value == 0 || value == 255)
        );
        assert_eq!(square[(48, 48)], 0);
        assert_eq!(square[(47, 48)], 255);
        assert_eq!(square[(207, 207)], 0);
        assert_eq!(square[(208, 207)], 255);

        let rotated = gray("shapes/rotated-square");
        assert!(
            rotated
                .as_slice()
                .iter()
                .any(|&value| value > 0 && value < 255)
        );
    }

    #[test]
    fn the_ring_has_a_hole_and_the_badge_is_nested_three_deep() {
        let ring = gray("shapes/ring");
        assert_eq!(ring[(128, 128)], 255, "the hole");
        assert_eq!(ring[(128, 48)], 0, "the band");
        assert_eq!(ring[(4, 4)], 255, "outside");

        let badge = gray("shapes/badge");
        assert_eq!(badge[(256, 256)], 255, "the hole in the star");
        assert_eq!(badge[(256, 200)], 0, "the star");
        assert_eq!(badge[(256, 90)], 255, "between the star and the band");
        assert_eq!(badge[(256, 46)], 0, "the band");
        assert_eq!(badge[(8, 8)], 255, "outside");
    }

    #[test]
    fn thin_lines_get_thinner_and_the_last_is_under_a_pixel() {
        let image = gray("shapes/thin-lines");
        // Total ink across a row through the top bars: each bar's width.
        for (index, &feature) in THIN_FEATURES_MM.iter().enumerate() {
            let left = 40 + 64 * index as u32;
            let ink: f64 = (left - 2..left + 12)
                .map(|x| 1.0 - f64::from(image[(x, 70)]) / 255.0)
                .sum();
            assert!(
                (ink - feature * PIXELS_PER_MM).abs() < 0.01,
                "bar {feature} mm: {ink} px"
            );
        }
        // The thinnest bar is half a pixel: never fully black.
        assert_eq!(image[(296, 70)], 128);
        // The gaps between the bottom pairs: wide ones are white, the
        // narrowest is only a little lighter than the bars.
        assert_eq!(image[(54, 180)], 255, "the 0.8 mm gap");
        assert_eq!(image[(322, 180)], 128, "the 0.05 mm gap");
    }

    #[test]
    fn checkerboard_alternates() {
        let image = gray("shapes/checkerboard");
        assert_eq!(image.size(), PixelSize::new(320, 320));
        for row in 0..8u32 {
            for column in 0..8u32 {
                let expected = if (row + column) % 2 == 0 { 0 } else { 255 };
                assert_eq!(image[(column * 40 + 20, row * 40 + 20)], expected);
            }
        }
        assert!(
            image
                .as_slice()
                .iter()
                .all(|&value| value == 0 || value == 255)
        );
    }

    #[test]
    fn the_colour_logo_is_navy_on_cream_and_noisy() {
        let fixture = build("shapes/logo-on-colour").unwrap();
        let image = fixture.pixels.as_rgb().unwrap();
        let near = |pixel: [u8; 3], target: [i32; 3]| {
            pixel
                .iter()
                .zip(target)
                .all(|(&value, target)| (i32::from(value) - target).abs() <= 10)
        };
        assert!(
            near(image[(6, 6)], [244, 236, 214]),
            "background {:?}",
            image[(6, 6)]
        );
        assert!(
            near(image[(128, 112)], [24, 32, 96]),
            "star {:?}",
            image[(128, 112)]
        );
        // The background is not one flat colour.
        let corner: Vec<[u8; 3]> = (0..16).map(|x| image[(x, 3)]).collect();
        assert!(corner.iter().any(|&pixel| pixel != corner[0]));
    }

    #[test]
    fn ramps_carry_their_patches() {
        let steps = build("ramps/steps-16").unwrap();
        assert_eq!(steps.truth.patches.len(), 16);
        assert_eq!(steps.pixels.size(), PixelSize::new(512, 64));
        let patches = build("ramps/patches").unwrap();
        assert_eq!(patches.truth.patches.len(), 7);
        assert_eq!(patches.pixels.size(), PixelSize::new(448, 64));
        for fixture in [steps, patches] {
            let image = fixture.pixels.as_gray().unwrap();
            for patch in &fixture.truth.patches {
                let centre = (patch.x + patch.width / 2, patch.y + patch.height / 2);
                assert_eq!(image[centre], patch.value, "{}", fixture.id);
            }
        }
        assert_eq!(
            build("ramps/gradient").unwrap().pixels.size(),
            PixelSize::new(1024, 64)
        );
        assert_eq!(
            build("ramps/radial").unwrap().pixels.size(),
            PixelSize::new(256, 256)
        );
        assert_eq!(
            build("ramps/photo").unwrap().pixels.size(),
            PixelSize::new(512, 384)
        );
    }

    #[test]
    fn text_strokes_have_the_width_of_the_pen() {
        // The stem of the first letter, an E: a vertical stroke 12 pixels
        // wide whose centreline is at x = 5.6 mm.
        assert!(BLOCK_CAPS_TEXT.starts_with('E'));
        assert!(
            description("text/block-caps")
                .unwrap()
                .starts_with(BLOCK_CAPS_TEXT)
        );
        let image = gray("text/block-caps");
        let ink: f64 = (40..72)
            .map(|x| 1.0 - f64::from(image[(x, 100)]) / 255.0)
            .sum();
        assert!((ink - 12.0).abs() < 0.05, "{ink}");
        assert_eq!(image[(56, 100)], 0);
        assert_eq!(image[(20, 100)], 255);

        let fine = build("text/fine-print").unwrap();
        assert_eq!(fine.truth.pen_width_mm, Some(0.3));
        assert_eq!(fine.pixels.size(), PixelSize::new(640, 160));
    }

    #[test]
    fn fine_print_uses_every_glyph() {
        let lines = FINE_PRINT_LINES.concat();
        for character in crate::font::CHARACTERS.chars() {
            assert!(
                lines.contains(character),
                "{character:?} is not in the fine print"
            );
        }
    }

    #[test]
    fn paper_fixtures_share_one_drawing() {
        let even = build("paper/drawing-even").unwrap();
        let shadow = build("paper/drawing-shadow").unwrap();
        let slanted = build("paper/drawing-perspective").unwrap();
        assert_eq!(even.truth.art, shadow.truth.art);
        assert_eq!(even.truth.art, slanted.truth.art);
        assert_eq!(even.truth.page_corners, None);
        assert!(slanted.truth.page_corners.is_some());
        for fixture in [&even, &shadow, &slanted] {
            assert_eq!(
                fixture.pixels.size(),
                PixelSize::new(480, 360),
                "{}",
                fixture.id
            );
        }
    }

    #[test]
    fn even_light_is_even_and_the_shadow_is_not() {
        // Bare paper near the left and right edges, clear of the drawing.
        let even = gray("paper/drawing-even");
        let (left, right) = (
            mean(&even, 4..24, 150..210),
            mean(&even, 456..476, 150..210),
        );
        assert!((left - right).abs() < 2.0, "even: {left} vs {right}");
        assert!(left > 225.0, "paper should be nearly white, got {left}");

        let shadow = gray("paper/drawing-shadow");
        let (left, right) = (
            mean(&shadow, 4..24, 150..210),
            mean(&shadow, 456..476, 150..210),
        );
        assert!(left > right + 60.0, "shadow: {left} vs {right}");
    }

    #[test]
    fn the_pen_line_is_dark_and_the_pencil_line_is_faint() {
        // The left wall of the house is a vertical stroke centred on x = 8 mm.
        let pen = gray("paper/drawing-even");
        let paper = mean(&pen, 40..60, 220..260);
        let line = mean(&pen, 79..81, 220..260);
        assert!(paper - line > 150.0, "pen: paper {paper}, line {line}");

        let pencil = gray("paper/pencil-faint");
        let paper = mean(&pencil, 40..60, 220..260);
        let line = mean(&pencil, 79..81, 220..260);
        assert!(
            (20.0..90.0).contains(&(paper - line)),
            "pencil: paper {paper}, line {line}"
        );
    }

    #[test]
    fn the_slanted_page_lies_on_a_dark_desk() {
        let fixture = build("paper/drawing-perspective").unwrap();
        let image = fixture.pixels.as_gray().unwrap();
        let corners = fixture.truth.page_corners.unwrap();
        // The corners of the photo are desk.
        for (x, y) in [(3, 3), (476, 3), (3, 356), (476, 356)] {
            assert!(
                image[(x, y)] < 90,
                "desk at ({x}, {y}) is {}",
                image[(x, y)]
            );
        }
        // Just inside each page corner is paper, much lighter than the desk.
        let centre = pt(240.0, 180.0);
        for corner in corners {
            let inside = corner.lerp(centre, 0.08);
            let value = image[(inside.x as u32, inside.y as u32)];
            assert!(value > 140, "paper inside corner {corner:?} is {value}");
        }
    }
}
