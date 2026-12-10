//! Flattening: taking uneven light out of a photograph of a page, and the
//! page's own tone with it (brief section 4.1, "background removal and
//! flattening").
//!
//! A page photographed under a lamp is brighter on one side than the other,
//! and its corners are darker than its middle. No one level then divides ink
//! from paper: the paper in shadow is as dark as a pencil line in the light.
//! Flattening measures how bright the bare background is everywhere and
//! divides it out, after which the automatic threshold finds the drawing.
//!
//! # How
//!
//! Light that falls unevenly *multiplies* what the page reflects, so the
//! work is done in linear light ([`Source::light`]), where a division undoes
//! it exactly.
//!
//! 1. The picture is cut into square tiles. In each, the tone of the
//!    background is read off as the tone that three quarters of the tile's
//!    pixels are no lighter than (for dark ink; a quarter, for light ink).
//!    Lines of ink cover little of a tile, so they do not move it; the
//!    background must show in at least a quarter of every tile.
//! 2. Between the middles of the tiles the background is taken to change
//!    steadily, which gives a tone for the background at every pixel.
//! 3. Every pixel is divided by its background. For dark ink the paper
//!    becomes white, whatever tone it had; for light ink the ground keeps
//!    its average tone and is made even.
//!
//! 4. A photograph taken in poor light is grainy, and grain on a faint
//!    pencil line makes a ragged edge that no curve follows. The grain is
//!    measured, from how much neighbouring pixels differ, and compared with
//!    how far the ink stands out from the background; where it is too much
//!    the picture is blurred just enough to bring it down
//!    ([`FlattenOptions::smooth_px`]). A clean picture is not blurred at
//!    all.
//!
//! This is the estimate-and-divide that document scanners use; the only
//! choice made here is to read the background as a quantile of a tile
//! instead of a blurred maximum, because a maximum follows the sensor's
//! noise upwards and a quantile does not.
//!
//! # What it is not for
//!
//! An area of solid ink that fills more than three quarters of a tile is
//! taken for background and comes out hollow, as with the adaptive
//! threshold: use larger tiles for filled artwork. A page lying on a desk
//! should be straightened first ([`crate::page`]), or the desk is flattened
//! as if it were paper.

use serde::{Deserialize, Serialize};

use ember_core::error::{Problems, Result};
use ember_core::raster::{LinearImage, Raster};

use crate::source::{Ink, Lightness, Source, encode};
use crate::threshold::otsu;

/// How a picture is flattened.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlattenOptions {
    /// The side of a tile, in pixels. It should be several times the width
    /// of the widest line, and small beside the page: the light is taken to
    /// change steadily across one.
    pub tile_px: u32,
    /// How much the flattened picture is blurred to quieten its grain: the
    /// standard deviation of a Gaussian blur, in pixels. `None` chooses
    /// from the picture, and chooses none for a clean one; zero never
    /// blurs.
    pub smooth_px: Option<f64>,
}

impl FlattenOptions {
    /// Tiles suited to a picture of `width` by `height` pixels: an eighth of
    /// its shorter side, and between 16 and 256 pixels.
    pub fn for_picture(width: u32, height: u32) -> Self {
        Self {
            tile_px: (width.min(height) / 8).clamp(16, 256),
            smooth_px: None,
        }
    }

    fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        problems.require(self.tile_px >= 2, "tile_px", "must be at least 2");
        if let Some(smooth) = self.smooth_px {
            problems.require(
                (0.0..=MAX_SMOOTH_PX).contains(&smooth),
                "smooth_px",
                format!("must be between 0 and {MAX_SMOOTH_PX}"),
            );
        }
        problems.finish("flatten options")
    }
}

/// What flattening found.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FlattenReport {
    /// The side of a tile, in pixels.
    pub tile_px: u32,
    /// The background where it was brightest, in linear light from 0 to 1.
    pub brightest: f64,
    /// The background where it was darkest.
    pub darkest: f64,
    /// The grain of the flattened picture before any blur: the standard
    /// deviation of its noise, on the scale of lightness from 0 to 1.
    pub noise: f64,
    /// The blur that was applied, as the standard deviation of a Gaussian
    /// in pixels; zero for none.
    pub smooth_px: f64,
}

impl FlattenReport {
    /// How even the light was: the darkest background as a share of the
    /// brightest, 1 for perfectly even light. A picture with a black
    /// background throughout counts as even.
    pub fn evenness(&self) -> f64 {
        if self.brightest > 0.0 {
            self.darkest / self.brightest
        } else {
            1.0
        }
    }
}

/// A flattened picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Flattened {
    /// The picture in even light, ready to be thresholded.
    pub source: Source,
    /// What was found on the way.
    pub report: FlattenReport,
}

/// The share of a tile's pixels that are no lighter than its background,
/// for dark ink; for light ink, the share that are no darker is the same.
const BACKGROUND_SHARE: f64 = 0.75;

/// The most a pixel is ever brightened. Where the background is black there
/// is no light to measure, and dividing by it would only make noise.
const MAX_GAIN: f32 = 16.0;

/// The most a picture is ever blurred, as the standard deviation of a
/// Gaussian in pixels. Beyond this a fine line is blurred away with the
/// grain.
pub const MAX_SMOOTH_PX: f64 = 2.0;

/// How many times its grain the ink should stand out from the background
/// by, once blurred, for its edge to be followed cleanly. Measured on the
/// paper fixtures: a pen drawing in even light stands out 60 times and needs
/// nothing; a faint pencil line stands out 10 times and comes back ragged.
const WANTED_CONTRAST_TO_NOISE: f64 = 40.0;

/// A blur weaker than this does nothing worth its cost.
const LEAST_SMOOTH_PX: f64 = 0.3;

/// Takes the uneven light out of `source`.
pub fn flatten(source: &Source, options: &FlattenOptions) -> Result<Flattened> {
    options.validate()?;
    let light = source.light();
    let tiles = Tiles::of(light, options.tile_px, source.ink());
    let (mut brightest, mut darkest) = (f32::NEG_INFINITY, f32::INFINITY);
    for &tone in &tiles.tones {
        brightest = brightest.max(tone);
        darkest = darkest.min(tone);
    }
    // What the background is brought to: white for paper, and for a dark
    // ground its own average tone.
    let target = match source.ink() {
        Ink::Dark => 1.0,
        Ink::Light => tiles.tones.iter().sum::<f32>() / tiles.tones.len() as f32,
    };

    let (width, height) = (light.width() as usize, light.height() as usize);
    let across: Vec<Between> = (0..width)
        .map(|x| Between::of(&tiles.middles_x, x))
        .collect();
    let mut flat = Vec::with_capacity(width * height);
    for (y, row) in light.rows().enumerate() {
        let down = Between::of(&tiles.middles_y, y);
        let upper = &tiles.tones[down.first * tiles.across..][..tiles.across];
        let lower = &tiles.tones[down.second * tiles.across..][..tiles.across];
        for (&value, between) in row.iter().zip(&across) {
            let top = between.blend(upper[between.first], upper[between.second]);
            let bottom = between.blend(lower[between.first], lower[between.second]);
            let background = down.blend(top, bottom);
            // Written so that a background of nothing, or less (which a
            // steady change carried past the last tile can give), is the
            // most gain and not a division by zero.
            let gain = if background * MAX_GAIN > target {
                target / background
            } else if target > 0.0 {
                MAX_GAIN
            } else {
                1.0
            };
            let flattened = value * gain;
            // A value that is not a number stays black, as everywhere.
            flat.push(if flattened > 0.0 {
                flattened.min(1.0)
            } else {
                0.0
            });
        }
    }
    let flat: LinearImage = Raster::from_vec(light.width(), light.height(), flat)
        .expect("a flattened picture has the size of the picture it came from");
    let mut flat = Source::from_light(flat, source.ink());

    let lightness = flat.lightness();
    let noise = noise_of(&lightness);
    let smooth_px = options
        .smooth_px
        .unwrap_or_else(|| smoothing_for(&lightness, f64::from(encode(target)), noise));
    if smooth_px > 0.0 {
        flat = Source::from_light(blur(flat.light(), smooth_px), source.ink());
    }
    Ok(Flattened {
        source: flat,
        report: FlattenReport {
            tile_px: options.tile_px,
            brightest: f64::from(brightest.clamp(0.0, 1.0)),
            darkest: f64::from(darkest.clamp(0.0, 1.0)),
            noise,
            smooth_px,
        },
    })
}

/// The grain of a picture: the standard deviation of its noise, taken from
/// how much pixels side by side differ. The middle one of those differences
/// is used, which the few pairs that straddle an edge of the artwork do not
/// move; for noise that follows the normal curve it is 0.954 of the standard
/// deviation of one pixel.
fn noise_of(lightness: &Lightness) -> f64 {
    // At most about a million pairs, taken evenly from the whole picture.
    let values = lightness.as_slice();
    let stride = (values.len() / 1_000_000).max(1);
    let width = lightness.width() as usize;
    let mut differences: Vec<f32> = (0..values.len())
        .step_by(stride)
        .filter(|index| index % width + 1 < width)
        .map(|index| (values[index + 1] - values[index]).abs())
        .collect();
    if differences.is_empty() {
        return 0.0;
    }
    let middle = differences.len() / 2;
    let (_, &mut median, _) = differences.select_nth_unstable_by(middle, f32::total_cmp);
    // The middle absolute difference of two normal values of deviation s
    // is 0.6745 * sqrt(2) * s.
    f64::from(median) / (0.674_5 * std::f64::consts::SQRT_2)
}

/// The blur that brings the grain of a flattened picture down to what its
/// contrast can bear, or zero if it is there already. `ground` is the
/// lightness of the background.
fn smoothing_for(lightness: &Lightness, ground: f64, noise: f64) -> f64 {
    if noise <= 0.0 {
        return 0.0;
    }
    // The automatic level lies half-way between ink and background, so the
    // two are twice as far apart as the level is from the background.
    let contrast = 2.0 * (ground - otsu(lightness)).abs();
    let wanted = WANTED_CONTRAST_TO_NOISE * noise / contrast.max(f64::MIN_POSITIVE);
    if wanted <= 1.0 {
        return 0.0;
    }
    // A Gaussian blur of deviation s divides the deviation of white noise
    // by 2 * s * sqrt(pi).
    let smooth = wanted / (2.0 * std::f64::consts::PI.sqrt());
    if smooth < LEAST_SMOOTH_PX {
        0.0
    } else {
        smooth.min(MAX_SMOOTH_PX)
    }
}

/// A Gaussian blur of deviation `sigma` pixels, along rows and then down
/// columns. Beyond the picture's edge its outermost pixels repeat.
fn blur(plane: &LinearImage, sigma: f64) -> LinearImage {
    let reach = (3.0 * sigma).ceil().max(1.0) as usize;
    let mut weights: Vec<f32> = (0..=2 * reach)
        .map(|index| {
            let offset = index as f64 - reach as f64;
            libm::exp(-offset * offset / (2.0 * sigma * sigma)) as f32
        })
        .collect();
    let total: f32 = weights.iter().sum();
    for weight in &mut weights {
        *weight /= total;
    }

    let (width, height) = (plane.width() as usize, plane.height() as usize);
    // One line with its ends repeated, so that the sum needs no tests.
    let blur_line = |line: &mut [f32], padded: &mut Vec<f32>| {
        let (first, last) = (line[0], line[line.len() - 1]);
        padded.clear();
        padded.extend(std::iter::repeat_n(first, reach));
        padded.extend_from_slice(line);
        padded.extend(std::iter::repeat_n(last, reach));
        for (out, window) in line.iter_mut().zip(padded.windows(2 * reach + 1)) {
            *out = window.iter().zip(&weights).map(|(v, w)| v * w).sum();
        }
    };
    let mut values = plane.as_slice().to_vec();
    let mut padded = Vec::with_capacity(width.max(height) + 2 * reach);
    for row in values.chunks_exact_mut(width) {
        blur_line(row, &mut padded);
    }
    let mut column = vec![0.0f32; height];
    for x in 0..width {
        for (y, value) in column.iter_mut().enumerate() {
            *value = values[y * width + x];
        }
        blur_line(&mut column, &mut padded);
        for (y, &value) in column.iter().enumerate() {
            values[y * width + x] = value;
        }
    }
    Raster::from_vec(plane.width(), plane.height(), values)
        .expect("a blurred picture has the size of the picture it came from")
}

/// The tone of the background in each tile of a picture.
struct Tiles {
    /// Tiles in a row.
    across: usize,
    /// The tone of each tile, row by row.
    tones: Vec<f32>,
    /// Where the middle of each column of tiles is, in pixels from the
    /// picture's left edge, and of each row from its top.
    middles_x: Vec<f32>,
    middles_y: Vec<f32>,
}

/// Where `count` tiles covering `length` pixels begin and end: as near to
/// equal as whole pixels allow, with no sliver left over at the end.
fn tile_edges(length: usize, tile: usize) -> Vec<usize> {
    let count = length.div_ceil(tile).max(1);
    (0..=count).map(|index| index * length / count).collect()
}

fn middles(edges: &[usize]) -> Vec<f32> {
    edges
        .windows(2)
        .map(|pair| (pair[0] + pair[1]) as f32 / 2.0)
        .collect()
}

impl Tiles {
    fn of(light: &LinearImage, tile_px: u32, ink: Ink) -> Self {
        let edges_x = tile_edges(light.width() as usize, tile_px as usize);
        let edges_y = tile_edges(light.height() as usize, tile_px as usize);
        let share = match ink {
            Ink::Dark => BACKGROUND_SHARE,
            Ink::Light => 1.0 - BACKGROUND_SHARE,
        };
        let mut tones = Vec::with_capacity((edges_x.len() - 1) * (edges_y.len() - 1));
        let mut values: Vec<f32> = Vec::new();
        for rows in edges_y.windows(2) {
            for columns in edges_x.windows(2) {
                values.clear();
                for y in rows[0]..rows[1] {
                    values.extend_from_slice(&light.row(y as u32)[columns[0]..columns[1]]);
                }
                // The value that `share` of the tile is no greater than. A
                // total order, so that a value that is not a number has a
                // place and the result is the same everywhere.
                let index = ((values.len() - 1) as f64 * share).round() as usize;
                let (_, &mut tone, _) = values.select_nth_unstable_by(index, f32::total_cmp);
                tones.push(if tone.is_nan() { 0.0 } else { tone });
            }
        }
        Self {
            across: edges_x.len() - 1,
            tones,
            middles_x: middles(&edges_x),
            middles_y: middles(&edges_y),
        }
    }
}

/// Where a pixel lies between the middles of two neighbouring tiles.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Between {
    first: usize,
    second: usize,
    /// 0 at the middle of the first tile and 1 at the middle of the second;
    /// outside that for a pixel between the outermost middle and the
    /// picture's edge, where the change is carried on at the same rate.
    along: f32,
}

impl Between {
    fn of(middles: &[f32], pixel: usize) -> Self {
        if middles.len() < 2 {
            return Self {
                first: 0,
                second: 0,
                along: 0.0,
            };
        }
        let centre = pixel as f32 + 0.5;
        // The last middle at or before the pixel, but never the last of all.
        let first = middles
            .partition_point(|&middle| middle <= centre)
            .saturating_sub(1)
            .min(middles.len() - 2);
        let along = (centre - middles[first]) / (middles[first + 1] - middles[first]);
        Self {
            first,
            second: first + 1,
            along,
        }
    }

    fn blend(&self, first: f32, second: f32) -> f32 {
        first + (second - first) * self.along
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::threshold::{Threshold, threshold};
    use ember_core::raster::Picture;

    fn options(tile_px: u32) -> FlattenOptions {
        FlattenOptions {
            tile_px,
            smooth_px: None,
        }
    }

    /// Numbers that look like noise and are the same everywhere: the top
    /// bits of a multiplicative generator, twelve of them added, which
    /// follow the normal curve closely with deviation one.
    fn grain(count: usize) -> Vec<f32> {
        let mut state = 0x2545_f491_4f6c_dd1du64;
        (0..count)
            .map(|_| {
                let mut sum = 0.0f32;
                for _ in 0..12 {
                    state = state
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1_442_695_040_888_963_407);
                    sum += (state >> 40) as f32 / (1u64 << 24) as f32;
                }
                sum - 6.0
            })
            .collect()
    }

    /// Grey paper with a fainter line down it every twenty pixels, and
    /// grain of the given deviation in lightness.
    fn grainy_page(deviation: f32) -> Source {
        let noise = grain(200 * 120);
        let light = Raster::from_fn(200, 120, |x, y| {
            let tone = if x % 20 < 4 { 0.45 } else { 0.8 };
            let lightness = tone + deviation * noise[(y * 200 + x) as usize];
            let code = (lightness.clamp(0.0, 1.0) * 255.0).round() as u8;
            ember_core::color::srgb_to_linear(code) as f32
        })
        .unwrap();
        Source::from_light(light, Ink::Dark)
    }

    #[test]
    fn grain_is_measured_and_a_clean_picture_is_not_blurred() {
        let clean = flatten(&grainy_page(0.0), &options(40)).unwrap();
        assert_eq!(clean.report.noise, 0.0);
        assert_eq!(clean.report.smooth_px, 0.0);

        let grainy = flatten(&grainy_page(0.03), &options(40)).unwrap();
        // The paper was 0.8 and is now white, and the grain has grown with
        // it.
        let noise = grainy.report.noise;
        assert!((0.03..0.045).contains(&noise), "{noise}");
        // The line stands out by under twenty times that, so the picture is
        // blurred.
        let smooth = grainy.report.smooth_px;
        assert!((0.5..=MAX_SMOOTH_PX).contains(&smooth), "{smooth}");
        // Which leaves the grain a fraction of what it was.
        let after = noise_of(&grainy.source.lightness());
        assert!(after < noise / 2.0, "{after} after {noise}");
    }

    #[test]
    fn the_blur_asked_for_is_the_blur_applied() {
        let page = grainy_page(0.03);
        let none = FlattenOptions {
            tile_px: 40,
            smooth_px: Some(0.0),
        };
        let unblurred = flatten(&page, &none).unwrap();
        assert_eq!(unblurred.report.smooth_px, 0.0);
        assert!(unblurred.report.noise > 0.03);
        let some = FlattenOptions {
            tile_px: 40,
            smooth_px: Some(1.5),
        };
        assert_eq!(flatten(&page, &some).unwrap().report.smooth_px, 1.5);
    }

    #[test]
    fn a_blur_keeps_the_light_and_spreads_a_point() {
        let mut plane = Raster::new(21, 21, 0.0f32).unwrap();
        plane[(10, 10)] = 1.0;
        let blurred = blur(&plane, 1.0);
        let total: f32 = blurred.as_slice().iter().sum();
        assert!((total - 1.0).abs() < 1e-5, "{total}");
        // The middle of a Gaussian of deviation one is 1 / (2 pi) high.
        assert!((blurred[(10, 10)] - 0.159).abs() < 0.002);
        assert_eq!(blurred[(9, 10)], blurred[(11, 10)]);
        assert_eq!(blurred[(10, 8)], blurred[(12, 10)]);
        // A flat plane stays flat to its edge.
        let flat = blur(&Raster::new(9, 5, 0.25f32).unwrap(), 2.0);
        assert!(flat.as_slice().iter().all(|v| (v - 0.25).abs() < 1e-6));
    }

    /// A page with a shadow across it and three thin lines down it: the
    /// paper falls from 230 to 87, and each line is a quarter as bright as
    /// the paper it is drawn on.
    fn shadowed_page() -> Picture {
        Picture::Gray8(
            Raster::from_fn(120, 40, |x, _| {
                let paper = 230.0 - 1.2 * x as f32;
                let line =
                    (58..62).contains(&x) || (10..13).contains(&x) || (100..103).contains(&x);
                (if line { paper * 0.25 } else { paper }) as u8
            })
            .unwrap(),
        )
    }

    #[test]
    fn one_level_then_finds_a_drawing_in_shadow() {
        let source = Source::new(&shadowed_page(), Ink::Dark);
        // As it is, no one level does: the automatic one takes the whole
        // dark side of the page for ink.
        let before = threshold(&source, Threshold::Auto).unwrap().field;
        assert!(before.ink_pixels() > 1500, "{}", before.ink_pixels());

        let flattened = flatten(&source, &options(20)).unwrap();
        let after = threshold(&flattened.source, Threshold::Auto).unwrap().field;
        // Only the lines are ink: ten columns of forty rows.
        assert_eq!(after.ink_pixels(), 400);
        for x in [11u32, 60, 101] {
            assert!(after.is_ink(x, 20), "{x}");
        }
        // The report says how uneven the light was: the paper on the dark
        // side reflected about an eighth of the light the bright side did.
        let report = flattened.report;
        assert_eq!(report.tile_px, 20);
        assert!(
            report.brightest > 0.7 && report.darkest < 0.15,
            "{report:?}"
        );
        assert!((0.1..0.2).contains(&report.evenness()), "{report:?}");
    }

    #[test]
    fn paper_becomes_white_and_ink_keeps_its_share_of_the_light() {
        // Grey paper in even light, with a line a third as bright (in the
        // light itself, which is what is divided).
        let paper = 0.5f32;
        let light = Raster::from_fn(64, 64, |x, _| {
            if (30..33).contains(&x) {
                paper / 3.0
            } else {
                paper
            }
        })
        .unwrap();
        let flattened = flatten(&Source::from_light(light, Ink::Dark), &options(16)).unwrap();
        let flat = flattened.source.light();
        assert_eq!(flat[(5, 5)], 1.0);
        assert_eq!(flat[(60, 40)], 1.0);
        assert!((flat[(31, 20)] - 1.0 / 3.0).abs() < 1e-6);
        assert_eq!(flattened.report.evenness(), 1.0);
        assert_eq!(flattened.source.ink(), Ink::Dark);
    }

    #[test]
    fn light_that_changes_steadily_is_followed_to_the_edge() {
        // Bare paper under light that falls off steadily in both
        // directions: every pixel comes out white, the ones between the
        // outermost tiles and the picture's edge included.
        let light =
            Raster::from_fn(96, 80, |x, y| 0.9 - 0.004 * x as f32 - 0.003 * y as f32).unwrap();
        let flattened = flatten(&Source::from_light(light, Ink::Dark), &options(16)).unwrap();
        for &value in flattened.source.light().as_slice() {
            // A tile's background is read a little to its bright side: by
            // a quarter of the change across one tile.
            assert!((0.94..=1.0).contains(&value), "{value}");
        }
    }

    #[test]
    fn a_dark_ground_is_made_even_and_keeps_its_tone() {
        // Chalk on a board: the board is lit from the left.
        let light = Raster::from_fn(96, 48, |x, _| {
            let lamp = 1.0 - 0.006 * x as f32;
            let chalk = (20..23).contains(&x) || (70..73).contains(&x);
            lamp * if chalk { 0.8 } else { 0.1 }
        })
        .unwrap();
        let source = Source::from_light(light, Ink::Light);
        let flattened = flatten(&source, &options(16)).unwrap();
        let flat = flattened.source.light();
        // The board is one tone from side to side, near its average, and
        // the chalk eight times as bright wherever it is.
        let (left, right) = (flat[(5, 10)], flat[(90, 10)]);
        assert!((left - right).abs() < 0.004, "{left} {right}");
        assert!((0.06..0.09).contains(&left), "{left}");
        for x in [21u32, 71] {
            let ratio = flat[(x, 10)] / flat[(x + 10, 10)];
            assert!((ratio - 8.0).abs() < 0.3, "{x}: {ratio}");
        }
        let field = threshold(&flattened.source, Threshold::Auto).unwrap().field;
        assert_eq!(field.ink_pixels(), 6 * 48);
    }

    #[test]
    fn a_black_background_is_left_as_it_is() {
        // A white logo on true black: there is no light to even out.
        let light = Raster::from_fn(40, 40, |x, y| {
            if (15..25).contains(&x) && (15..25).contains(&y) {
                1.0
            } else {
                0.0
            }
        })
        .unwrap();
        let source = Source::from_light(light, Ink::Light);
        // (One tile: a tile the logo filled would take it for background.)
        let flattened = flatten(&source, &options(40)).unwrap();
        assert!(flattened.source == source, "the picture was changed");
        assert_eq!(flattened.report.evenness(), 1.0);
        // And dark ink on a page that is black in places is brightened only
        // so far, to numbers that are numbers.
        let dark = Source::from_light(Raster::new(40, 40, 0.0f32).unwrap(), Ink::Dark);
        let flat = flatten(&dark, &options(8)).unwrap().source;
        assert!(flat.light().as_slice().iter().all(|&value| value == 0.0));
    }

    #[test]
    fn values_that_are_not_numbers_come_out_black() {
        let mut light = Raster::new(32, 32, 0.8f32).unwrap();
        light[(3, 3)] = f32::NAN;
        let flat = flatten(&Source::from_light(light, Ink::Dark), &options(8))
            .unwrap()
            .source;
        assert_eq!(flat.light()[(3, 3)], 0.0);
        assert_eq!(flat.light()[(20, 20)], 1.0);
    }

    #[test]
    fn a_picture_smaller_than_a_tile_is_one_tile() {
        let light = Raster::from_fn(5, 3, |x, _| if x == 2 { 0.1 } else { 0.6 }).unwrap();
        // No blur: five pixels a row say nothing about grain.
        let unblurred = FlattenOptions {
            tile_px: 64,
            smooth_px: Some(0.0),
        };
        let flat = flatten(&Source::from_light(light, Ink::Dark), &unblurred)
            .unwrap()
            .source;
        assert_eq!(flat.light()[(0, 0)], 1.0);
        assert!((flat.light()[(2, 1)] - 1.0 / 6.0).abs() < 1e-6);
    }

    #[test]
    fn tiles_are_equal_and_leave_no_sliver() {
        assert_eq!(tile_edges(100, 30), [0, 25, 50, 75, 100]);
        assert_eq!(tile_edges(10, 64), [0, 10]);
        assert_eq!(tile_edges(7, 2), [0, 1, 3, 5, 7]);
        assert_eq!(middles(&[0, 25, 50]), [12.5, 37.5]);
        // A pixel between two middles, and one beyond the last.
        let middles = [12.5, 37.5, 62.5];
        let between = Between::of(&middles, 24);
        assert_eq!((between.first, between.second), (0, 1));
        assert!((between.along - 0.48).abs() < 1e-6);
        let beyond = Between::of(&middles, 74);
        assert_eq!((beyond.first, beyond.second), (1, 2));
        assert!((beyond.along - 1.48).abs() < 1e-6);
        let before = Between::of(&middles, 0);
        assert_eq!(before.first, 0);
        assert!((before.along + 0.48).abs() < 1e-6);
    }

    #[test]
    fn options_are_chosen_checked_and_read_as_json() {
        assert_eq!(FlattenOptions::for_picture(480, 360).tile_px, 45);
        assert_eq!(FlattenOptions::for_picture(64, 4000).tile_px, 16);
        assert_eq!(FlattenOptions::for_picture(6000, 4000).tile_px, 256);
        let source = Source::from_light(Raster::new(8, 8, 0.5f32).unwrap(), Ink::Dark);
        let error = flatten(&source, &options(1)).unwrap_err();
        assert_eq!(error.problems()[0].field, "tile_px");
        let too_much = FlattenOptions {
            tile_px: 8,
            smooth_px: Some(2.5),
        };
        let error = flatten(&source, &too_much).unwrap_err();
        assert_eq!(error.problems()[0].field, "smooth_px");
        assert_eq!(
            serde_json::to_string(&options(32)).unwrap(),
            r#"{"tile_px":32,"smooth_px":null}"#
        );
        assert!(serde_json::from_str::<FlattenOptions>(r#"{"tile_px":32,"more":1}"#).is_err());
    }
}
