//! Exposing a grid of levels through the model and adding the result up
//! over the pixels of a picture.
//!
//! The model ([`super::model`]) says how strongly every point is marked. A
//! preview pixel is the mean of that over the pixel's square. Because the
//! model is exact within each piece of a cell, the mean is exact too: no
//! point is sampled, so a dither never beats against the pixels of the
//! screen, at any zoom.
//!
//! Lengths here are in cells: one cell is one pixel of the raster.

use std::collections::VecDeque;

use ember_core::geometry::PixelSize;
use ember_core::raster::{BitImage, GrayImage};

use super::model::{Geometry, MAX_PIECES, mean_clamped};

/// The most pattern bits a band may have for its marks to be looked up
/// rather than worked out: 64 thousand patterns, half a megabyte.
const TABLE_BITS: u32 = 16;

/// A grid of levels from 0 (laser off) to 1 (full dwell at full power), one
/// for each pixel of the machine's grid.
pub(crate) trait Levels {
    /// The size of the grid.
    fn size(&self) -> PixelSize;

    /// Row `y` as on and off, if every level of the grid is 0 or 1.
    fn bits(&self, y: u32) -> Option<&[bool]>;

    /// Writes row `y` into `out`, which is as long as the grid is wide.
    fn fill(&self, y: u32, out: &mut [f64]);
}

impl Levels for BitImage {
    fn size(&self) -> PixelSize {
        Self::size(self)
    }

    fn bits(&self, y: u32) -> Option<&[bool]> {
        Some(self.row(y))
    }

    fn fill(&self, y: u32, out: &mut [f64]) {
        for (level, &on) in out.iter_mut().zip(self.row(y)) {
            *level = f64::from(u8::from(on));
        }
    }
}

impl Levels for GrayImage {
    fn size(&self) -> PixelSize {
        Self::size(self)
    }

    fn bits(&self, _y: u32) -> Option<&[bool]> {
        None
    }

    fn fill(&self, y: u32, out: &mut [f64]) {
        for (level, &power) in out.iter_mut().zip(self.row(y)) {
            *level = f64::from(power) / 255.0;
        }
    }
}

/// Where the picture lies on the grid: its top-left corner, the side of one
/// of its pixels, and its size in pixels. The corner and the side are in
/// cells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Frame {
    /// The left edge of the picture, in cells from the grid's left edge.
    pub x0: f64,
    /// The top edge of the picture, in cells from the grid's top edge.
    pub y0: f64,
    /// The side of one pixel of the picture, in cells.
    pub step: f64,
    /// Pixels across.
    pub width: usize,
    /// Pixels down.
    pub height: usize,
}

/// What [`expose`] adds up, each a row-major plane the size of the frame.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Exposure {
    /// The mean mark over each pixel, 0 to 1.
    pub mark: Vec<f64>,
    /// The mean over each pixel of what was asked of the laser, each level
    /// passed through the function given to [`expose`]. Empty if none was
    /// given.
    pub asked: Vec<f64>,
}

/// One row of the grid, kept while the rows around it are being exposed.
enum Kept<'a> {
    /// Levels, padded with `reach` cells of nothing either side.
    Levels(Vec<f64>),
    /// Bits, with the pattern of on and off around each cell of the span.
    Bits { row: &'a [bool], codes: Vec<u32> },
}

/// The rows of the grid that the band being exposed needs, in order.
struct Rows<'a> {
    levels: &'a dyn Levels,
    kept: VecDeque<(i64, Kept<'a>)>,
    /// Row buffers that are free to be used again.
    spare: Vec<Kept<'a>>,
    binary: bool,
    /// The first cell of the span, and how many cells it holds.
    first: i64,
    cells: usize,
    reach: i64,
    width: i64,
    height: i64,
}

impl<'a> Rows<'a> {
    /// Makes sure rows `from..=to` are kept and nothing before `from`.
    fn hold(&mut self, from: i64, to: i64) {
        while self.kept.front().is_some_and(|(row, _)| *row < from) {
            if let Some((_, buffer)) = self.kept.pop_front() {
                self.spare.push(buffer);
            }
        }
        let mut next = self.kept.back().map_or(from, |(row, _)| row + 1).max(from);
        while next <= to {
            if (0..self.height).contains(&next) {
                let kept = self.read(next as u32);
                self.kept.push_back((next, kept));
            }
            next += 1;
        }
    }

    fn read(&mut self, y: u32) -> Kept<'a> {
        let levels = self.levels;
        if self.binary
            && let Some(row) = levels.bits(y)
        {
            let mut codes = match self.spare.pop() {
                Some(Kept::Bits { codes, .. }) => codes,
                _ => Vec::new(),
            };
            codes.clear();
            codes.reserve(self.cells);
            let bit = |x: i64| u32::from((0..self.width).contains(&x) && row[x as usize]);
            // The pattern around the first cell, then slid along one cell
            // at a time.
            let columns = 2 * self.reach + 1;
            let mut code = 0u32;
            for column in 0..columns {
                code |= bit(self.first - self.reach + column) << column;
            }
            for cell in 0..self.cells as i64 {
                codes.push(code);
                code = code >> 1 | bit(self.first + cell + self.reach + 1) << (columns - 1);
            }
            return Kept::Bits { row, codes };
        }
        let padded = self.cells + 2 * self.reach as usize + 1;
        let mut buffer = match self.spare.pop() {
            Some(Kept::Levels(buffer)) => buffer,
            _ => Vec::new(),
        };
        buffer.clear();
        buffer.resize(padded, 0.0);
        // The buffer starts `reach` cells before the span. Read the whole
        // row once and copy the part that falls within the buffer.
        let mut whole = vec![0.0; self.width as usize];
        levels.fill(y, &mut whole);
        let start = self.first - self.reach;
        for (index, value) in buffer.iter_mut().enumerate() {
            let x = start + index as i64;
            if (0..self.width).contains(&x) {
                *value = whole[x as usize];
            }
        }
        Kept::Levels(buffer)
    }

    fn get(&self, row: i64) -> Option<&Kept<'a>> {
        let front = self.kept.front()?.0;
        // Rows outside the grid are not kept, so look the row up.
        let guess = (row - front) as usize;
        match self.kept.get(guess) {
            Some((found, kept)) if *found == row => Some(kept),
            _ => self
                .kept
                .iter()
                .find(|(found, _)| *found == row)
                .map(|(_, kept)| kept),
        }
    }
}

/// Exposes `levels` through `geometry` and adds the mark up over the pixels
/// of `frame`. If `asked` is given, also adds up, over the same pixels, the
/// levels themselves, each passed through it.
pub(crate) fn expose(
    levels: &dyn Levels,
    geometry: &Geometry,
    frame: &Frame,
    asked: Option<&dyn Fn(f64) -> f64>,
) -> Exposure {
    let pixels = frame.width * frame.height;
    let mut exposure = Exposure {
        mark: vec![0.0; pixels],
        asked: if asked.is_some() {
            vec![0.0; pixels]
        } else {
            Vec::new()
        },
    };
    let size = levels.size();
    let (width, height) = (i64::from(size.width), i64::from(size.height));
    let reach = geometry.reach as i64;
    let row_reach = geometry.row_reach as i64;

    // The cells the picture can see, with the spill of the spot past the
    // edge of the grid.
    let right = frame.x0 + frame.width as f64 * frame.step;
    let bottom = frame.y0 + frame.height as f64 * frame.step;
    let first_cell = (frame.x0.floor() as i64).max(-reach);
    let end_cell = (right.ceil() as i64).min(width + reach);
    let first_row = (frame.y0.floor() as i64).max(-row_reach);
    let end_row = (bottom.ceil() as i64).min(height + row_reach);
    if first_cell >= end_cell || first_row >= end_row {
        return exposure;
    }
    let cells = (end_cell - first_cell) as usize;

    // Where each cell boundary of the span falls in the picture, in pixels.
    let edges: Vec<f64> = (0..=cells)
        .map(|index| ((first_cell + index as i64) as f64 - frame.x0) / frame.step)
        .collect();
    // The pixel column each cell lies wholly within, if it does.
    let columns: Vec<Option<usize>> = edges
        .windows(2)
        .map(|edge| {
            let column = edge[0].floor();
            (column >= 0.0 && edge[1] <= column + 1.0 && (column as usize) < frame.width)
                .then_some(column as usize)
        })
        .collect();

    // Marks can be looked up when every level is on or off and every band
    // has few enough patterns.
    let tables: Option<Vec<Vec<f64>>> = if levels.bits(0).is_some() {
        (0..geometry.rows.len())
            .map(|band| geometry.table(band, TABLE_BITS))
            .collect()
    } else {
        None
    };
    let pattern_columns = (2 * reach + 1) as u32;

    let mut rows = Rows {
        levels,
        kept: VecDeque::new(),
        spare: Vec::new(),
        binary: tables.is_some(),
        first: first_cell,
        cells,
        reach,
        width,
        height,
    };
    // A cell is this many pixels of the picture wide.
    let cell_px = 1.0 / frame.step;
    let mut across = vec![0.0; frame.width];
    let mut summed = vec![0.0; cells + 2 * reach as usize + 1];
    let window = geometry.window();
    let mut small = vec![0.0; window];
    let mut asked_row = vec![0.0; frame.width];

    for row in first_row..end_row {
        rows.hold(row - row_reach, row + row_reach);

        for (band, &(first_pass, last_pass)) in geometry.rows.iter().enumerate() {
            if first_pass > last_pass {
                continue;
            }
            let top = (row as f64 + geometry.ys[band] - frame.y0) / frame.step;
            let below = (row as f64 + geometry.ys[band + 1] - frame.y0) / frame.step;
            if below <= 0.0 || top >= frame.height as f64 {
                continue;
            }
            let passes: Vec<&Kept<'_>> = (first_pass..=last_pass)
                .filter_map(|pass| rows.get(row + i64::from(pass)))
                .collect();
            if passes.is_empty() {
                continue;
            }
            across.fill(0.0);

            match &tables {
                Some(tables) => {
                    let table = &tables[band];
                    // Each pass has its place in the pattern, whether or
                    // not its row is within the grid.
                    let placed: Vec<(u32, &[bool], &[u32])> = (first_pass..=last_pass)
                        .enumerate()
                        .filter_map(|(place, pass)| match rows.get(row + i64::from(pass)) {
                            Some(Kept::Bits { row, codes }) => {
                                Some((place as u32 * pattern_columns, *row, codes.as_slice()))
                            }
                            _ => None,
                        })
                        .collect();
                    for cell in 0..cells {
                        let mut pattern = 0u32;
                        for (shift, _, codes) in &placed {
                            pattern |= codes[cell] << shift;
                        }
                        if pattern == 0 {
                            continue;
                        }
                        match columns[cell] {
                            Some(column) => across[column] += table[pattern as usize] * cell_px,
                            None => {
                                // A cell that lies across a pixel boundary
                                // is worked out piece by piece.
                                let at = first_cell + cell as i64;
                                for (offset, value) in small.iter_mut().enumerate() {
                                    let x = at - reach + offset as i64;
                                    *value = if (0..width).contains(&x) {
                                        placed.iter().filter(|(_, row, _)| row[x as usize]).count()
                                            as f64
                                    } else {
                                        0.0
                                    };
                                }
                                let (doses, _) = geometry.doses(&small);
                                spread(geometry, &doses, edges[cell], edges[cell + 1], &mut across);
                            }
                        }
                    }
                }
                None => {
                    summed.fill(0.0);
                    for kept in &passes {
                        if let Kept::Levels(levels) = kept {
                            for (sum, level) in summed.iter_mut().zip(levels) {
                                *sum += level;
                            }
                        }
                    }
                    for cell in 0..cells {
                        let around = &summed[cell..cell + window];
                        match columns[cell] {
                            Some(column) => across[column] += geometry.cell_mean(around) * cell_px,
                            None => {
                                let (doses, _) = geometry.doses(around);
                                spread(geometry, &doses, edges[cell], edges[cell + 1], &mut across);
                            }
                        }
                    }
                }
            }
            // `across` holds lengths in pixels of the picture; the band's
            // height is shared out among the pixel rows it crosses.
            share_down(&across, top, below, frame, &mut exposure.mark);
        }

        if let Some(asked) = asked
            && (0..height).contains(&row)
        {
            let top = (row as f64 - frame.y0) / frame.step;
            let below = (row as f64 + 1.0 - frame.y0) / frame.step;
            if below > 0.0 && top < frame.height as f64 {
                asked_row.fill(0.0);
                let kept = rows.get(row);
                for cell in 0..cells {
                    let x = first_cell + cell as i64;
                    if !(0..width).contains(&x) {
                        continue;
                    }
                    let level = match kept {
                        Some(Kept::Bits { row, .. }) => f64::from(u8::from(row[x as usize])),
                        Some(Kept::Levels(levels)) => levels[cell + reach as usize],
                        None => 0.0,
                    };
                    let value = asked(level);
                    if value == 0.0 {
                        continue;
                    }
                    match columns[cell] {
                        Some(column) => asked_row[column] += value * cell_px,
                        None => {
                            let (from, to) = (edges[cell], edges[cell + 1]);
                            let first = from.floor().max(0.0) as usize;
                            for (column, sum) in asked_row.iter_mut().enumerate().skip(first) {
                                let low = from.max(column as f64);
                                let high = to.min(column as f64 + 1.0);
                                if high <= low {
                                    break;
                                }
                                *sum += value * (high - low);
                            }
                        }
                    }
                }
                share_down(&asked_row, top, below, frame, &mut exposure.asked);
            }
        }
    }
    exposure
}

/// Adds the marks of one cell of one band, whose doses at its cuts are
/// `doses`, to the pixel columns it crosses. `from` and `to` are the cell's
/// edges in pixels of the picture; what is added is a length in pixels.
fn spread(
    geometry: &Geometry,
    doses: &[f64; MAX_PIECES + 1],
    from: f64,
    to: f64,
    across: &mut [f64],
) {
    let cell = to - from;
    for (piece, cut) in geometry.xs.windows(2).enumerate() {
        let (start, end) = (from + cut[0] * cell, from + cut[1] * cell);
        let (dose_start, dose_end) = (doses[piece], doses[piece + 1]);
        if end <= 0.0 || start >= across.len() as f64 || (dose_start == 0.0 && dose_end == 0.0) {
            continue;
        }
        let first = start.floor().max(0.0) as usize;
        for (column, sum) in across.iter_mut().enumerate().skip(first) {
            let low = start.max(column as f64);
            let high = end.min(column as f64 + 1.0);
            if high <= low {
                break;
            }
            let at = |x: f64| dose_start + (dose_end - dose_start) * ((x - start) / (end - start));
            *sum += (high - low) * mean_clamped(at(low), at(high));
        }
    }
}

/// Adds `across`, the lengths in pixels that one stretch of rows contributes
/// to each pixel column, to the pixel rows between `top` and `below` (in
/// pixels of the picture), each in proportion to how much of the stretch
/// lies within it. A pixel's area is 1, so the result is a mean.
fn share_down(across: &[f64], top: f64, below: f64, frame: &Frame, plane: &mut [f64]) {
    let first = top.floor().max(0.0) as usize;
    for row in first..frame.height {
        let low = top.max(row as f64);
        let high = below.min(row as f64 + 1.0);
        if high <= low {
            break;
        }
        let share = high - low;
        let start = row * frame.width;
        for (pixel, &length) in plane[start..start + frame.width].iter_mut().zip(across) {
            *pixel += share * length;
        }
    }
}
