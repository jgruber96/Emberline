//! Welding: the outlines of a filled layer merged where they overlap, so
//! that no part of the layer is drawn twice.
//!
//! # Why
//!
//! Emberline's filled artwork follows the non-zero rule (decision 9): where
//! two outlines overlap, the overlap is filled. xTool Studio fills as if by
//! the even-odd rule, and engraves such an overlap as a hole
//! (`docs/xtool-facts.md`, "Overlapping outlines cut holes"). Letters that
//! touch in a tight monogram or a joined script, a font whose letters are
//! built of overlapping parts, a trace with shapes on top of each other: all
//! of them would come out with holes where they cross.
//!
//! So [`crate::svg::write()`] welds every filled layer before writing it. A
//! welded layer has no part covered more than once: its outlines do not
//! cross, each hole runs the other way to the outline it is cut from, and
//! it fills the same by either rule. What it fills is what the layer filled
//! before, by the non-zero rule, to within [`TOLERANCE_MM`] and the grid's
//! rounding.
//!
//! # What changes, and what does not
//!
//! - **A layer with nothing covered twice is left exactly as it is**, curves,
//!   paths and all. Most artwork is like that, and its files do not change.
//! - In a layer that needs welding, **an outline that nothing touches or
//!   comes near keeps its curves**, and comes out exactly as it went in,
//!   turned round if need be.
//! - **The outlines that overlap are flattened** to straight lines that
//!   stay within [`TOLERANCE_MM`] of the curves, and the union is taken of
//!   those. Carrying cubic Béziers through the union would mean cutting
//!   curves where they cross other curves, which has no exact answer, and
//!   the welded edges would then only be as good as that answer. Straight
//!   lines can be cut exactly. Two micrometres is a fifteenth of the
//!   finest spot the S1 has (the infrared module's, 0.03 mm) and a
//!   fortieth of the blue module's, so the lines cannot be seen in a burn;
//!   the price is more points in the file where outlines were welded.
//! - The welded layer is laid out the same way every time: each outline,
//!   running clockwise as drawn, with its holes, running the other way, as
//!   one path, in the order of the paths they came from.
//! - Scored layers are lines, not areas, and are never changed.
//!
//! # How
//!
//! Each step is a published method, written here from its description; the
//! module that does it names the paper.
//!
//! 1. Every outline of the layer is flattened and put on the file's grid of
//!    a tenth of a micrometre, where all later arithmetic is exact.
//! 2. **Snap rounding** (`weld/snap.rs`; Hobby 1999, Halperin and Packer
//!    2002) cuts the edges where they cross, keeping every point on the
//!    grid, without letting the rounding make a new crossing.
//! 3. **The arrangement** (`weld/arrangement.rs`; de Berg et al.) joins the
//!    pieces into a planar map and finds the winding number of every
//!    region.
//! 4. **The result** (`weld/trace.rs`; Martinez, Rueda and Feito 2009) is
//!    the edges with a winding number of zero on one side only, joined into
//!    contours.
//!
//! The steps check what they rely on, and a check that fails is reported as
//! an error rather than written as a wrong file.

mod arrangement;
mod exact;
mod grid;
mod snap;
mod trace;

use ember_core::error::{Error, Problems, Result};
use ember_core::job::Operation;
use ember_core::vector::{Contour, VectorArt, VectorLayer};

use crate::svg::SCALE;
use arrangement::Arrangement;
use exact::GridPoint;
use grid::Cells;
use snap::Edge;

/// How far a welded outline may stray from the curve it was drawn from, in
/// millimetres: two micrometres.
///
/// It is the tolerance of the flattening. The only other inexact step is
/// the rounding to the file's grid: snap rounding bends an edge through
/// the centre of each grid square it passes near, which moves it by at
/// most seven hundredths of a micrometre; where a bent piece passes near
/// another such square it is bent again. Halperin and Packer note that
/// this repeated bending has no fixed bound in theory. In practice it is a
/// few grid squares at most, far below the tolerance, and the tests check
/// that welded layers fill as the artwork did.
pub const TOLERANCE_MM: f64 = 0.002;

/// How near an outline may come to anything else and still keep its curves
/// in a layer that is welded, in grid units: twice the tolerance, and a
/// little over a grid unit each side for the rounding.
///
/// A curve strays no more than the tolerance from its flattened edges, and
/// flattened edges this far apart then leave room for both curves. Two
/// limits: neighbouring edges of one outline are not measured against
/// each other, since they meet at a corner by design, so the curves either
/// side of a needle-sharp corner may come within the tolerance of each
/// other; and the room assumes that the welded edges nearby moved by
/// about a grid square in rounding (see [`TOLERANCE_MM`]), and the margin
/// is some twenty grid squares. The first can leave a sliver narrower than
/// the tolerance; the second is the theoretical case only.
const CLEARANCE: f64 = 2.0 * TOLERANCE_MM * SCALE + 2.0;

/// The artwork with every filled layer welded; see the module's notes.
/// Scored layers are kept as they are. Fails for artwork that is not valid,
/// and for artwork that reaches more than 27 kilometres from its page's
/// corner.
pub fn weld(art: &VectorArt) -> Result<VectorArt> {
    art.validate()?;
    let mut problems = Problems::new();
    let mut layers = Vec::with_capacity(art.layers.len());
    for (index, layer) in art.layers.iter().enumerate() {
        match weld_layer(layer) {
            Ok(welded) => layers.push(welded),
            Err(Error::Invalid {
                problems: found, ..
            }) => {
                problems.scope(&format!("layers[{index}]"), |p| {
                    for problem in found {
                        p.add(&problem.field, problem.message);
                    }
                });
            }
            Err(other) => return Err(other),
        }
    }
    problems.finish("vector artwork")?;
    Ok(VectorArt {
        size_mm: art.size_mm,
        layers,
    })
}

/// Whether some part of a filled layer is covered more than once, so that
/// the even-odd rule, by which xTool Studio fills, would leave a hole where
/// the non-zero rule fills. Judged on the outlines flattened to within
/// [`TOLERANCE_MM`]. A scored layer has nothing covered and gives `false`.
///
/// After [`weld`] this is `false` for every layer.
pub fn has_overlaps(layer: &VectorLayer) -> Result<bool> {
    if layer.operation != Operation::FillEngrave {
        return Ok(false);
    }
    Ok(match Analysis::of(layer)? {
        Some(analysis) => !analysis.map.covered_at_most_once(),
        None => false,
    })
}

/// The layer, welded if it is a filled layer with something covered more
/// than once, and otherwise as it was.
fn weld_layer(layer: &VectorLayer) -> Result<VectorLayer> {
    if layer.operation != Operation::FillEngrave {
        return Ok(layer.clone());
    }
    let Some(analysis) = Analysis::of(layer)? else {
        return Ok(layer.clone());
    };
    if analysis.map.covered_at_most_once() {
        return Ok(layer.clone());
    }
    let origins = trace::Origins {
        edges: &analysis.edges,
        ring_lengths: &analysis.ring_lengths,
        crowded: &analysis.crowded,
        contours: &analysis.contours,
    };
    Ok(VectorLayer {
        name: layer.name.clone(),
        operation: layer.operation,
        paths: trace::paths(&analysis.map, &origins, SCALE)?,
    })
}

/// A filled layer taken apart: its outlines flattened onto the grid, cut
/// where they cross, and made into a map with winding numbers.
struct Analysis<'a> {
    edges: Vec<Edge>,
    ring_lengths: Vec<u32>,
    crowded: Vec<bool>,
    contours: Vec<&'a Contour>,
    map: Arrangement,
}

impl<'a> Analysis<'a> {
    /// The analysis of `layer`, or `None` if it has no outline that
    /// encloses anything.
    fn of(layer: &'a VectorLayer) -> Result<Option<Self>> {
        let mut edges = Vec::new();
        let mut ring_lengths = Vec::new();
        let mut contours = Vec::new();
        for contour in layer.paths.iter().flat_map(|path| &path.contours) {
            let ring = on_grid(contour)?;
            if ring.len() < 3 {
                // Fewer than three points enclose nothing.
                continue;
            }
            let number = ring_lengths.len() as u32;
            for index in 0..ring.len() {
                edges.push(Edge {
                    a: ring[index],
                    b: ring[(index + 1) % ring.len()],
                    ring: number,
                    index: index as u32,
                });
            }
            ring_lengths.push(ring.len() as u32);
            contours.push(contour);
        }
        if edges.is_empty() {
            return Ok(None);
        }

        // The cells reach a little past everything, for the clearance and
        // for crossings rounded outwards.
        let reach = CLEARANCE.ceil() as i64 + 2;
        let (mut min, mut max) = (edges[0].a, edges[0].a);
        let mut length = 0.0;
        for edge in &edges {
            min = GridPoint::new(min.x.min(edge.a.x), min.y.min(edge.a.y));
            max = GridPoint::new(max.x.max(edge.a.x), max.y.max(edge.a.y));
            let (dx, dy) = ((edge.b.x - edge.a.x) as f64, (edge.b.y - edge.a.y) as f64);
            length += (dx * dx + dy * dy).sqrt();
        }
        let cells = Cells::over(
            GridPoint::new(min.x - reach, min.y - reach),
            GridPoint::new(max.x + reach, max.y + reach),
            edges.len(),
            length / edges.len() as f64,
        );
        let snapped = snap::snap(&edges, &ring_lengths, &cells, CLEARANCE)?;
        let map = Arrangement::new(&snapped.pieces, &cells)?;
        Ok(Some(Self {
            edges,
            ring_lengths,
            crowded: snapped.crowded,
            contours,
            map,
        }))
    }
}

/// A closed contour flattened to within the tolerance and put on the grid,
/// with no point repeated after itself and the closing point left implied.
fn on_grid(contour: &Contour) -> Result<Vec<GridPoint>> {
    let limit = exact::LIMIT as f64;
    let too_far = || {
        Error::invalid(
            "vector artwork",
            "",
            "reaches more than 27 km from the corner of its page, too far to weld",
        )
    };
    // Checked on the exact bounds first, before flattening: a curve
    // kilometres long would be flattened into more points than there is
    // memory for.
    let bounds = contour.bounds();
    let reach = limit / SCALE;
    if ![bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y]
        .iter()
        .all(|coordinate| coordinate.abs() <= reach)
    {
        return Err(too_far());
    }
    let mut ring: Vec<GridPoint> = Vec::new();
    for point in contour.flatten(TOLERANCE_MM) {
        let (x, y) = ((point.x * SCALE).round(), (point.y * SCALE).round());
        if !(x.abs() <= limit && y.abs() <= limit) {
            return Err(too_far());
        }
        let point = GridPoint::new(x as i64, y as i64);
        if ring.last() != Some(&point) {
            ring.push(point);
        }
    }
    while ring.len() > 1 && ring.last() == ring.first() {
        ring.pop();
    }
    Ok(ring)
}

#[cfg(test)]
mod tests;
