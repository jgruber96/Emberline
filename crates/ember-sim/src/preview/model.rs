//! The exposure model: what a raster for the laser does to the material,
//! worked out from the spot size and the line interval alone.
//!
//! # The model
//!
//! The laser draws a raster line by line. Row `j` is one pass of the beam
//! along `x`, at the height of the row's centre, and the beam is on while its
//! centre is over a pixel that is on (or at that pixel's share of full power,
//! for a raster that varies power).
//!
//! The beam is taken as a rectangle, the spot of the machine profile: `width`
//! along the pass and `height` across it, evenly bright. So a point of the
//! material is under the beam of a pass if it lies within half the spot's
//! height of the pass, and it then gets, from that pass, the share of a full
//! dwell during which the beam was on while over it: the average of the row
//! over the spot's width, centred on the point. Call the sum over passes the
//! **dose**; a dose of 1 is one whole pass of the beam at full power.
//!
//! The material is taken to saturate: it is fully marked by one whole pass,
//! and more exposure than that marks it no further. So
//!
//! ```text
//! mark(x, y) = min(1, dose(x, y))
//! ```
//!
//! Everything the preview shows about dots follows from that, with no number
//! in it that is not in the machine profile or the file:
//!
//! - **At an interval finer than the spot is high**, passes overlap. A dot
//!   then marks a band as high as the spot, not as high as its pixel, and
//!   mid-tones come out darker than the share of dots that are on.
//! - **At an interval coarser than the spot is high**, the passes do not
//!   touch, and an area that is fully on is left striped.
//! - **Along a pass**, the beam smears whatever is narrower than itself: a
//!   single pixel that is on is spread over its own width and the spot's, a
//!   line one pixel wide loses its edges, and lines closer together than the
//!   spot is wide run into one tone.
//!
//! It is a model, not a promise (brief section 4.5). It knows nothing of the
//! power, the speed or the material, which is why a preview can also be held
//! to a tone curve that was measured ([`super::tone`]).
//!
//! # How it is computed
//!
//! Exactly, not by sampling. Lengths are measured in cells, a cell being one
//! pixel of the raster. Along a pass the dose is a moving average of a row
//! that is constant over each cell, so it is a straight line between the
//! points where an edge of the averaging window crosses a cell boundary:
//! within a cell there are at most two such points, the same in every cell.
//! Across the passes the set of passes that reach a point changes at most
//! twice within a cell. So every cell is a grid of at most three by three
//! pieces, and within a piece the dose runs in a straight line along `x` and
//! does not change along `y`. The mean of `min(1, dose)` over a straight line
//! has a closed form.

use ember_core::error::{Error, Result};

/// How close to a cell boundary a breakpoint may fall and still count as on
/// it, in cells. Far below anything that could show; it only keeps a piece
/// from being a rounding error wide.
const SNAP: f64 = 1e-9;

/// The furthest the spot may reach, in cells either way. A spot of 2 mm at
/// 300 lines per cm is this; no laser this program is for comes near it.
const MAX_REACH: f64 = 32.0;

/// The size of the laser's spot as the preview draws it, in millimetres:
/// `width` along a pass of the beam (the machine's X), `height` across it.
///
/// [`Spot::of`] takes it from a laser module of the machine profile, which
/// is where "the real spot size" of brief section 4.5 is kept.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    width: f64,
    height: f64,
}

impl Spot {
    /// A spot `width_mm` along the pass and `height_mm` across it. Both must
    /// be finite and greater than zero.
    pub fn new(width_mm: f64, height_mm: f64) -> Result<Self> {
        let ok = |value: f64| value.is_finite() && value > 0.0;
        if ok(width_mm) && ok(height_mm) {
            Ok(Self {
                width: width_mm,
                height: height_mm,
            })
        } else {
            Err(Error::invalid(
                "spot",
                if ok(width_mm) { "height" } else { "width" },
                "must be greater than zero",
            ))
        }
    }

    /// The spot of a laser module: its
    /// [`effective_spot`](ember_core::machine::LaserModule::effective_spot),
    /// which is the longer axis both ways until the orientation of the spot
    /// has been confirmed on the machine.
    pub fn of(module: &ember_core::machine::LaserModule) -> Result<Self> {
        let size = module.effective_spot();
        Self::new(size.width.get(), size.height.get())
    }

    /// The extent along a pass of the beam, in millimetres.
    pub fn width(&self) -> f64 {
        self.width
    }

    /// The extent across the passes, in millimetres.
    pub fn height(&self) -> f64 {
        self.height
    }
}

/// The mean of `min(1, u)` as `u` runs in a straight line from `u0` to `u1`.
/// Neither may be negative.
pub(crate) fn mean_clamped(u0: f64, u1: f64) -> f64 {
    if u0 <= 1.0 && u1 <= 1.0 {
        0.5 * (u0 + u1)
    } else if u0 >= 1.0 && u1 >= 1.0 {
        1.0
    } else {
        let (low, high) = if u0 < u1 { (u0, u1) } else { (u1, u0) };
        // The share of the line that lies below saturation.
        let below = (1.0 - low) / (high - low);
        below * 0.5 * (low + 1.0) + (1.0 - below)
    }
}

/// The most pieces a cell is cut into along a pass, and so the most doses
/// [`Geometry::doses`] returns less one.
pub(crate) const MAX_PIECES: usize = 3;

/// The tables of the model for one pitch and one spot: where a cell is cut
/// into pieces, and what each piece is exposed by.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Geometry {
    /// Where a cell is cut along a pass, in cells from its left edge: from 0
    /// to 1, at most four values.
    pub xs: Vec<f64>,
    /// How many cells either side of a cell the spot reaches along a pass.
    pub reach: usize,
    /// `taps[k][d + reach]`: the share of a full dwell that the point at
    /// `xs[k]` of a cell gets from the cell `d` to its right, for `d` from
    /// `-reach` to `reach`. One row for each cut but the last, which is the
    /// first cut of the next cell.
    taps: Vec<Vec<f64>>,
    /// Where a cell is cut across the passes: from 0 to 1, at most four
    /// values.
    pub ys: Vec<f64>,
    /// For each band between two cuts, the passes that reach it: rows
    /// relative to the cell's own, first and last. First after last means
    /// none: a gap between passes that do not touch.
    pub rows: Vec<(i32, i32)>,
    /// The furthest row, either way, that reaches into a cell.
    pub row_reach: usize,
}

impl Geometry {
    /// The tables for a raster of pitch `pitch_mm` drawn with `spot`.
    pub fn new(pitch_mm: f64, spot: Spot) -> Result<Self> {
        let across = spot.width / pitch_mm;
        let down = spot.height / pitch_mm;
        let fits = |cells: f64| cells.is_finite() && cells / 2.0 <= MAX_REACH;
        if !(fits(across) && fits(down)) {
            return Err(Error::invalid(
                "preview",
                "spot",
                format!(
                    "a spot of {} x {} mm is more than {} lines across at a line interval of \
                     {pitch_mm} mm, which the preview does not model",
                    spot.width,
                    spot.height,
                    2.0 * MAX_REACH
                ),
            ));
        }

        // Along a pass. The window that is averaged is `across` cells wide;
        // its edges cross cell boundaries when the point is `fraction` or
        // `1 - fraction` of the way through a cell.
        let half = across / 2.0;
        let xs = cuts(&[half.fract(), 1.0 - half.fract()]);
        let reach = ((half - SNAP).ceil().max(1.0)) as usize;
        let taps = xs[..xs.len() - 1]
            .iter()
            .map(|&at| {
                (0..=2 * reach)
                    .map(|index| {
                        let cell = index as f64 - reach as f64;
                        let overlap = (at + half).min(cell + 1.0) - (at - half).max(cell);
                        overlap.max(0.0) / across
                    })
                    .collect()
            })
            .collect();

        // Across the passes. Pass `r` reaches the points within `half_down`
        // of `r + 0.5`.
        let half_down = down / 2.0;
        let ys = cuts(&[(0.5 + half_down).fract(), 1.0 - (0.5 + half_down).fract()]);
        let rows: Vec<(i32, i32)> = ys
            .windows(2)
            .map(|band| {
                let middle = 0.5 * (band[0] + band[1]);
                let first = (middle - 0.5 - half_down).floor() as i32 + 1;
                let last = (middle - 0.5 + half_down).ceil() as i32 - 1;
                (first, last)
            })
            .collect();
        let row_reach = rows
            .iter()
            .filter(|(first, last)| first <= last)
            .map(|(first, last)| first.unsigned_abs().max(last.unsigned_abs()) as usize)
            .max()
            .unwrap_or(0);

        Ok(Self {
            xs,
            reach,
            taps,
            ys,
            rows,
            row_reach,
        })
    }

    /// How many pieces a cell is cut into along a pass.
    pub fn pieces(&self) -> usize {
        self.xs.len() - 1
    }

    /// How many values a window passed to [`Geometry::doses`] holds: the
    /// cells from `reach` to the left of a cell to `reach + 1` to its right.
    pub fn window(&self) -> usize {
        2 * self.reach + 2
    }

    /// The doses at the cuts of a cell, first to last, for one band.
    ///
    /// `window` holds, for each cell from `reach` to the left of this one to
    /// `reach + 1` to its right, the sum over the band's passes of that
    /// cell's level. Returns as many doses as there are cuts.
    pub fn doses(&self, window: &[f64]) -> ([f64; MAX_PIECES + 1], usize) {
        debug_assert_eq!(window.len(), self.window());
        let mut doses = [0.0; MAX_PIECES + 1];
        let cells = 2 * self.reach + 1;
        for (dose, taps) in doses.iter_mut().zip(&self.taps) {
            *dose = dot(taps, &window[..cells]);
        }
        // The last cut of this cell is the first cut of the next.
        let pieces = self.pieces();
        doses[pieces] = dot(&self.taps[0], &window[1..]);
        (doses, pieces + 1)
    }

    /// The mean mark over a cell of one band, from the same window as
    /// [`Geometry::doses`].
    pub fn cell_mean(&self, window: &[f64]) -> f64 {
        let (doses, _) = self.doses(window);
        self.mean_of(&doses)
    }

    /// The mean mark over a cell whose doses at its cuts are `doses`.
    pub fn mean_of(&self, doses: &[f64; MAX_PIECES + 1]) -> f64 {
        let mut total = 0.0;
        for (piece, cut) in self.xs.windows(2).enumerate() {
            total += (cut[1] - cut[0]) * mean_clamped(doses[piece], doses[piece + 1]);
        }
        total
    }

    /// The mean mark of one band over a cell, for every pattern of on and
    /// off around it, if the patterns are few enough to list: at most
    /// `2^max_bits`. Pattern bit `row * columns + column` is the cell
    /// `column - reach` to the right in the band's pass number `row`, where
    /// `columns` is `2 * reach + 1`.
    pub fn table(&self, band: usize, max_bits: u32) -> Option<Vec<f64>> {
        let (first, last) = self.rows[band];
        if first > last {
            return Some(vec![0.0]);
        }
        let columns = 2 * self.reach + 1;
        let passes = (last - first + 1) as usize;
        let bits = (passes * columns) as u32;
        if bits > max_bits {
            return None;
        }
        let mut window = vec![0.0; self.window()];
        let table = (0u32..1 << bits)
            .map(|pattern| {
                for (column, value) in window[..columns].iter_mut().enumerate() {
                    let on = (0..passes)
                        .filter(|pass| pattern >> (pass * columns + column) & 1 == 1)
                        .count();
                    *value = on as f64;
                }
                self.cell_mean(&window)
            })
            .collect();
        Some(table)
    }
}

/// The dot product of two rows of equal length, summed left to right.
fn dot(taps: &[f64], levels: &[f64]) -> f64 {
    let mut sum = 0.0;
    for (tap, level) in taps.iter().zip(levels) {
        sum += tap * level;
    }
    sum
}

/// The cuts of a cell: 0, 1 and whichever of `inner` lie strictly between,
/// in order, with none closer than [`SNAP`] to another.
fn cuts(inner: &[f64]) -> Vec<f64> {
    let mut cuts = vec![0.0];
    let mut sorted: Vec<f64> = inner.to_vec();
    sorted.sort_by(f64::total_cmp);
    for at in sorted {
        let last = cuts[cuts.len() - 1];
        if at > last + SNAP && at < 1.0 - SNAP {
            cuts.push(at);
        }
    }
    cuts.push(1.0);
    cuts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry(across: f64, down: f64) -> Geometry {
        Geometry::new(1.0, Spot::new(across, down).unwrap()).unwrap()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    #[test]
    fn a_spot_must_have_a_size() {
        for (width, height, field) in [
            (0.0, 0.08, "width"),
            (0.08, 0.0, "height"),
            (-1.0, 0.08, "width"),
            (0.08, f64::NAN, "height"),
            (f64::INFINITY, 0.08, "width"),
        ] {
            let error = Spot::new(width, height).unwrap_err();
            assert_eq!(error.problems()[0].field, field, "{width} x {height}");
        }
        let spot = Spot::new(0.08, 0.06).unwrap();
        assert_eq!((spot.width(), spot.height()), (0.08, 0.06));
    }

    #[test]
    fn the_spot_of_a_module_is_its_effective_spot() {
        let profile = ember_core::machine::MachineProfile::default();
        // Unconfirmed, so the longer axis both ways, as the brief instructs.
        let blue = Spot::of(&profile.modules[0]).unwrap();
        assert_eq!((blue.width(), blue.height()), (0.08, 0.08));
        let infrared = Spot::of(&profile.modules[1]).unwrap();
        assert_eq!((infrared.width(), infrared.height()), (0.03, 0.03));
    }

    #[test]
    fn the_mean_of_a_clamped_line() {
        // Below saturation it is the plain mean.
        assert!(close(mean_clamped(0.0, 1.0), 0.5));
        assert!(close(mean_clamped(0.2, 0.6), 0.4));
        // Above it, 1.
        assert_eq!(mean_clamped(1.0, 3.0), 1.0);
        assert_eq!(mean_clamped(2.0, 2.0), 1.0);
        // Across it: from 0 to 2 the line is below 1 for half its length,
        // where it averages a half.
        assert!(close(mean_clamped(0.0, 2.0), 0.75));
        assert!(close(mean_clamped(2.0, 0.0), 0.75));
        // From 0.5 to 1.5: below for half, averaging 0.75.
        assert!(close(mean_clamped(0.5, 1.5), 0.875));
        assert_eq!(mean_clamped(0.0, 0.0), 0.0);
        // It agrees with adding the line up in small steps.
        for (u0, u1) in [
            (0.0, 5.0),
            (0.9, 1.1),
            (3.0, 0.25),
            (0.999, 1.0),
            (1.0, 1.001),
        ] {
            let steps = 200_000;
            let sum: f64 = (0..steps)
                .map(|step| {
                    let t = (f64::from(step) + 0.5) / f64::from(steps);
                    (u0 + (u1 - u0) * t).min(1.0)
                })
                .sum();
            let expected = sum / f64::from(steps);
            assert!(
                (mean_clamped(u0, u1) - expected).abs() < 1e-9,
                "{u0} to {u1}: {} vs {expected}",
                mean_clamped(u0, u1)
            );
        }
    }

    #[test]
    fn a_spot_the_size_of_a_pixel_cuts_a_cell_in_two_along_the_pass_only() {
        let g = geometry(1.0, 1.0);
        assert_eq!(g.xs, [0.0, 0.5, 1.0]);
        assert_eq!(g.reach, 1);
        // At a cell's left edge the window lies half on the cell before;
        // at its middle it is the cell itself.
        assert_eq!(g.taps, [vec![0.5, 0.5, 0.0], vec![0.0, 1.0, 0.0]]);
        assert_eq!(g.ys, [0.0, 1.0]);
        assert_eq!(g.rows, [(0, 0)]);
        assert_eq!(g.row_reach, 0);
        assert_eq!(g.window(), 4);
    }

    #[test]
    fn every_window_of_taps_adds_up_to_a_whole_dwell() {
        for across in [0.2, 0.5, 0.75, 1.0, 1.3, 1.6, 2.0, 2.4, 3.0, 7.77, 64.0] {
            let g = geometry(across, 1.0);
            assert!(g.pieces() <= MAX_PIECES, "{across}");
            for taps in &g.taps {
                assert_eq!(taps.len(), 2 * g.reach + 1);
                let sum: f64 = taps.iter().sum();
                assert!(close(sum, 1.0), "{across}: {taps:?}");
                assert!(taps.iter().all(|&tap| tap >= 0.0));
            }
            // The tap furthest to the right is always nothing at a cell's
            // left edge, which is what lets one window serve both ends.
            assert_eq!(g.taps[0][2 * g.reach], 0.0, "{across}");
            // The cuts run from 0 to 1 in order.
            assert_eq!((g.xs[0], g.xs[g.xs.len() - 1]), (0.0, 1.0));
            assert!(g.xs.windows(2).all(|pair| pair[1] > pair[0]));
        }
    }

    #[test]
    fn the_cuts_are_where_the_window_meets_a_cell_boundary() {
        // 1.6 cells wide: half is 0.8, so the edges cross at 0.2 and 0.8.
        let g = geometry(1.6, 1.0);
        assert_eq!(g.xs.len(), 4);
        assert!(close(g.xs[1], 0.2) && close(g.xs[2], 0.8), "{:?}", g.xs);
        assert_eq!(g.reach, 1);
        // Two whole cells wide: the edges cross only at the cell's own.
        let g = geometry(2.0, 1.0);
        assert_eq!(g.xs, [0.0, 1.0]);
        assert_eq!(g.reach, 1);
        assert_eq!(g.taps, [vec![0.5, 0.5, 0.0]]);
        // 2.4 wide: half is 1.2; cuts at 0.2 and 0.8, reaching two cells.
        let g = geometry(2.4, 1.0);
        assert!(close(g.xs[1], 0.2) && close(g.xs[2], 0.8), "{:?}", g.xs);
        assert_eq!(g.reach, 2);
        // A spot much narrower than a pixel still reaches the next cell
        // from the edge.
        let g = geometry(0.2, 1.0);
        assert!(close(g.xs[1], 0.1) && close(g.xs[2], 0.9), "{:?}", g.xs);
        assert_eq!(g.reach, 1);
    }

    #[test]
    fn the_bands_are_the_passes_that_reach_them() {
        // 1.6 cells high: the passes above and below reach 0.3 of the way in.
        let g = geometry(1.0, 1.6);
        assert_eq!(g.ys.len(), 4);
        assert!(close(g.ys[1], 0.3) && close(g.ys[2], 0.7), "{:?}", g.ys);
        assert_eq!(g.rows, [(-1, 0), (0, 0), (0, 1)]);
        assert_eq!(g.row_reach, 1);
        // 2.4 high: three passes reach the middle of a cell.
        let g = geometry(1.0, 2.4);
        assert!(close(g.ys[1], 0.3) && close(g.ys[2], 0.7), "{:?}", g.ys);
        assert_eq!(g.rows, [(-1, 0), (-1, 1), (0, 1)]);
        // Half a cell high: a gap above and below the pass.
        let g = geometry(1.0, 0.5);
        assert!(close(g.ys[1], 0.25) && close(g.ys[2], 0.75), "{:?}", g.ys);
        assert_eq!(g.rows, [(0, -1), (0, 0), (1, 0)]);
        assert_eq!(g.row_reach, 0);
        // Exactly two cells high: every point is under two passes.
        let g = geometry(1.0, 2.0);
        assert!(close(g.ys[1], 0.5), "{:?}", g.ys);
        assert_eq!(g.rows, [(-1, 0), (0, 1)]);
        // Three high: three passes everywhere.
        let g = geometry(1.0, 3.0);
        assert_eq!(g.ys, [0.0, 1.0]);
        assert_eq!(g.rows, [(-1, 1)]);
    }

    /// The share of the height of a cell that each pass count covers adds up
    /// to the spot's height in cells: every pass is as high as the spot.
    #[test]
    fn the_passes_over_a_cell_add_up_to_the_height_of_the_spot() {
        for down in [0.3, 0.5, 0.9, 1.0, 1.25, 1.6, 2.0, 2.4, 3.3, 10.0] {
            let g = geometry(1.0, down);
            let total: f64 =
                g.ys.windows(2)
                    .zip(&g.rows)
                    .map(|(band, &(first, last))| {
                        (band[1] - band[0]) * f64::from((last - first + 1).max(0))
                    })
                    .sum();
            assert!((total - down).abs() < 1e-9, "{down}: {total}");
        }
    }

    #[test]
    fn a_single_pixel_at_the_matched_interval_is_a_triangle_two_pixels_wide() {
        let g = geometry(1.0, 1.0);
        // The cell itself: half on at its edges, fully at its middle.
        let (doses, count) = g.doses(&[0.0, 1.0, 0.0, 0.0]);
        assert_eq!(count, 3);
        assert_eq!(&doses[..3], &[0.5, 1.0, 0.5]);
        assert!(close(g.cell_mean(&[0.0, 1.0, 0.0, 0.0]), 0.75));
        // The cells either side: from a half at the shared edge to nothing
        // at their middles.
        assert!(close(g.cell_mean(&[1.0, 0.0, 0.0, 0.0]), 0.125));
        assert!(close(g.cell_mean(&[0.0, 0.0, 1.0, 0.0]), 0.125));
        // In all, the area of one pixel: nothing is gained or lost.
        // And a run of pixels that are on is fully marked inside.
        assert_eq!(g.cell_mean(&[1.0, 1.0, 1.0, 1.0]), 1.0);
        // Pixels alternately on and off keep half the mark between them,
        // but no longer as on and off: the mark rises to full only at the
        // centre of a pixel that is on and falls to nothing only at the
        // centre of one that is off.
        assert!(close(g.cell_mean(&[1.0, 0.0, 1.0, 0.0]), 0.25));
        assert!(close(g.cell_mean(&[0.0, 1.0, 0.0, 1.0]), 0.75));
        let (doses, _) = g.doses(&[1.0, 0.0, 1.0, 0.0]);
        assert_eq!(&doses[..3], &[0.5, 0.0, 0.5]);
    }

    #[test]
    fn a_spot_two_pixels_wide_runs_alternate_pixels_into_one_tone() {
        let g = geometry(2.0, 1.0);
        for window in [[1.0, 0.0, 1.0, 0.0], [0.0, 1.0, 0.0, 1.0]] {
            let (doses, count) = g.doses(&window);
            assert_eq!(&doses[..count], &[0.5, 0.5]);
            assert!(close(g.cell_mean(&window), 0.5));
        }
    }

    #[test]
    fn exposure_from_two_passes_saturates() {
        let g = geometry(1.0, 2.0);
        // The window holds the sum of the two passes over each cell. Both
        // on: a dose of 2, and a mark of 1, not 2.
        assert_eq!(g.cell_mean(&[2.0, 2.0, 2.0, 2.0]), 1.0);
        // One of the two on is already a full mark.
        assert_eq!(g.cell_mean(&[1.0, 1.0, 1.0, 1.0]), 1.0);
        // A quarter of full power on both is half a dwell, and half a mark.
        assert!(close(g.cell_mean(&[0.5, 0.5, 0.5, 0.5]), 0.5));
    }

    #[test]
    fn the_table_is_the_cell_mean_of_every_pattern() {
        for (across, down) in [(1.0, 1.0), (1.6, 1.6), (2.4, 2.4), (0.6, 0.6), (2.0, 1.0)] {
            let g = geometry(across, down);
            let columns = 2 * g.reach + 1;
            for (band, &(first, last)) in g.rows.iter().enumerate() {
                let table = g.table(band, 16).unwrap();
                if first > last {
                    assert_eq!(table, [0.0]);
                    continue;
                }
                let passes = (last - first + 1) as usize;
                assert_eq!(table.len(), 1 << (passes * columns));
                // Nothing on, nothing marked; everything on, all of it.
                assert_eq!(table[0], 0.0);
                assert_eq!(table[table.len() - 1], 1.0, "{across} x {down} band {band}");
                // Spot checks against the window form, with a level in
                // the cell past the window's reach that must not count.
                for pattern in [1usize, 2, 5, table.len() / 2, table.len() - 2] {
                    let pattern = pattern % table.len();
                    let mut window = vec![0.0; g.window()];
                    for (column, value) in window.iter_mut().enumerate().take(columns) {
                        *value = (0..passes)
                            .filter(|pass| pattern >> (pass * columns + column) & 1 == 1)
                            .count() as f64;
                    }
                    window[columns] = 3.0;
                    assert_eq!(table[pattern], g.cell_mean(&window));
                }
                // More on is never less marked.
                for pattern in 0..table.len() {
                    for bit in 0..passes * columns {
                        if pattern >> bit & 1 == 0 {
                            assert!(table[pattern | 1 << bit] >= table[pattern]);
                        }
                    }
                }
            }
            assert!(g.table(0, 0).is_none() || g.rows[0].0 > g.rows[0].1);
        }
    }

    #[test]
    fn a_spot_far_larger_than_the_interval_is_refused() {
        let error = Geometry::new(0.01, Spot::new(1.0, 0.08).unwrap()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("which the preview does not model"),
            "{error}"
        );
        assert!(Geometry::new(0.0333, Spot::new(2.0, 2.0).unwrap()).is_ok());
    }
}
