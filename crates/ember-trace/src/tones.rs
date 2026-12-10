//! Multi-tone trace: a picture in a few flat tones, traced to one layer of
//! filled shapes for each tone, so that each can be given a power setting
//! of its own (brief section 4.1).
//!
//! A logo in black, grey and light grey on white has three tones besides
//! its paper. A plain trace gives all three to one layer, or loses the
//! lighter ones. This one divides the picture at two to four levels of
//! lightness, which makes that many tones of artwork and the paper, and
//! traces each tone on its own: layer `Tone 1` is the strongest (the
//! darkest, for dark artwork), and so on down. The paper is not traced. The
//! layers do not overlap: where the grey has a black disc on it, the grey
//! layer has a hole.
//!
//! # How it works
//!
//! 1. **Levels.** Unless they are given, the levels are the ones that best
//!    divide the picture's tones (Otsu's method for several classes,
//!    [`crate::threshold::otsu_levels`]).
//! 2. **Edges.** The soft edge of a black shape on white passes through
//!    every tone between, and would leave a ring of grey a pixel wide round
//!    the shape in each of the layers between. A pixel is taken for part of
//!    such an edge when the run of its tone through it, along a row, a
//!    column or a diagonal, is no longer than a few pixels
//!    ([`TonesOptions::edge_px`]) and has a stronger tone at one end and a
//!    weaker at the other; so is a patch of a tone that fits in a square of
//!    that many pixels and touches both a stronger tone and a weaker, which
//!    is what is left at the tip of a point. Each such pixel is given to
//!    one of those two tones, whichever its own lightness is nearer.
//! 3. **Tracing.** Each tone is traced as an outline ([`crate::outline`]),
//!    from a field in which the edge between two tones lies where the
//!    lightness passes half-way between them, to a fraction of a pixel. The
//!    two layers either side of an edge are traced from the same edge.
//!
//! # Limits
//!
//! A band of a middle tone no wider than `edge_px` that really does lie
//! between a stronger tone and a weaker one, such as a thin grey outline
//! round a black shape, is taken for a soft edge and lost. Each layer's
//! curves are fitted on their own, so neighbouring layers can overlap or
//! part by up to twice the tolerance, a few hundredths of a millimetre.
//! This is for artwork in flat tones; a photograph has no layers to find,
//! and is what `ember-photo` is for.

use serde::{Deserialize, Serialize};

use ember_core::error::{Problems, Result};
use ember_core::geometry::Size;
use ember_core::raster::Raster;
use ember_core::vector::VectorArt;

use crate::field::Field;
use crate::outline::{OutlineOptions, trace_field};
use crate::region::Cleaned;
use crate::source::{Ink, Source};
use crate::threshold::otsu_levels;

/// The fewest tones of artwork a multi-tone trace finds.
pub const MIN_TONES: u8 = 2;
/// The most.
pub const MAX_TONES: u8 = 4;

/// How a multi-tone trace is done.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TonesOptions {
    /// The size the picture is engraved at.
    pub size_mm: Size,
    /// How many tones of artwork to find, besides the paper: 2 to 4. Each
    /// becomes a layer.
    pub tones: u8,
    /// The levels of lightness that divide the tones, from 0 (black) to 1
    /// (white), in rising order: as many as there are tones. Found from the
    /// picture when `None`.
    pub levels: Option<Vec<f64>>,
    /// Specks and pinholes smaller than this are removed from each layer,
    /// in millimetres; 0 removes none.
    pub min_feature_mm: f64,
    /// How far a traced line may stray from the picture's, in pixels.
    /// Chosen from the picture when `None`.
    pub tolerance_px: Option<f64>,
    /// The longest run of one tone, in pixels, that is taken for part of a
    /// soft edge between two others.
    pub edge_px: u32,
    /// What the layers are called: this, a space, and the layer's number.
    pub layer_name: String,
}

impl TonesOptions {
    /// The name layers are given unless another is asked for.
    pub const DEFAULT_LAYER: &'static str = "Tone";
    /// The length of run taken for a soft edge unless another is asked for.
    pub const DEFAULT_EDGE_PX: u32 = 3;

    /// Options for `tones` tones at `size_mm`, with levels found from the
    /// picture.
    pub fn new(size_mm: Size, tones: u8) -> Self {
        Self {
            size_mm,
            tones,
            levels: None,
            min_feature_mm: 0.0,
            tolerance_px: None,
            edge_px: Self::DEFAULT_EDGE_PX,
            layer_name: Self::DEFAULT_LAYER.to_owned(),
        }
    }

    /// Checks the options.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        problems.require_positive("size_mm.width", self.size_mm.width.get());
        problems.require_positive("size_mm.height", self.size_mm.height.get());
        problems.require(
            (MIN_TONES..=MAX_TONES).contains(&self.tones),
            "tones",
            format!("must be from {MIN_TONES} to {MAX_TONES}"),
        );
        if let Some(levels) = &self.levels {
            let rising = levels.windows(2).all(|pair| pair[0] < pair[1]);
            let inside = levels.iter().all(|&level| level > 0.0 && level < 1.0);
            problems.require(
                levels.len() == usize::from(self.tones) && rising && inside,
                "levels",
                "must be one level for each tone, between 0 and 1, in rising order",
            );
        }
        problems.require_non_negative("min_feature_mm", self.min_feature_mm);
        if let Some(tolerance) = self.tolerance_px {
            problems.require_positive("tolerance_px", tolerance);
        }
        problems.require(
            (1..=16).contains(&self.edge_px),
            "edge_px",
            "must be from 1 to 16",
        );
        problems.require_text("layer_name", &self.layer_name);
        problems.finish("tones options")
    }
}

/// One tone of a multi-tone trace.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToneLayer {
    /// The name of its layer in the artwork.
    pub name: String,
    /// The mean lightness of its pixels, from 0 (black) to 1 (white): what
    /// to choose its power by.
    pub lightness: f64,
    /// How much of the picture it covers, from 0 to 1.
    pub share: f64,
    /// What the cleanup pass removed from it.
    pub cleaned: Cleaned,
    /// How many shapes it has.
    pub shapes: usize,
    /// How many holes they have between them.
    pub holes: usize,
    /// How many lines and curves it is made of.
    pub segments: usize,
    /// The tolerance it was traced with, in pixels.
    pub tolerance_px: f64,
}

/// What a multi-tone trace found.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TonesReport {
    /// The levels of lightness that divided the tones, in rising order.
    pub levels: Vec<f64>,
    /// The tones, the strongest first: the darkest for dark artwork.
    pub layers: Vec<ToneLayer>,
    /// How many pixels were taken for soft edges and given to a
    /// neighbouring tone.
    pub edge_pixels: u64,
}

/// The result of a multi-tone trace.
#[derive(Debug, Clone, PartialEq)]
pub struct Tones {
    /// The artwork: one filled layer for each tone, the strongest first.
    pub art: VectorArt,
    /// What was found on the way.
    pub report: TonesReport,
}

/// Traces `source` to one layer of filled shapes for each of its tones.
pub fn trace_tones(source: &Source, options: &TonesOptions) -> Result<Tones> {
    options.validate()?;
    let tones = usize::from(options.tones);
    let lightness = source.lightness();
    // Everything below is in terms of strength: 0 is the strongest mark,
    // 1 is bare background. For dark artwork that is the lightness itself.
    let light_ink = source.ink() == Ink::Light;
    let weakness = if light_ink {
        lightness.map(|&value| 1.0 - value)
    } else {
        lightness.clone()
    };
    let levels: Vec<f64> = match &options.levels {
        None => otsu_levels(&weakness, tones),
        Some(levels) if light_ink => levels.iter().rev().map(|level| 1.0 - level).collect(),
        Some(levels) => levels.clone(),
    };

    let first = classes(&weakness, &levels);
    let (class, edge_pixels) = without_edges(&first, &weakness, &levels, options.edge_px);

    let pixels = class.as_slice().len() as f64;
    let mut art = VectorArt {
        size_mm: options.size_mm,
        layers: Vec::with_capacity(tones),
    };
    let mut layers = Vec::with_capacity(tones);
    for tone in 0..tones {
        let name = format!("{} {}", options.layer_name, tone + 1);
        let mut outline = OutlineOptions::new(options.size_mm);
        outline.min_feature_mm = options.min_feature_mm;
        outline.tolerance_px = options.tolerance_px;
        outline.layer_name.clone_from(&name);
        let traced = trace_field(field_of(tone as u8, &class, &weakness, &levels), &outline)?;

        let (mut sum, mut count) = (0.0f64, 0u64);
        for (&its, &value) in class.as_slice().iter().zip(lightness.as_slice()) {
            if usize::from(its) == tone {
                sum += f64::from(value);
                count += 1;
            }
        }
        layers.push(ToneLayer {
            name,
            lightness: if count == 0 {
                // No pixel has this tone: the middle of its range.
                let low = if tone == 0 { 0.0 } else { levels[tone - 1] };
                let middle = (low + levels[tone]) / 2.0;
                if light_ink { 1.0 - middle } else { middle }
            } else {
                sum / count as f64
            },
            share: count as f64 / pixels,
            cleaned: traced.report.cleaned,
            shapes: traced.report.shapes,
            holes: traced.report.holes,
            segments: traced.report.segments,
            tolerance_px: traced.report.tolerance_px,
        });
        art.layers.extend(traced.art.layers);
    }

    let mut levels_as_lightness: Vec<f64> = if light_ink {
        levels.iter().map(|level| 1.0 - level).collect()
    } else {
        levels
    };
    levels_as_lightness.sort_by(f64::total_cmp);
    Ok(Tones {
        art,
        report: TonesReport {
            levels: levels_as_lightness,
            layers,
            edge_pixels,
        },
    })
}

/// The tone of every pixel: 0 for the strongest, and as many as there are
/// levels for the background. A pixel is of the tone below a level when it
/// is below the level, as [`crate::threshold::at_level`] has it.
fn classes(weakness: &Raster<f32>, levels: &[f64]) -> Raster<u8> {
    weakness.map(|&value| {
        levels
            .iter()
            .filter(|&&level| f64::from(value) >= level)
            .count() as u8
    })
}

/// The lightness half-way between tones `a` and `b`, `a` the stronger: the
/// level between them if they are neighbours, and otherwise the middle of
/// the levels that bound them.
fn between(a: u8, b: u8, levels: &[f64]) -> f64 {
    let (a, b) = (usize::from(a.min(b)), usize::from(a.max(b)));
    (levels[a] + levels[b - 1]) / 2.0
}

/// The four lines through a pixel that a soft edge is looked for along.
const AXES: [(i64, i64); 4] = [(1, 0), (0, 1), (1, 1), (1, -1)];

/// `class` with the pixels of soft edges given to the tone on one side or
/// the other, and how many there were. See the [module](self), step 2.
fn without_edges(
    class: &Raster<u8>,
    weakness: &Raster<f32>,
    levels: &[f64],
    edge_px: u32,
) -> (Raster<u8>, u64) {
    let (width, height) = (i64::from(class.width()), i64::from(class.height()));
    let at = |x: i64, y: i64| {
        (x >= 0 && y >= 0 && x < width && y < height).then(|| class[(x as u32, y as u32)])
    };
    let reach = i64::from(edge_px);
    let background = levels.len() as u8;
    // Where the run of `own` through (x, y) ends going one way along an
    // axis: how many steps away, and the tone there once it has stopped
    // changing in the same direction.
    let end = |x: i64, y: i64, (dx, dy): (i64, i64), own: u8| {
        let step = (1..=reach).find(|&step| at(x + step * dx, y + step * dy) != Some(own))?;
        let mut tone = at(x + step * dx, y + step * dy)?;
        let stronger = tone < own;
        for further in step + 1..=step + reach {
            match at(x + further * dx, y + further * dy) {
                Some(next) if next != tone && (next < tone) == stronger => tone = next,
                _ => break,
            }
        }
        Some((step, tone))
    };

    let mut changed = 0u64;
    let fixed = Raster::from_fn(class.width(), class.height(), |px, py| {
        let own = class[(px, py)];
        if own == 0 || own == background {
            return own;
        }
        let (x, y) = (i64::from(px), i64::from(py));
        // The shortest run through the pixel that has a stronger tone at
        // one end and a weaker at the other.
        let mut best: Option<(i64, u8, u8)> = None;
        for (dx, dy) in AXES {
            let (Some((ahead, one)), Some((behind, other))) =
                (end(x, y, (dx, dy), own), end(x, y, (-dx, -dy), own))
            else {
                continue;
            };
            let run = ahead + behind - 1;
            let (stronger, weaker) = (one.min(other), one.max(other));
            if run <= reach && stronger < own && own < weaker {
                let shorter = best.is_none_or(|(length, _, _)| run < length);
                if shorter {
                    best = Some((run, stronger, weaker));
                }
            }
        }
        match best {
            Some((_, stronger, weaker)) => {
                changed += 1;
                if f64::from(weakness[(px, py)]) < between(stronger, weaker, levels) {
                    stronger
                } else {
                    weaker
                }
            }
            None => own,
        }
    })
    .expect("the picture has pixels");
    let mut fixed = fixed;
    changed += without_fragments(&mut fixed, weakness, levels, edge_px);
    (fixed, changed)
}

/// Gives away what the runs leave behind of a soft edge: at the tip of a
/// point, or where an edge turns, a pixel or two of a tone between can
/// have the same tone at both ends of every line through it. A patch of
/// one tone that fits in a square of `edge_px` pixels and touches both a
/// stronger tone and a weaker is such a remnant. Returns how many pixels
/// were given away.
fn without_fragments(
    class: &mut Raster<u8>,
    weakness: &Raster<f32>,
    levels: &[f64],
    edge_px: u32,
) -> u64 {
    let (width, height) = (class.width(), class.height());
    let background = levels.len() as u8;
    let mut seen = vec![false; (width * height) as usize];
    let index = |x: u32, y: u32| (y * width + x) as usize;
    let mut members: Vec<(u32, u32)> = Vec::new();
    let mut given: Vec<(u32, u32, u8)> = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let own = class[(x, y)];
            if own == 0 || own == background || seen[index(x, y)] {
                continue;
            }
            // The patch of this tone that (x, y) is in, the tones it
            // touches, and the box it fills.
            members.clear();
            members.push((x, y));
            seen[index(x, y)] = true;
            let mut next = 0;
            let (mut stronger, mut weaker) = (own, own);
            let (mut left, mut right, mut top, mut bottom) = (x, x, y, y);
            while next < members.len() {
                let (mx, my) = members[next];
                next += 1;
                left = left.min(mx);
                right = right.max(mx);
                top = top.min(my);
                bottom = bottom.max(my);
                for ny in my.saturating_sub(1)..=(my + 1).min(height - 1) {
                    for nx in mx.saturating_sub(1)..=(mx + 1).min(width - 1) {
                        let other = class[(nx, ny)];
                        if other == own {
                            if !seen[index(nx, ny)] {
                                seen[index(nx, ny)] = true;
                                members.push((nx, ny));
                            }
                        } else {
                            stronger = stronger.min(other);
                            weaker = weaker.max(other);
                        }
                    }
                }
            }
            let small = right - left < edge_px && bottom - top < edge_px;
            if small && stronger < own && own < weaker {
                let half_way = between(stronger, weaker, levels);
                for &(mx, my) in &members {
                    let to = if f64::from(weakness[(mx, my)]) < half_way {
                        stronger
                    } else {
                        weaker
                    };
                    given.push((mx, my, to));
                }
            }
        }
    }
    // Given away only once every patch has been looked at, so that one
    // remnant does not change what the next one touches.
    for &(x, y, to) in &given {
        class[(x, y)] = to;
    }
    given.len() as u64
}

/// The least a field's value is where a pixel is beside an edge: enough
/// to say which side it is on.
const LEAST: f32 = 1.0e-3;

/// The field of one tone: ink where a pixel has it. Where two tones meet,
/// the edge is put where the lightness passes half-way between them, and
/// the fields of both tones put it in the same place.
fn field_of(tone: u8, class: &Raster<u8>, weakness: &Raster<f32>, levels: &[f64]) -> Field {
    let (width, height) = (class.width(), class.height());
    let values = Raster::from_fn(width, height, |x, y| {
        let own = class[(x, y)];
        let value = f64::from(weakness[(x, y)]);
        // The tones of the pixels round this one, as bits.
        let mut around = 0u8;
        for ny in y.saturating_sub(1)..=(y + 1).min(height - 1) {
            for nx in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                around |= 1 << class[(nx, ny)];
            }
        }
        if own == tone {
            // How far the pixel is, in lightness, from the nearest of the
            // edges it is beside.
            let nearest = (0..=levels.len() as u8)
                .filter(|&other| other != tone && around & (1 << other) != 0)
                .map(|other| (between(tone, other, levels) - value).abs())
                .fold(f64::INFINITY, f64::min);
            if nearest.is_finite() {
                (nearest as f32).max(LEAST)
            } else {
                1.0
            }
        } else if around & (1 << tone) != 0 {
            -((between(tone, own, levels) - value).abs() as f32).max(LEAST)
        } else {
            -1.0
        }
    })
    .expect("the picture has pixels");
    Field::from_values(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::raster::Picture;

    /// A picture from stored grey codes, 10 pixels to the millimetre.
    fn source(width: u32, height: u32, code: impl FnMut(u32, u32) -> u8) -> (Source, Size) {
        let image = Raster::from_fn(width, height, code).unwrap();
        let size = Size::new(f64::from(width) / 10.0, f64::from(height) / 10.0);
        (Source::new(&Picture::Gray8(image), Ink::Dark), size)
    }

    #[test]
    fn pixels_are_classed_by_the_levels_they_are_below() {
        let weakness = Raster::from_vec(5, 1, vec![0.0f32, 0.2, 0.25, 0.6, 1.0]).unwrap();
        let class = classes(&weakness, &[0.25, 0.5, 0.75]);
        assert_eq!(class.as_slice(), [0, 0, 1, 2, 3]);
        // Half-way between neighbours is the level between them; between
        // black and the background, the middle of the outer levels.
        let levels = [0.2, 0.5, 0.9];
        assert_eq!(between(0, 1, &levels), 0.2);
        assert_eq!(between(2, 1, &levels), 0.5);
        assert_eq!(between(0, 3, &levels), 0.55);
        assert_eq!(between(3, 1, &levels), 0.7);
    }

    /// Tones 0, 85, 170 and 255, as codes.
    const CODES: [u8; 4] = [0, 85, 170, 255];
    const LEVELS: [f64; 3] = [1.0 / 6.0, 0.5, 5.0 / 6.0];

    fn options(size: Size) -> TonesOptions {
        let mut options = TonesOptions::new(size, 3);
        options.levels = Some(LEVELS.to_vec());
        options
    }

    #[test]
    fn a_soft_edge_leaves_no_ring_of_the_tones_between() {
        // Black on white with a soft edge two pixels wide, which passes
        // through both greys: columns 0..20 black, 20 and 21 soft, then
        // white.
        let (source, size) = source(40, 30, |x, _| match x {
            0..20 => 0,
            20 => 80,
            21 => 180,
            _ => 255,
        });
        let traced = trace_tones(&source, &options(size)).unwrap();
        assert_eq!(traced.report.edge_pixels, 60);
        let layers = &traced.report.layers;
        assert_eq!(
            layers.iter().map(|layer| layer.shapes).collect::<Vec<_>>(),
            [1, 0, 0]
        );
        assert_eq!(layers[0].name, "Tone 1");
        assert!((layers[0].share - 21.0 / 40.0).abs() < 1e-9);
        assert_eq!(traced.art.layers.len(), 3);
        assert_eq!(traced.art.layers[2].name, "Tone 3");
        assert!(traced.art.layers[1].paths.is_empty());
        // The edge is where the lightness passes half-way from black to
        // white: between the middles of the two soft pixels, a little
        // nearer the first.
        let bounds = traced.art.layers[0].paths[0].bounds().unwrap();
        assert!((bounds.max.x - 2.0975).abs() < 1e-3, "{}", bounds.max.x);
    }

    #[test]
    fn a_band_of_a_tone_wider_than_an_edge_is_kept() {
        // Black, four pixels of grey, white: the grey is a tone, not an
        // edge. And three pixels of it are an edge, and are not kept.
        for (wide, kept) in [(4u32, true), (3, false)] {
            let (source, size) = source(40, 30, |x, _| match x {
                x if x < 20 => 0,
                x if x < 20 + wide => 85,
                _ => 255,
            });
            let traced = trace_tones(&source, &options(size)).unwrap();
            let shapes: Vec<usize> = traced.report.layers.iter().map(|l| l.shapes).collect();
            assert_eq!(shapes, [1, usize::from(kept), 0], "{wide} px");
            if kept {
                // The grey layer begins where the black one ends, and ends
                // where the white begins: each within the tolerance the
                // curves were fitted to, 0.65 of a pixel for hard edges.
                let black = traced.art.layers[0].paths[0].bounds().unwrap();
                let grey = traced.art.layers[1].paths[0].bounds().unwrap();
                assert!((black.max.x - 2.0).abs() < 1e-6, "{}", black.max.x);
                assert!((grey.min.x - 2.0).abs() < 0.065, "{}", grey.min.x);
                assert!((grey.max.x - 2.4).abs() < 0.065, "{}", grey.max.x);
                let report = &traced.report.layers[1];
                assert!((report.lightness - 85.0 / 255.0).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn two_tones_put_the_edge_between_them_in_the_same_place() {
        // Black, grey, white, in bands. Either side of each edge the
        // fields of the two tones are equal and opposite, so the edge
        // each is traced from is the same edge.
        let weakness = Raster::from_fn(12, 3, |x, _| match x {
            0..4 => 0.0f32,
            4..8 => 0.3,
            _ => 1.0,
        })
        .unwrap();
        let class = classes(&weakness, &LEVELS);
        let fields: Vec<Field> = (0..3)
            .map(|tone| field_of(tone, &class, &weakness, &LEVELS))
            .collect();
        let at = |tone: usize, x: u32| fields[tone].values()[(x, 1)];
        for x in [3, 4] {
            assert_eq!(at(0, x), -at(1, x), "column {x}");
        }
        assert!(at(0, 3) > 0.0 && at(0, 4) < 0.0);
        // Grey against the background, two tones on: the level between
        // them is the middle of the two that bound the tone between.
        assert!(at(1, 7) > 0.0 && at(1, 8) < 0.0);
        let half_way = (0.5 + 5.0 / 6.0) / 2.0;
        assert!((f64::from(at(1, 7)) - (half_way - 0.3)).abs() < 1e-6);
        assert!((f64::from(at(1, 8)) + (1.0 - half_way)).abs() < 1e-6);
        // Away from any edge a pixel is plainly in or out.
        assert_eq!(
            (at(0, 1), at(1, 1), at(1, 6), at(2, 6)),
            (1.0, -1.0, 1.0, -1.0)
        );
    }

    #[test]
    fn a_thin_line_of_a_middle_tone_on_paper_is_not_an_edge() {
        // A grey line two pixels wide on white: weaker on both sides, so
        // it is artwork.
        let (source, size) = source(40, 30, |x, _| if (20..22).contains(&x) { 85 } else { 255 });
        let traced = trace_tones(&source, &options(size)).unwrap();
        assert_eq!(traced.report.edge_pixels, 0);
        let shapes: Vec<usize> = traced.report.layers.iter().map(|l| l.shapes).collect();
        assert_eq!(shapes, [0, 1, 0]);
        // A tone with no pixels is given the middle of its range.
        assert!((traced.report.layers[0].lightness - 1.0 / 12.0).abs() < 1e-9);
        assert_eq!(traced.report.layers[0].share, 0.0);
    }

    #[test]
    fn hard_edges_between_tones_that_are_not_neighbours_are_shared() {
        // A black square on a light grey one on white, all hard-edged.
        // Black and light grey are two tones apart; no ring of the tone
        // between appears, and the hole in the light grey is the black
        // square's outline.
        let (source, size) = source(60, 60, |x, y| {
            if (20..40).contains(&x) && (20..40).contains(&y) {
                CODES[0]
            } else if (10..50).contains(&x) && (10..50).contains(&y) {
                CODES[2]
            } else {
                CODES[3]
            }
        });
        let traced = trace_tones(&source, &options(size)).unwrap();
        let layers = &traced.report.layers;
        assert_eq!(
            layers
                .iter()
                .map(|l| (l.shapes, l.holes))
                .collect::<Vec<_>>(),
            [(1, 0), (0, 0), (1, 1)]
        );
        let black = traced.art.layers[0].paths[0].bounds().unwrap();
        let hole = traced.art.layers[2].paths[0].contours[1].bounds();
        for (a, b) in [
            (black.min.x, hole.min.x),
            (black.max.x, hole.max.x),
            (black.min.y, hole.min.y),
            (black.max.y, hole.max.y),
        ] {
            assert!((a - b).abs() < 1e-6, "{a} and {b}");
        }
        assert!((layers[2].share - (1600.0 - 400.0) / 3600.0).abs() < 1e-9);
    }

    #[test]
    fn light_artwork_is_numbered_from_the_lightest() {
        // White, light grey and dark grey on black.
        let image = Raster::from_fn(60, 20, |x, _| match x {
            x if x < 10 => 0u8,
            x if x < 25 => 255,
            x if x < 40 => 170,
            x if x < 50 => 85,
            _ => 0,
        })
        .unwrap();
        let source = Source::new(&Picture::Gray8(image), Ink::Light);
        let mut options = options(Size::new(6.0, 2.0));
        let traced = trace_tones(&source, &options).unwrap();
        let lightness: Vec<f64> = traced.report.layers.iter().map(|l| l.lightness).collect();
        assert!((lightness[0] - 1.0).abs() < 1e-6, "{lightness:?}");
        assert!((lightness[1] - 170.0 / 255.0).abs() < 1e-6, "{lightness:?}");
        assert!((lightness[2] - 85.0 / 255.0).abs() < 1e-6, "{lightness:?}");
        for (found, given) in traced.report.levels.iter().zip(LEVELS) {
            assert!((found - given).abs() < 1e-12);
        }
        let first = traced.art.layers[0].paths[0].bounds().unwrap();
        assert!((first.min.x - 1.0).abs() < 1e-6 && (first.max.x - 2.5).abs() < 1e-6);
        // The levels found from the picture divide it the same way.
        options.levels = None;
        let found = trace_tones(&source, &options).unwrap();
        let shapes: Vec<usize> = found.report.layers.iter().map(|l| l.shapes).collect();
        assert_eq!(shapes, [1, 1, 1]);
        assert!(found.report.levels.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn the_options_are_checked() {
        let (source, size) = source(8, 8, |_, _| 255);
        let field = |change: &dyn Fn(&mut TonesOptions)| {
            let mut options = TonesOptions::new(size, 3);
            change(&mut options);
            let error = trace_tones(&source, &options).unwrap_err();
            error.problems()[0].field.clone()
        };
        assert_eq!(field(&|o| o.tones = 1), "tones");
        assert_eq!(field(&|o| o.tones = 5), "tones");
        assert_eq!(field(&|o| o.levels = Some(vec![0.2, 0.6])), "levels");
        assert_eq!(field(&|o| o.levels = Some(vec![0.6, 0.4, 0.8])), "levels");
        assert_eq!(field(&|o| o.levels = Some(vec![0.0, 0.4, 0.8])), "levels");
        assert_eq!(field(&|o| o.min_feature_mm = -1.0), "min_feature_mm");
        assert_eq!(field(&|o| o.tolerance_px = Some(0.0)), "tolerance_px");
        assert_eq!(field(&|o| o.edge_px = 0), "edge_px");
        assert_eq!(field(&|o| o.layer_name = String::new()), "layer_name");
        // A blank picture traces to empty layers.
        let blank = trace_tones(&source, &TonesOptions::new(size, 2)).unwrap();
        assert_eq!(blank.art.layers.len(), 2);
        assert!(blank.art.layers.iter().all(|layer| layer.paths.is_empty()));

        let json = serde_json::to_value(TonesOptions::new(size, 4)).unwrap();
        assert_eq!(json["tones"], 4);
        assert_eq!(json["edge_px"], 3);
        let back: TonesOptions = serde_json::from_value(json).unwrap();
        assert_eq!(back, TonesOptions::new(size, 4));
    }
}
