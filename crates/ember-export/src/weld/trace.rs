//! The welded outlines: the edges with fill on one side only, followed
//! round into closed contours, each hole put with the outline it is cut
//! from.
//!
//! This is the last step of the scheme of F. Martinez, A. J. Rueda and
//! F. R. Feito, "A new algorithm for computing Boolean operations on
//! polygons", *Computers & Geosciences* 35 (2009), 1177-1185: once every
//! edge is cut where it meets another and knows what lies on either side,
//! the result is the edges with the result's inside on one side and its
//! outside on the other, joined end to end. For a union under the non-zero
//! rule, "inside" is a winding number other than zero.

use ember_core::error::Result;
use ember_core::vector::{Contour, Path, Point};

use super::arrangement::{Arrangement, fault};
use super::exact::{self, GridPoint};
use super::grid::Slabs;
use super::snap::Edge;

/// A closed contour of the result, as half-edges of the map.
struct Cycle {
    halves: Vec<u32>,
    /// Twice its signed area: positive for an outline, negative for a hole.
    twice_area: i128,
    /// What orders it among the others: the lowest-numbered input edge
    /// among its edges, then its first point.
    key: (u32, GridPoint),
}

/// Where a layer's outlines came from, for putting back the ones that come
/// through the weld unchanged.
pub(super) struct Origins<'a> {
    /// The input edges, numbered as the map's edges remember them.
    pub(super) edges: &'a [Edge],
    /// How many edges each flattened outline has.
    pub(super) ring_lengths: &'a [u32],
    /// Whether each outline has something else near it.
    pub(super) crowded: &'a [bool],
    /// Each outline as it was drawn, curves and all.
    pub(super) contours: &'a [&'a Contour],
}

/// The paths of the welded layer: each an outline followed by the holes cut
/// from it, ordered by the input they came from.
pub(super) fn paths(map: &Arrangement, origins: &Origins<'_>, scale: f64) -> Result<Vec<Path>> {
    let filled = |half: u32| map.winding_of(half) != 0;
    // The half-edges with fill on their positive side and none on the
    // other: the boundary, each edge once, turned so its inside is on the
    // positive side, as an outline's is.
    let kept: Vec<bool> = (0..map.half_count())
        .map(|half| filled(half) && !filled(half ^ 1))
        .collect();

    let mut cycles = Vec::new();
    let mut taken = vec![false; kept.len()];
    let mut walk = Vec::new();
    // Where the walk being split was at each point it has reached, as a
    // length of `open`; `UNSEEN` for a point it has not.
    let mut seen = vec![UNSEEN; map.vertices.len()];
    let mut open: Vec<u32> = Vec::new();
    for first in 0..map.half_count() {
        if !kept[first as usize] || taken[first as usize] {
            continue;
        }
        walk.clear();
        let mut half = first;
        loop {
            taken[half as usize] = true;
            walk.push(half);
            // Round the corner towards the inside: at a point where
            // outlines touch, this keeps each one to itself.
            half = map
                .turn(half, |candidate| kept[candidate as usize])
                .ok_or_else(fault)?;
            if half == first {
                break;
            }
            if taken[half as usize] || walk.len() > kept.len() {
                return Err(fault());
            }
        }
        // Where a hole touches its outline, or another hole, at a point,
        // the walk passes through that point twice, outline and hole as
        // one. Cut it there into contours that each pass through a point
        // once, so that every hole is a contour of its own and no contour
        // touches itself.
        seen[map.origin(first) as usize] = 0;
        for &half in &walk {
            open.push(half);
            let reached = map.target(half) as usize;
            if seen[reached] == UNSEEN {
                seen[reached] = open.len() as u32;
                continue;
            }
            let halves: Vec<u32> = open.drain(seen[reached] as usize..).collect();
            for &closed in &halves[1..] {
                seen[map.origin(closed) as usize] = UNSEEN;
            }
            cycles.push(cycle(map, halves)?);
        }
        seen[map.origin(first) as usize] = UNSEEN;
        if !open.is_empty() {
            return Err(fault());
        }
    }

    for cycle in &cycles {
        if cycle.twice_area == 0 {
            return Err(fault());
        }
    }
    let parents = parents(map, &cycles)?;
    let mut outlines: Vec<usize> = (0..cycles.len())
        .filter(|&index| cycles[index].twice_area > 0)
        .collect();
    outlines.sort_by_key(|&index| cycles[index].key);
    let mut holes: Vec<usize> = (0..cycles.len())
        .filter(|&index| cycles[index].twice_area < 0)
        .collect();
    holes.sort_by_key(|&index| cycles[index].key);

    let mut paths = Vec::with_capacity(outlines.len());
    for &outline in &outlines {
        let mut contours = vec![contour(map, &cycles[outline], origins, scale)?];
        for &hole in holes.iter().filter(|&&hole| parents[hole] == outline) {
            contours.push(contour(map, &cycles[hole], origins, scale)?);
        }
        paths.push(Path::new(contours));
    }
    Ok(paths)
}

/// Marks a point the walk being split has not reached.
const UNSEEN: u32 = u32::MAX;

/// The closed contour made of `halves`, started at its smallest edge, so
/// that the same contour always comes out the same.
fn cycle(map: &Arrangement, mut halves: Vec<u32>) -> Result<Cycle> {
    let start = (0..halves.len())
        .min_by_key(|&index| (map.tail_point(halves[index]), map.head_point(halves[index])))
        .ok_or_else(fault)?;
    halves.rotate_left(start);
    let twice_area = exact::twice_area(
        halves
            .iter()
            .map(|&half| (map.tail_point(half), map.head_point(half))),
    );
    let source = halves
        .iter()
        .map(|&half| map.edges[half as usize / 2].first_source)
        .min()
        .ok_or_else(fault)?;
    let key = (source, map.tail_point(halves[0]));
    Ok(Cycle {
        halves,
        twice_area,
        key,
    })
}

/// For each hole, the smallest outline around it; for each outline, itself.
///
/// The midpoint of a hole's first edge lies on that edge and on no other,
/// with the fill of the hole's own outline just beside it, so the outlines
/// that wind round it are the ones it is inside, and the smallest of those
/// is the one it is cut from.
fn parents(map: &Arrangement, cycles: &[Cycle]) -> Result<Vec<usize>> {
    // The edges of the outlines, left end first, with the outline each is
    // on and the way it runs.
    let mut segments = Vec::new();
    let mut owners = Vec::new();
    for (index, cycle) in cycles.iter().enumerate() {
        if cycle.twice_area > 0 {
            for &half in &cycle.halves {
                let (from, to) = (map.tail_point(half), map.head_point(half));
                let (lo, hi, sign) = if from < to {
                    (from, to, 1)
                } else {
                    (to, from, -1)
                };
                segments.push((lo, hi));
                owners.push((index, sign));
            }
        }
    }
    let slabs = Slabs::new(&segments);

    let mut parents: Vec<usize> = (0..cycles.len()).collect();
    let mut tally = vec![0i32; cycles.len()];
    let mut touched: Vec<usize> = Vec::new();
    for (index, cycle) in cycles.iter().enumerate() {
        if cycle.twice_area > 0 {
            continue;
        }
        let half = cycle.halves[0];
        let (from, to) = (map.tail_point(half), map.head_point(half));
        let middle = GridPoint::new(from.x + to.x, from.y + to.y);
        for &segment in slabs.at(middle.x.div_euclid(2)) {
            let (lo, hi) = segments[segment as usize];
            match exact::crosses_above(lo, hi, middle) {
                Some(true) => {
                    let (owner, sign) = owners[segment as usize];
                    if tally[owner] == 0 {
                        touched.push(owner);
                    }
                    tally[owner] += sign;
                }
                Some(false) => {}
                None => return Err(fault()),
            }
        }
        let parent = touched
            .iter()
            .copied()
            .filter(|&owner| tally[owner] != 0)
            .min_by_key(|&owner| (cycles[owner].twice_area, cycles[owner].key));
        for owner in touched.drain(..) {
            tally[owner] = 0;
        }
        parents[index] = parent.ok_or_else(fault)?;
    }
    Ok(parents)
}

/// The contour of `cycle`: the outline it came from, curves and all, if it
/// is that outline and nothing near it changed; otherwise its edges.
fn contour(map: &Arrangement, cycle: &Cycle, origins: &Origins<'_>, scale: f64) -> Result<Contour> {
    if let Some(contour) = unchanged(map, cycle, origins) {
        return Ok(contour);
    }
    let points: Vec<Point> = cycle
        .halves
        .iter()
        .map(|&half| {
            let point = map.tail_point(half);
            Point::new(point.x as f64 / scale, point.y as f64 / scale)
        })
        .collect();
    Contour::polygon(&points).ok_or_else(fault)
}

/// The input outline that `cycle` is, unchanged, if it is one: every edge
/// of the cycle is the whole of one input edge and nothing else, all from
/// one outline, all of that outline's edges are there, and nothing else
/// came near it.
///
/// Nothing near it is what makes giving back its curves safe: the curves
/// stray from their flattened edges by no more than the flattening's
/// tolerance, and the clearance is more than twice that, so they cannot
/// meet anything the flattened edges did not, but for the two limits that
/// `CLEARANCE` in `weld.rs` names, both narrower than the tolerance.
fn unchanged(map: &Arrangement, cycle: &Cycle, origins: &Origins<'_>) -> Option<Contour> {
    let first = &map.edges[cycle.halves[0] as usize / 2];
    let ring = origins.edges[first.first_source as usize].ring as usize;
    let whole = !origins.crowded[ring]
        && cycle.halves.len() == origins.ring_lengths[ring] as usize
        && cycle.halves.iter().all(|&half| {
            let edge = &map.edges[half as usize / 2];
            edge.sole_and_whole && origins.edges[edge.first_source as usize].ring as usize == ring
        });
    if !whole {
        return None;
    }
    // The way round it was drawn, or the other.
    let source = &origins.edges[first.first_source as usize];
    let contour = origins.contours[ring];
    if map.tail_point(cycle.halves[0]) == source.a {
        Some(contour.clone())
    } else {
        Some(contour.reversed())
    }
}
