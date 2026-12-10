//! The minimum-feature check, and the step that thickens (brief section
//! 4.1: "highlight strokes and gaps thinner than the laser can reproduce,
//! and offer to thicken them").
//!
//! A laser's spot has a size, and a line of ink narrower than that does not
//! engrave as itself: it comes out faint, broken or not at all. A gap
//! narrower than that between two areas of ink burns shut. The check finds
//! both in a picture that has been divided into ink and paper, before it is
//! traced, and thickening widens them to the size asked for.
//!
//! # What counts as thin
//!
//! Ink is wide enough where a disc as wide as the minimum feature can be
//! laid on it without touching paper; the ink that no such disc covers is
//! thin. (This is the ink's *local thickness*, Hildebrand and Rüegsegger,
//! "A new method for the model-independent assessment of thickness in
//! three-dimensional images", 1997: the width at a place is the width of the
//! largest disc that fits in the ink and covers it.) A gap is the same thing
//! said of the paper.
//!
//! Distances are exact Euclidean distances (Felzenszwalb and Huttenlocher,
//! "Distance Transforms of Sampled Functions", 2012), measured between
//! points half a pixel apart, the corners, edges and middles of the pixels,
//! so that a line two pixels wide and a line three pixels wide each measure
//! what they are.
//!
//! Two things are forgiven:
//!
//! - **Half a pixel.** A line exactly as wide as the minimum can come out a
//!   pixel narrower by how it happened to fall on the pixels, so only ink
//!   narrower than the minimum by half a pixel or more is reported. A
//!   picture so coarse that the minimum feature is less than a pixel and a
//!   half cannot be checked at all, and the report says so.
//! - **Corners.** A disc does not reach into a corner, and a corner is not
//!   a thin stroke. Thin ink is reported only where it runs further from
//!   wide ink than the disc is wide: the tip of a point sharper than 60
//!   degrees is, the corner of a square is not.
//!
//! Ink that runs off the picture is taken to carry on beyond it, and so is
//! paper: a margin is not a gap.
//!
//! # Thickening
//!
//! Each reported place is grown, by whole pixels, until it is as wide as
//! the minimum: ink for a thin stroke, paper for a narrow gap. Widening a
//! stroke narrows the gap beside it and the other way round, so the check
//! is run again and the step repeated, a few times at most; the report
//! afterwards says what is left. The ends of a thickened line grow with its
//! sides.

use serde::{Deserialize, Serialize};

use ember_core::error::{Problems, Result};
use ember_core::geometry::Size;
use ember_core::raster::{BitImage, Picture, Raster};

use crate::field::Field;
use crate::region::clean;

/// What the check goes by.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureOptions {
    /// The size the picture is engraved at.
    pub size_mm: Size,
    /// The smallest stroke or gap that engraves as itself, in millimetres:
    /// the laser's spot, or more for a material that spreads the burn.
    pub min_feature_mm: f64,
}

impl FeatureOptions {
    /// Checks the options.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        problems.require_positive("size_mm.width", self.size_mm.width.get());
        problems.require_positive("size_mm.height", self.size_mm.height.get());
        problems.require_positive("min_feature_mm", self.min_feature_mm);
        problems.finish("feature options")
    }
}

/// What the check found.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FeatureReport {
    /// The minimum feature in pixels of the picture.
    pub feature_px: f64,
    /// Whether the picture is fine enough to check: `false` when the
    /// minimum feature is under a pixel and a half, and nothing can then
    /// be found.
    pub checked: bool,
    /// How many separate places the ink is too thin.
    pub thin_strokes: usize,
    /// How many pixels of ink they come to.
    pub thin_stroke_px: u64,
    /// The width of the thinnest of those places, in millimetres. A place
    /// that tapers is given the width of the middle one of its pixels.
    pub thinnest_stroke_mm: Option<f64>,
    /// How many separate places a gap in the ink is too narrow.
    pub narrow_gaps: usize,
    /// How many pixels of paper they come to.
    pub narrow_gap_px: u64,
    /// The width of the narrowest of those gaps, in millimetres.
    pub narrowest_gap_mm: Option<f64>,
}

impl FeatureReport {
    /// Whether nothing was found.
    pub fn is_clear(&self) -> bool {
        self.thin_strokes == 0 && self.narrow_gaps == 0
    }
}

/// The result of the check: the report, and where the places are.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    /// The picture that was checked: the one given, with its specks
    /// removed as tracing removes them.
    pub field: Field,
    /// The report.
    pub report: FeatureReport,
    /// The pixels of ink that are too thin.
    pub thin_strokes: BitImage,
    /// The pixels of paper that are gaps too narrow.
    pub narrow_gaps: BitImage,
}

impl Checked {
    /// The picture with what was found marked on it, for a person to look
    /// at: ink dark grey on white, thin strokes red, narrow gaps blue.
    pub fn highlighted(&self) -> Picture {
        const PAPER: [u8; 3] = [255, 255, 255];
        const INK: [u8; 3] = [60, 60, 60];
        const THIN: [u8; 3] = [224, 32, 32];
        const GAP: [u8; 3] = [32, 96, 232];
        let (width, height) = (self.field.width(), self.field.height());
        let pixels = Raster::from_fn(width, height, |x, y| {
            if self.thin_strokes[(x, y)] {
                THIN
            } else if self.narrow_gaps[(x, y)] {
                GAP
            } else if self.field.is_ink(x, y) {
                INK
            } else {
                PAPER
            }
        })
        .expect("a field has at least one pixel");
        Picture::Rgb8(pixels)
    }
}

/// The sizes the check works in.
struct Scale {
    /// The minimum feature, in pixels.
    feature_px: f64,
    /// The width of a pixel, in millimetres.
    pixel_mm: f64,
    /// The side of a speck, in pixels, as the tracers judge one.
    speck_px: f64,
}

impl Scale {
    fn of(field: &Field, options: &FeatureOptions) -> Self {
        let across = options.size_mm.width.get() / f64::from(field.width());
        let down = options.size_mm.height.get() / f64::from(field.height());
        let pixel_mm = (across + down) / 2.0;
        Self {
            feature_px: options.min_feature_mm / pixel_mm,
            pixel_mm,
            speck_px: options.min_feature_mm / across.min(down),
        }
    }

    /// The width below which ink is reported, in pixels: half a pixel is
    /// forgiven.
    fn reported_px(&self) -> f64 {
        self.feature_px - HALF_A_PIXEL
    }

    /// Whether anything can be found: every stroke is a pixel wide at
    /// least.
    fn checked(&self) -> bool {
        self.reported_px() >= 1.0
    }
}

/// What a line can lose to how it falls on the pixels.
const HALF_A_PIXEL: f64 = 0.5;

/// Checks `field` for strokes and gaps narrower than the minimum feature.
/// Specks smaller than it are removed first, as the tracers remove them:
/// they are not strokes.
pub fn check_features(field: &Field, options: &FeatureOptions) -> Result<Checked> {
    options.validate()?;
    let scale = Scale::of(field, options);
    let mut field = field.clone();
    clean(&mut field, scale.speck_px);
    Ok(checked(field, &scale))
}

/// The check of a field that has been cleaned.
fn checked(field: Field, scale: &Scale) -> Checked {
    let mask = field.mask();
    let strokes = thin_places(&mask, true, scale);
    let gaps = thin_places(&mask, false, scale);
    let report = FeatureReport {
        feature_px: scale.feature_px,
        checked: scale.checked(),
        thin_strokes: strokes.places,
        thin_stroke_px: strokes.pixels,
        thinnest_stroke_mm: strokes.thinnest_px.map(|width| width * scale.pixel_mm),
        narrow_gaps: gaps.places,
        narrow_gap_px: gaps.pixels,
        narrowest_gap_mm: gaps.thinnest_px.map(|width| width * scale.pixel_mm),
    };
    Checked {
        field,
        report,
        thin_strokes: strokes.flagged,
        narrow_gaps: gaps.flagged,
    }
}

/// Which of what the check finds is thickened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Thicken {
    /// Thin strokes are widened.
    Strokes,
    /// Narrow gaps are widened.
    Gaps,
    /// Both.
    Both,
}

/// A picture that has been thickened.
#[derive(Debug, Clone, PartialEq)]
pub struct Thickened {
    /// The picture, ready to trace.
    pub field: Field,
    /// What the check found before.
    pub before: FeatureReport,
    /// What it finds now.
    pub after: FeatureReport,
    /// How many times the step was repeated.
    pub passes: u32,
}

/// The most times thickening is repeated.
const MAX_PASSES: u32 = 4;

/// Widens the strokes, the gaps or both that [`check_features`] reports in
/// `field`, to the minimum feature. Where a stroke and a gap want the same
/// pixels the last word is the gap's; `after` says what is left.
pub fn thicken(field: &Field, options: &FeatureOptions, what: Thicken) -> Result<Thickened> {
    options.validate()?;
    let scale = Scale::of(field, options);
    let mut field = field.clone();
    clean(&mut field, scale.speck_px);
    let before = checked(field.clone(), &scale).report;

    let mut passes = 0;
    while passes < MAX_PASSES {
        let mut changed = false;
        for ink in [true, false] {
            let wanted = match what {
                Thicken::Strokes => ink,
                Thicken::Gaps => !ink,
                Thicken::Both => true,
            };
            if !wanted {
                continue;
            }
            let found = thin_places(&field.mask(), ink, &scale);
            if found.places == 0 {
                continue;
            }
            let value = if ink { 0.5 } else { -0.5 };
            let values = field.values_mut();
            for (slot, &grow) in values.as_mut_slice().iter_mut().zip(found.grown.as_slice()) {
                if grow && (*slot > 0.0) != ink {
                    *slot = value;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
        passes += 1;
    }
    let after = checked(field.clone(), &scale).report;
    Ok(Thickened {
        field,
        before,
        after,
        passes,
    })
}

/// The thin places of one side of a picture.
struct Thin {
    /// The pixels reported.
    flagged: BitImage,
    /// How many separate places they make.
    places: usize,
    /// How many pixels.
    pixels: u64,
    /// The width at the thinnest of them, in pixels.
    thinnest_px: Option<f64>,
    /// The pixels the places cover once grown to the minimum feature.
    grown: BitImage,
}

/// A distance that stands for "there is none".
const FAR: f32 = 1.0e18;

/// Finds the thin places of the ink of `mask` (`ink` true) or of its paper.
fn thin_places(mask: &BitImage, ink: bool, scale: &Scale) -> Thin {
    let (width, height) = (mask.width() as usize, mask.height() as usize);
    let nothing = || Raster::new(mask.width(), mask.height(), false).expect("a mask has pixels");
    let mut thin = Thin {
        flagged: nothing(),
        places: 0,
        pixels: 0,
        thinnest_px: None,
        grown: nothing(),
    };
    if !scale.checked() {
        return thin;
    }
    // Distances are in half pixels, so the width in pixels of the disc that
    // must fit is its radius in these units.
    let reach = scale.reported_px();
    // The picture with a margin in which the side being checked carries on.
    let margin = (reach / 2.0).ceil() as usize + 1;
    let (wide, high) = (width + 2 * margin, height + 2 * margin);
    let mut side = vec![true; wide * high];
    for (y, row) in mask.rows().enumerate() {
        let start = (y + margin) * wide + margin;
        for (slot, &pixel) in side[start..start + width].iter_mut().zip(row) {
            *slot = pixel == ink;
        }
    }

    // The points half a pixel apart: point (X, Y) is at (X / 2, Y / 2)
    // pixels, and the middle of pixel (i, j) is point (2i + 1, 2j + 1).
    let (across, down) = (2 * wide + 1, 2 * high + 1);
    // How far each is from the other side: nothing at the points of a pixel
    // of the other side.
    let mut depth = vec![FAR; across * down];
    for j in 0..high {
        for i in 0..wide {
            if !side[j * wide + i] {
                for y in 2 * j..=2 * j + 2 {
                    let row = y * across;
                    depth[row + 2 * i..=row + 2 * i + 2].fill(0.0);
                }
            }
        }
    }
    distances(&mut depth, across, down);
    // How far each is from the middle of a disc that fits.
    let fits = (reach * reach - 1.0e-6) as f32;
    let mut from_wide: Vec<f32> = depth
        .iter()
        .map(|&squared| if squared >= fits { 0.0 } else { FAR })
        .collect();
    distances(&mut from_wide, across, down);

    // Thin: on this side, and its middle under no disc that fits.
    let covered = (reach * reach + 1.0e-6) as f32;
    let middle = |i: usize, j: usize| (2 * j + 1) * across + 2 * i + 1;
    let in_picture = |i: usize, j: usize| {
        (margin..margin + width).contains(&i) && (margin..margin + height).contains(&j)
    };
    let is_thin = |i: usize, j: usize| {
        in_picture(i, j) && side[j * wide + i] && from_wide[middle(i, j)] > covered
    };
    // Reported: a place that runs further from wide ink than the disc is
    // wide, or a pixel and a half where the disc is smaller than that.
    let beyond = reach + reach.max(3.0);
    let far_enough = (beyond * beyond) as f32;
    let mut place = vec![0u32; wide * high];
    let mut flagged = vec![false; wide * high];
    let mut stack = Vec::new();
    let mut members = Vec::new();
    let mut next = 0u32;
    for j in margin..margin + height {
        for i in margin..margin + width {
            if place[j * wide + i] != 0 || !is_thin(i, j) {
                continue;
            }
            next += 1;
            members.clear();
            stack.push((i, j));
            place[j * wide + i] = next;
            let mut far = false;
            while let Some((x, y)) = stack.pop() {
                members.push((x, y));
                far |= from_wide[middle(x, y)] > far_enough;
                for (nx, ny) in neighbours(x, y) {
                    if is_thin(nx, ny) && place[ny * wide + nx] == 0 {
                        place[ny * wide + nx] = next;
                        stack.push((nx, ny));
                    }
                }
            }
            if far {
                thin.places += 1;
                thin.pixels += members.len() as u64;
                for &(x, y) in &members {
                    flagged[y * wide + x] = true;
                    thin.flagged[((x - margin) as u32, (y - margin) as u32)] = true;
                }
            }
        }
    }
    if thin.places == 0 {
        return thin;
    }

    // The width at each reported pixel: that of the largest disc in this
    // side that covers its middle.
    let mut widths = vec![0.0f32; wide * high];
    for (index, slot) in widths.iter_mut().enumerate() {
        if flagged[index] {
            *slot = depth[middle(index % wide, index / wide)].sqrt();
        }
    }
    for y in 0..down {
        for x in 0..across {
            let squared = depth[y * across + x];
            if squared <= 0.0 || squared >= fits {
                continue;
            }
            let radius = f64::from(squared).sqrt();
            let pixels = |at: usize, count: usize| {
                let first = ((at as f64 - radius - 1.0) / 2.0).ceil().max(0.0) as usize;
                let last = (((at as f64 + radius - 1.0) / 2.0).floor() as usize).min(count - 1);
                first..=last
            };
            for j in pixels(y, high) {
                for i in pixels(x, wide) {
                    if !flagged[j * wide + i] {
                        continue;
                    }
                    let (dx, dy) = ((2 * i + 1).abs_diff(x), (2 * j + 1).abs_diff(y));
                    if ((dx * dx + dy * dy) as f32) <= squared + 1.0e-3 {
                        let slot = &mut widths[j * wide + i];
                        *slot = slot.max(radius as f32);
                    }
                }
            }
        }
    }

    // The width of each place, and each pixel grown by what it lacks on
    // either side.
    let mut by_place: Vec<Vec<f32>> = vec![Vec::new(); next as usize + 1];
    for j in margin..margin + height {
        for i in margin..margin + width {
            if !flagged[j * wide + i] {
                continue;
            }
            let width_px = f64::from(widths[j * wide + i]);
            by_place[place[j * wide + i] as usize].push(widths[j * wide + i]);
            let lacking = ((scale.feature_px - width_px) / 2.0 - 1.0e-9)
                .ceil()
                .max(1.0);
            let radius = lacking as i64;
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    if dx * dx + dy * dy > radius * radius {
                        continue;
                    }
                    let (x, y) = (i as i64 + dx, j as i64 + dy);
                    if x >= margin as i64 && y >= margin as i64 {
                        let (x, y) = ((x as usize - margin) as u32, (y as usize - margin) as u32);
                        if let Some(slot) = thin.grown.get_mut(x, y) {
                            *slot = true;
                        }
                    }
                }
            }
        }
    }
    // A place is as wide as the middle one of its pixels: the few at the
    // corners of a line's end measure less than the line.
    let thinnest = by_place
        .iter_mut()
        .filter(|widths| !widths.is_empty())
        .map(|widths| {
            widths.sort_by(f32::total_cmp);
            f64::from(widths[widths.len() / 2])
        })
        .fold(f64::INFINITY, f64::min);
    thin.thinnest_px = Some(thinnest);
    thin
}

/// The eight pixels round `(x, y)`. Callers keep a margin, so none is off
/// the grid on the low side; the high side is the caller's to check.
fn neighbours(x: usize, y: usize) -> [(usize, usize); 8] {
    [
        (x - 1, y - 1),
        (x, y - 1),
        (x + 1, y - 1),
        (x - 1, y),
        (x + 1, y),
        (x - 1, y + 1),
        (x, y + 1),
        (x + 1, y + 1),
    ]
}

/// Turns a grid that holds 0 at some points and [`FAR`] at the rest into
/// the square of each point's distance to the nearest of the zeros, in
/// place: the exact Euclidean distance transform of Felzenszwalb and
/// Huttenlocher, down the columns and then along the rows. A grid with no
/// zero stays [`FAR`] throughout.
fn distances(grid: &mut [f32], across: usize, down: usize) {
    let longest = across.max(down);
    let mut line = vec![0.0f64; longest];
    let mut out = vec![0.0f64; longest];
    let mut at = vec![0usize; longest];
    let mut from = vec![0.0f64; longest + 1];
    for x in 0..across {
        for y in 0..down {
            line[y] = f64::from(grid[y * across + x]);
        }
        along(&line[..down], &mut out[..down], &mut at, &mut from);
        for y in 0..down {
            grid[y * across + x] = out[y] as f32;
        }
    }
    for row in grid.chunks_exact_mut(across) {
        for (slot, &value) in line.iter_mut().zip(row.iter()) {
            *slot = f64::from(value);
        }
        along(&line[..across], &mut out[..across], &mut at, &mut from);
        for (slot, &value) in row.iter_mut().zip(&out) {
            *slot = value as f32;
        }
    }
}

/// One line of the distance transform: `out[q]` is the least of
/// `(q - p)^2 + line[p]`, found as the lower envelope of the parabolas
/// rooted at each `p`.
fn along(line: &[f64], out: &mut [f64], at: &mut [usize], from: &mut [f64]) {
    let far = f64::from(FAR);
    let Some(first) = line.iter().position(|&value| value < far) else {
        out.fill(far);
        return;
    };
    let mut last = 0;
    at[0] = first;
    from[0] = f64::NEG_INFINITY;
    from[1] = f64::INFINITY;
    for q in first + 1..line.len() {
        if line[q] >= far {
            continue;
        }
        loop {
            let p = at[last];
            let (qf, pf) = (q as f64, p as f64);
            let crossing = ((line[q] + qf * qf) - (line[p] + pf * pf)) / (2.0 * (qf - pf));
            if crossing <= from[last] {
                // Never the first: that one starts at minus infinity.
                last -= 1;
            } else {
                last += 1;
                at[last] = q;
                from[last] = crossing;
                from[last + 1] = f64::INFINITY;
                break;
            }
        }
    }
    let mut index = 0;
    for (q, slot) in out.iter_mut().enumerate() {
        while from[index + 1] < q as f64 {
            index += 1;
        }
        let p = at[index];
        let gap = q as f64 - p as f64;
        *slot = (gap * gap + line[p]).min(far);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of `width` by `height` pixels at ten to the millimetre,
    /// with ink where `ink` says.
    fn picture(width: u32, height: u32, ink: impl Fn(u32, u32) -> bool) -> (Field, Size) {
        let mask = Raster::from_fn(width, height, ink).unwrap();
        let size = Size::new(f64::from(width) / 10.0, f64::from(height) / 10.0);
        (Field::from_mask(&mask), size)
    }

    fn check(field: &Field, size_mm: Size, min_feature_mm: f64) -> Checked {
        let options = FeatureOptions {
            size_mm,
            min_feature_mm,
        };
        check_features(field, &options).unwrap()
    }

    #[test]
    fn distances_are_exact() {
        // One zero in a 5 by 4 grid, at (1, 2).
        let mut grid = vec![FAR; 20];
        grid[2 * 5 + 1] = 0.0;
        distances(&mut grid, 5, 4);
        for y in 0..4usize {
            for x in 0..5usize {
                let expected = (x.abs_diff(1).pow(2) + y.abs_diff(2).pow(2)) as f32;
                assert_eq!(grid[y * 5 + x], expected, "({x}, {y})");
            }
        }
        // Two: each point goes by the nearer.
        let mut grid = vec![FAR; 9];
        grid[0] = 0.0;
        grid[8] = 0.0;
        distances(&mut grid, 9, 1);
        assert_eq!(grid, [0.0, 1.0, 4.0, 9.0, 16.0, 9.0, 4.0, 1.0, 0.0]);
        // None.
        let mut grid = vec![FAR; 6];
        distances(&mut grid, 3, 2);
        assert!(grid.iter().all(|&value| value == FAR));
    }

    /// A bar `wide` pixels wide and 40 long, standing in a picture.
    fn bar(wide: u32) -> (Field, Size) {
        picture(40, 60, move |x, y| {
            (10..10 + wide).contains(&x) && (10..50).contains(&y)
        })
    }

    #[test]
    fn a_bar_is_measured_to_the_pixel_whether_its_width_is_odd_or_even() {
        for wide in 1..=7u32 {
            let (field, size) = bar(wide);
            let width_mm = f64::from(wide) / 10.0;
            // Reported when it is narrower than the minimum by half a
            // pixel or more: with the minimum 0.06 mm over its width, it
            // is; at its own width, and 0.04 mm over, it is not.
            let found = check(&field, size, width_mm + 0.06);
            assert_eq!(found.report.thin_strokes, 1, "{wide} px");
            assert_eq!(found.report.thin_stroke_px, u64::from(wide) * 40);
            let thinnest = found.report.thinnest_stroke_mm.unwrap();
            assert!((thinnest - width_mm).abs() < 1e-6, "{wide} px: {thinnest}");
            assert_eq!(found.report.narrow_gaps, 0);
            assert!(found.thin_strokes[(10, 30)] && !found.thin_strokes[(9, 30)]);

            for minimum in [width_mm, width_mm + 0.04] {
                let found = check(&field, size, minimum);
                assert!(found.report.is_clear(), "{wide} px at {minimum}");
                assert_eq!(found.report.thinnest_stroke_mm, None);
            }
        }
    }

    #[test]
    fn a_gap_is_measured_as_a_stroke_is() {
        for wide in 1..=6u32 {
            // Two blocks with a gap between them, and a margin of two
            // pixels round the picture that is no gap.
            let (field, size) = picture(60, 44, move |x, y| {
                (2..42).contains(&y) && (2..58).contains(&x) && !(28..28 + wide).contains(&x)
            });
            let width_mm = f64::from(wide) / 10.0;
            let found = check(&field, size, width_mm + 0.06);
            assert_eq!(found.report.narrow_gaps, 1, "{wide} px");
            assert_eq!(found.report.thin_strokes, 0, "{wide} px");
            let narrowest = found.report.narrowest_gap_mm.unwrap();
            assert!(
                (narrowest - width_mm).abs() < 1e-6,
                "{wide} px: {narrowest}"
            );
            assert!(found.narrow_gaps[(28, 20)] && !found.narrow_gaps[(27, 20)]);
            // The margin is not reported.
            assert!(!found.narrow_gaps[(0, 20)] && !found.narrow_gaps[(30, 0)]);
            assert!(check(&field, size, width_mm).report.is_clear());
        }
    }

    #[test]
    fn corners_are_not_thin_strokes_and_sharp_points_are() {
        // A square, an L and a ring 8 px wide, with a minimum of 0.6 mm:
        // a disc does not reach into their corners, and nothing is
        // reported.
        let (square, size) = picture(60, 60, |x, y| {
            (10..50).contains(&x) && (10..50).contains(&y)
        });
        assert!(check(&square, size, 0.6).report.is_clear());
        let (ell, size) = picture(60, 60, |x, y| {
            (10..50).contains(&x) && (10..50).contains(&y) && (x < 18 || y >= 42)
        });
        assert!(check(&ell, size, 0.6).report.is_clear());
        let (ring, size) = picture(60, 60, |x, y| {
            let inside = (18..42).contains(&x) && (18..42).contains(&y);
            (10..50).contains(&x) && (10..50).contains(&y) && !inside
        });
        assert!(check(&ring, size, 0.6).report.is_clear());

        // A long spike: 40 px long and 10 px wide at its base, about 14
        // degrees. Its tip is too thin for some of its length.
        let (spike, size) = picture(60, 30, |x, y| {
            let half = f64::from(x.saturating_sub(10)) / 8.0;
            (10..50).contains(&x) && (f64::from(y) + 0.5 - 15.0).abs() < half
        });
        let found = check(&spike, size, 0.6);
        assert_eq!(found.report.thin_strokes, 1);
        assert!(found.thin_strokes[(16, 15)] && !found.thin_strokes[(48, 15)]);
        // Its width is given as the middle of what was reported: thinner
        // than the minimum, wider than the tip.
        let width = found.report.thinnest_stroke_mm.unwrap();
        assert!((0.2..0.5).contains(&width), "{width}");
    }

    #[test]
    fn a_thin_line_out_of_a_wide_shape_is_found_and_the_shape_is_not() {
        // A block with a line 2 px wide running 30 px out of it.
        let (field, size) = picture(80, 40, |x, y| {
            ((5..35).contains(&x) && (5..35).contains(&y))
                || ((35..65).contains(&x) && (19..21).contains(&y))
        });
        let found = check(&field, size, 0.4);
        assert_eq!(found.report.thin_strokes, 1);
        assert!(found.thin_strokes[(50, 19)] && found.thin_strokes[(50, 20)]);
        assert!(!found.thin_strokes[(20, 20)]);
        assert!((found.report.thinnest_stroke_mm.unwrap() - 0.2).abs() < 1e-6);
    }

    #[test]
    fn what_runs_off_the_picture_carries_on() {
        // Ink over the left third of the picture, to its very edge: not a
        // thin stroke, though a disc centred in it would stick out.
        let (field, size) = picture(30, 30, |x, _| x < 3);
        assert!(check(&field, size, 1.0).report.is_clear());
        // A line 2 px wide that crosses the whole picture is one.
        let (field, size) = picture(30, 30, |_, y| (14..16).contains(&y));
        let found = check(&field, size, 0.4);
        assert_eq!(found.report.thin_strokes, 1);
        assert_eq!(found.report.thin_stroke_px, 60);
    }

    #[test]
    fn specks_are_cleaned_away_not_reported() {
        let (field, size) = picture(40, 40, |x, y| {
            ((10..30).contains(&x) && (10..30).contains(&y)) || (x == 3 && y == 3)
        });
        let found = check(&field, size, 0.3);
        assert!(found.report.is_clear());
        assert!(!found.field.is_ink(3, 3) && found.field.is_ink(20, 20));
    }

    #[test]
    fn a_picture_too_coarse_to_check_says_so() {
        let (field, size) = bar(1);
        // 0.14 mm is 1.4 px.
        let found = check(&field, size, 0.14);
        assert!(!found.report.checked && found.report.is_clear());
        assert!((found.report.feature_px - 1.4).abs() < 1e-9);
        let found = check(&field, size, 0.16);
        assert!(found.report.checked);
        assert_eq!(found.report.thin_strokes, 1);
    }

    #[test]
    fn the_options_are_checked() {
        let (field, size) = bar(3);
        for (minimum, name) in [(0.0, "min_feature_mm"), (f64::NAN, "min_feature_mm")] {
            let options = FeatureOptions {
                size_mm: size,
                min_feature_mm: minimum,
            };
            let error = check_features(&field, &options).unwrap_err();
            assert_eq!(error.problems()[0].field, name);
            assert!(thicken(&field, &options, Thicken::Both).is_err());
        }
    }

    /// The width in pixels of the ink of row `y`, which holds one run.
    fn run(field: &Field, y: u32) -> u32 {
        (0..field.width()).filter(|&x| field.is_ink(x, y)).count() as u32
    }

    #[test]
    fn thin_strokes_are_thickened_to_the_minimum() {
        for (wide, minimum, becomes) in [(1u32, 0.3, 3u32), (2, 0.3, 4), (2, 0.56, 6), (3, 0.5, 5)]
        {
            let (field, size) = bar(wide);
            let options = FeatureOptions {
                size_mm: size,
                min_feature_mm: minimum,
            };
            let thickened = thicken(&field, &options, Thicken::Strokes).unwrap();
            assert_eq!(thickened.before.thin_strokes, 1, "{wide} px");
            assert!(thickened.after.is_clear(), "{wide} px at {minimum}");
            assert_eq!(thickened.passes, 1);
            assert_eq!(run(&thickened.field, 30), becomes, "{wide} px at {minimum}");
            // It grows evenly about its middle, and at its ends as at its
            // sides.
            let grew = (becomes - wide) / 2;
            assert!(thickened.field.is_ink(10 - grew, 30) && !thickened.field.is_ink(9 - grew, 30));
            assert!(thickened.field.is_ink(10, 10 - grew) && !thickened.field.is_ink(10, 9 - grew));
            // Asked for gaps only, nothing is done to it.
            let untouched = thicken(&field, &options, Thicken::Gaps).unwrap();
            assert_eq!(untouched.passes, 0);
            assert_eq!(untouched.field.mask(), field.mask());
            assert_eq!(untouched.after.thin_strokes, 1);
        }
    }

    #[test]
    fn narrow_gaps_are_widened_and_wide_ink_is_left() {
        let (field, size) = picture(60, 44, |x, y| {
            (2..42).contains(&y) && (2..58).contains(&x) && !(28..30).contains(&x)
        });
        let options = FeatureOptions {
            size_mm: size,
            min_feature_mm: 0.4,
        };
        let thickened = thicken(&field, &options, Thicken::Both).unwrap();
        assert_eq!(thickened.before.narrow_gaps, 1);
        assert!(thickened.after.is_clear());
        // The gap is 4 px now, and the blocks' outer edges are where they
        // were.
        assert_eq!(run(&thickened.field, 20), 56 - 4);
        assert!(!thickened.field.is_ink(27, 20) && thickened.field.is_ink(26, 20));
        assert!(thickened.field.is_ink(2, 20) && thickened.field.is_ink(57, 20));
        // A picture with nothing to thicken comes back as it was.
        let (block, size) = picture(40, 40, |x, y| {
            (10..30).contains(&x) && (10..30).contains(&y)
        });
        let options = FeatureOptions {
            size_mm: size,
            min_feature_mm: 0.4,
        };
        let same = thicken(&block, &options, Thicken::Both).unwrap();
        assert_eq!(same.passes, 0);
        assert!(same.field == block);
    }

    #[test]
    fn what_was_found_is_marked_for_a_person() {
        let (field, size) = picture(80, 40, |x, y| {
            let blocks = (5..35).contains(&y) && (5..40).contains(&x) && !(20..22).contains(&x);
            blocks || ((40..70).contains(&x) && (19..21).contains(&y))
        });
        let found = check(&field, size, 0.4);
        assert_eq!(
            (found.report.thin_strokes, found.report.narrow_gaps),
            (1, 1)
        );
        let Picture::Rgb8(marked) = found.highlighted() else {
            panic!("the marked picture is in colour");
        };
        assert_eq!(marked[(0, 0)], [255, 255, 255]);
        assert_eq!(marked[(10, 20)], [60, 60, 60]);
        assert_eq!(marked[(55, 20)], [224, 32, 32]);
        assert_eq!(marked[(20, 20)], [32, 96, 232]);
    }
}
