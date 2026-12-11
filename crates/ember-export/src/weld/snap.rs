//! Snap rounding: the edges of a layer cut wherever they cross, with every
//! new point on the file's grid and no crossing left anywhere.
//!
//! A crossing of two edges seldom falls on a grid point, and rounding it to
//! the nearest one moves the edges a little, which can make them cross
//! something else. Snap rounding is the published way out of that circle:
//!
//! - J. D. Hobby, "Practical segment intersection with finite precision
//!   output", *Computational Geometry* 13 (1999), 199-214. Every pixel that
//!   holds a vertex or a crossing is **hot**, and every edge is redrawn
//!   through the centre of each hot pixel it passes through, in the order
//!   it meets them. No two of the redrawn pieces cross.
//! - D. Halperin and E. Packer, "Iterated snap rounding", *Computational
//!   Geometry* 23 (2002), 209-225. Each redrawn piece is then checked again
//!   against the hot pixels and redrawn in turn, until none passes through a
//!   hot pixel other than those at its ends. Every vertex then lies at least
//!   half a pixel from every edge it is not on, so rounding the result again
//!   changes nothing, which is what makes welding a welded layer a no-op.
//!
//! Written here from those descriptions. The pieces are then checked: two
//! pieces that cross, or a vertex in the middle of a piece, would be a fault
//! of this code, and is reported rather than written.

use ember_core::error::{Error, Result};

use super::exact::{self, GridPoint, Ratio};
use super::grid::{Buckets, Cells};

/// One edge of a flattened outline: from `a` to `b`, the `index`th edge of
/// the outline `ring`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Edge {
    pub(super) a: GridPoint,
    pub(super) b: GridPoint,
    pub(super) ring: u32,
    pub(super) index: u32,
}

/// A piece of an edge after rounding: from `from` to `to`, part of the edge
/// numbered `edge`, the whole of it if `whole`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Piece {
    pub(super) from: GridPoint,
    pub(super) to: GridPoint,
    pub(super) edge: u32,
    pub(super) whole: bool,
}

/// What snap rounding found and made.
pub(super) struct Snapped {
    /// The pieces, in the order of the edges they came from.
    pub(super) pieces: Vec<Piece>,
    /// For each outline, whether anything else comes within the clearance
    /// asked for: another outline, or a part of itself that does not join
    /// on.
    pub(super) crowded: Vec<bool>,
}

/// Rounds `edges`, which come from `ring_lengths.len()` closed outlines of
/// the given numbers of edges, over `cells`; and notes which outlines have
/// something within `clearance` grid units, or at that distance.
pub(super) fn snap(
    edges: &[Edge],
    ring_lengths: &[u32],
    cells: &Cells,
    clearance: f64,
) -> Result<Snapped> {
    let edge_buckets = bucket_segments(cells, edges.iter().map(|e| (e.a, e.b)), clearance);

    // Every pair of edges that might cross or come near, each pair once.
    let mut hot: Vec<GridPoint> = edges.iter().map(|edge| edge.a).collect();
    let mut crowded = vec![false; ring_lengths.len()];
    let mut seen = vec![u32::MAX; edges.len()];
    for (i, first) in edges.iter().enumerate() {
        cells.along(first.a, first.b, clearance, |cell| {
            for &j in edge_buckets.in_cell(cell) {
                let j_index = j as usize;
                if j_index <= i || seen[j_index] == i as u32 {
                    continue;
                }
                seen[j_index] = i as u32;
                let second = &edges[j_index];
                if adjacent(first, second, ring_lengths) {
                    // Joined end to end: they meet, and are not crowding
                    // each other for it.
                    continue;
                }
                if let Some(point) = exact::crossing(first.a, first.b, second.a, second.b) {
                    hot.push(point);
                }
                if distance(first, second) <= clearance {
                    crowded[first.ring as usize] = true;
                    crowded[second.ring as usize] = true;
                }
            }
        });
    }
    hot.sort_unstable();
    hot.dedup();

    let hot_buckets = Buckets::new(
        cells,
        hot.iter()
            .enumerate()
            .map(|(index, &point)| (cells.of_point(point), index as u32))
            .collect(),
    );
    let mut pieces = Vec::with_capacity(edges.len());
    let mut chain = Vec::new();
    for (index, edge) in edges.iter().enumerate() {
        chain.clear();
        route(edge.a, edge.b, &hot, &hot_buckets, cells, &mut chain)?;
        let whole = chain.len() == 2;
        for pair in chain.windows(2) {
            pieces.push(Piece {
                from: pair[0],
                to: pair[1],
                edge: index as u32,
                whole,
            });
        }
    }
    Ok(Snapped { pieces, crowded })
}

/// Lists segments by the cells within `margin` of them.
pub(super) fn bucket_segments(
    cells: &Cells,
    segments: impl Iterator<Item = (GridPoint, GridPoint)>,
    margin: f64,
) -> Buckets {
    let mut pairs = Vec::new();
    for (index, (a, b)) in segments.enumerate() {
        cells.along(a, b, margin, |cell| pairs.push((cell, index as u32)));
    }
    Buckets::new(cells, pairs)
}

/// Whether two edges follow one another in the same outline.
fn adjacent(first: &Edge, second: &Edge, ring_lengths: &[u32]) -> bool {
    if first.ring != second.ring {
        return false;
    }
    let length = ring_lengths[first.ring as usize];
    let next = |index: u32| (index + 1) % length;
    next(first.index) == second.index || next(second.index) == first.index
}

/// The distance between two edges in grid units, closely enough to compare
/// with a clearance: zero if they meet.
fn distance(first: &Edge, second: &Edge) -> f64 {
    let touches = |edge: &Edge, point: GridPoint| {
        point == edge.a || point == edge.b || exact::strictly_inside(edge.a, edge.b, point)
    };
    if exact::crossing(first.a, first.b, second.a, second.b).is_some()
        || touches(first, second.a)
        || touches(first, second.b)
        || touches(second, first.a)
        || touches(second, first.b)
    {
        return 0.0;
    }
    [
        point_to_segment(second.a, first),
        point_to_segment(second.b, first),
        point_to_segment(first.a, second),
        point_to_segment(first.b, second),
    ]
    .into_iter()
    .fold(f64::INFINITY, f64::min)
}

fn point_to_segment(point: GridPoint, edge: &Edge) -> f64 {
    let (dx, dy) = ((edge.b.x - edge.a.x) as f64, (edge.b.y - edge.a.y) as f64);
    let (px, py) = ((point.x - edge.a.x) as f64, (point.y - edge.a.y) as f64);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        ((px * dx + py * dy) / length).clamp(0.0, 1.0)
    };
    let (ex, ey) = (px - t * dx, py - t * dy);
    (ex * ex + ey * ey).sqrt()
}

/// Redraws the segment from `a` to `b` through the hot pixels it passes, and
/// each piece of that through the hot pixels it passes, and so on, leaving
/// the points in `chain` from `a` to `b`.
fn route(
    a: GridPoint,
    b: GridPoint,
    hot: &[GridPoint],
    buckets: &Buckets,
    cells: &Cells,
    chain: &mut Vec<GridPoint>,
) -> Result<()> {
    chain.push(a);
    // Pieces still to be checked, the next one last.
    let mut pending = vec![(a, b)];
    let mut passed: Vec<(Ratio, GridPoint)> = Vec::new();
    // Each piece checked either stands or is split at the hot pixels it
    // passes, and Halperin and Packer show that this ends; the budget is
    // generous, and running out of it would be a fault of this code.
    let mut budget = 4 * hot.len() + 64;
    while let Some((from, to)) = pending.pop() {
        budget = budget.checked_sub(1).ok_or_else(|| {
            Error::unsupported(
                "welding these overlapping outlines: rounding them to the file's grid did not \
                 settle",
            )
        })?;
        passed.clear();
        // Half a pixel and a little more: a pixel this segment passes has
        // its centre that near.
        cells.along(from, to, 1.0, |cell| {
            for &index in buckets.in_cell(cell) {
                let pixel = hot[index as usize];
                if pixel != from
                    && pixel != to
                    && let Some(entry) = exact::pixel_entry(from, to, pixel)
                {
                    passed.push((entry, pixel));
                }
            }
        });
        if passed.is_empty() {
            chain.push(to);
            continue;
        }
        passed.sort_by(|x, y| x.0.cmp(y.0));
        // The pieces through the pixels passed, pushed last first so that
        // they are checked in order from `from`.
        let stops: Vec<GridPoint> = std::iter::once(from)
            .chain(passed.iter().map(|&(_, pixel)| pixel))
            .chain(std::iter::once(to))
            .collect();
        for pair in stops.windows(2).rev() {
            pending.push((pair[0], pair[1]));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i64, y: i64) -> GridPoint {
        GridPoint::new(x, y)
    }

    fn ring_edges(rings: &[Vec<GridPoint>]) -> (Vec<Edge>, Vec<u32>) {
        let mut edges = Vec::new();
        for (ring, points) in rings.iter().enumerate() {
            for index in 0..points.len() {
                edges.push(Edge {
                    a: points[index],
                    b: points[(index + 1) % points.len()],
                    ring: ring as u32,
                    index: index as u32,
                });
            }
        }
        let lengths = rings.iter().map(|ring| ring.len() as u32).collect();
        (edges, lengths)
    }

    fn snapped(rings: &[Vec<GridPoint>], clearance: f64) -> Snapped {
        let (edges, lengths) = ring_edges(rings);
        let all: Vec<GridPoint> = rings.iter().flatten().copied().collect();
        let min = p(
            all.iter().map(|q| q.x).min().unwrap() - 2,
            all.iter().map(|q| q.y).min().unwrap() - 2,
        );
        let max = p(
            all.iter().map(|q| q.x).max().unwrap() + 2,
            all.iter().map(|q| q.y).max().unwrap() + 2,
        );
        let cells = Cells::over(min, max, edges.len(), 1.0);
        snap(&edges, &lengths, &cells, clearance).unwrap()
    }

    #[test]
    fn crossing_edges_are_cut_where_they_cross() {
        // Two squares overlapping by a corner: their edges cross at (10, 5)
        // and (5, 10).
        let first = vec![p(0, 0), p(10, 0), p(10, 10), p(0, 10)];
        let second = vec![p(5, 5), p(15, 5), p(15, 15), p(5, 15)];
        let result = snapped(&[first, second], 0.0);
        let cut: Vec<(GridPoint, GridPoint)> = result
            .pieces
            .iter()
            .filter(|piece| !piece.whole)
            .map(|piece| (piece.from, piece.to))
            .collect();
        assert!(cut.contains(&(p(10, 0), p(10, 5))));
        assert!(cut.contains(&(p(10, 5), p(10, 10))));
        assert!(cut.contains(&(p(5, 5), p(10, 5))));
        assert!(cut.contains(&(p(10, 5), p(15, 5))));
        assert_eq!(cut.len(), 8);
        assert_eq!(result.pieces.len(), 12);
        assert_eq!(result.crowded, [true, true]);
    }

    #[test]
    fn a_crossing_between_grid_points_is_rounded_and_nearby_edges_follow() {
        // Two triangles whose edges cross at (2.5, 2.5), between grid
        // points.
        let first = vec![p(0, 0), p(5, 5), p(0, 5)];
        let second = vec![p(5, 0), p(0, 5), p(5, 5)];
        let result = snapped(&[first, second], 0.0);
        // Every piece runs between grid points that are vertices or
        // rounded crossings, and none crosses another.
        for (i, x) in result.pieces.iter().enumerate() {
            for y in &result.pieces[i + 1..] {
                assert_eq!(exact::crossing(x.from, x.to, y.from, y.to), None);
                for point in [y.from, y.to] {
                    assert!(!exact::strictly_inside(x.from, x.to, point), "{x:?} {y:?}");
                }
            }
        }
    }

    #[test]
    fn outlines_apart_are_not_crowded() {
        // Two squares 100 across, 200 apart.
        let first = vec![p(0, 0), p(100, 0), p(100, 100), p(0, 100)];
        let second = vec![p(300, 0), p(400, 0), p(400, 100), p(300, 100)];
        let result = snapped(&[first.clone(), second.clone()], 50.0);
        assert_eq!(result.crowded, [false, false]);
        assert!(result.pieces.iter().all(|piece| piece.whole));
        assert_eq!(result.pieces.len(), 8);
        // Nearer than their width, each square's own sides crowd it.
        let result = snapped(&[first.clone(), second.clone()], 150.0);
        assert_eq!(result.crowded, [true, true]);
        // A thin one crowds itself and not the other.
        let thin = vec![p(0, 0), p(100, 0), p(100, 10), p(0, 10)];
        assert_eq!(snapped(&[thin, second], 50.0).crowded, [true, false]);
    }

    #[test]
    fn an_outline_that_comes_near_itself_is_crowded() {
        // A U whose arms come within 2 units of each other at the top.
        let u = vec![
            p(0, 0),
            p(9, 0),
            p(9, 20),
            p(11, 20),
            p(11, 0),
            p(20, 0),
            p(20, 30),
            p(0, 30),
        ];
        assert_eq!(snapped(std::slice::from_ref(&u), 1.0).crowded, [false]);
        assert_eq!(snapped(&[u], 3.0).crowded, [true]);
    }
}
