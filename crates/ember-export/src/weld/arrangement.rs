//! The arrangement: the rounded pieces joined into one planar map, and the
//! winding number of every region of it.
//!
//! Pieces that lie on top of each other are merged into one edge that
//! remembers how many times, and which way, it was drawn: its **count**.
//! An edge drawn as often one way as the other separates two regions of the
//! same winding and is left out. What remains is a planar map in which edges
//! meet only at their ends.
//!
//! The map is held as a doubly connected edge list (M. de Berg, O. Cheong,
//! M. van Kreveld and M. Overmars, *Computational Geometry: Algorithms and
//! Applications*, 3rd edition, Springer 2008, chapter 2): each edge is two
//! half-edges, one each way, and the half-edges leaving a vertex are sorted
//! by angle. Walking from each half-edge to the next one round its region
//! traces the boundary cycles of the regions, and crossing an edge changes
//! the winding number by its count. So one ray cast per connected piece of
//! the map gives the winding number of one region, and the rest follow by
//! stepping across edges.
//!
//! Every half-edge has its region on its **positive side** (to the right of
//! the direction of travel as drawn, `exact::orient` positive), so a
//! half-edge drawn in the direction its outline ran has that outline's
//! inside as its region.

use std::cmp::Ordering;

use ember_core::error::{Error, Result};

use super::exact::{self, GridPoint};
use super::grid::{Cells, Slabs};
use super::snap::{self, Piece};

/// An edge of the map: from vertex `lo` to vertex `hi`, `lo` the smaller
/// point.
#[derive(Debug, Clone, Copy)]
pub(super) struct MapEdge {
    pub(super) lo: u32,
    pub(super) hi: u32,
    /// How many times the edge was drawn from `lo` to `hi`, less how many
    /// times from `hi` to `lo`. Never zero.
    pub(super) count: i32,
    /// The lowest-numbered input edge it came from.
    pub(super) first_source: u32,
    /// Whether it is the whole of a single input edge, and nothing else.
    pub(super) sole_and_whole: bool,
}

/// The planar map of a layer's rounded outlines, with winding numbers.
pub(super) struct Arrangement {
    /// The vertices, sorted.
    pub(super) vertices: Vec<GridPoint>,
    /// The edges, sorted by their ends.
    pub(super) edges: Vec<MapEdge>,
    /// For each vertex, where its half-edges start in `outgoing`.
    starts: Vec<usize>,
    /// The half-edges leaving each vertex, by angle. Half-edge `2 e` runs
    /// along edge `e` from `lo` to `hi`, and `2 e + 1` back.
    outgoing: Vec<u32>,
    /// Where each half-edge is in `outgoing`.
    position: Vec<u32>,
    /// The region on the positive side of each half-edge, as the boundary
    /// cycle that half-edge is on.
    cycle: Vec<u32>,
    /// The winding number of each boundary cycle's region.
    winding: Vec<i32>,
}

impl Arrangement {
    /// The map made of `pieces`, laid over `cells`.
    pub(super) fn new(pieces: &[Piece], cells: &Cells) -> Result<Self> {
        let (vertices, edges) = merge(pieces);
        check_planar(&vertices, &edges, cells)?;

        // The half-edges round each vertex, by angle.
        let mut starts = vec![0usize; vertices.len() + 1];
        for edge in &edges {
            starts[edge.lo as usize + 1] += 1;
            starts[edge.hi as usize + 1] += 1;
        }
        for vertex in 0..vertices.len() {
            starts[vertex + 1] += starts[vertex];
        }
        let mut filled = starts.clone();
        let mut outgoing = vec![0u32; 2 * edges.len()];
        for (index, edge) in edges.iter().enumerate() {
            for (vertex, half) in [(edge.lo, 2 * index), (edge.hi, 2 * index + 1)] {
                outgoing[filled[vertex as usize]] = half as u32;
                filled[vertex as usize] += 1;
            }
        }
        let mut arrangement = Self {
            vertices,
            edges,
            starts,
            outgoing,
            position: Vec::new(),
            cycle: Vec::new(),
            winding: Vec::new(),
        };
        for vertex in 0..arrangement.vertices.len() {
            let range = arrangement.starts[vertex]..arrangement.starts[vertex + 1];
            let mut around = arrangement.outgoing[range.clone()].to_vec();
            around.sort_by(|&a, &b| by_angle(arrangement.direction(a), arrangement.direction(b)));
            arrangement.outgoing[range].copy_from_slice(&around);
        }
        let mut position = vec![0u32; arrangement.outgoing.len()];
        for (index, &half) in arrangement.outgoing.iter().enumerate() {
            position[half as usize] = index as u32;
        }
        arrangement.position = position;
        arrangement.trace_cycles();
        arrangement.wind()?;
        Ok(arrangement)
    }

    /// The vertex half-edge `half` leaves from.
    pub(super) fn origin(&self, half: u32) -> u32 {
        let edge = &self.edges[half as usize / 2];
        if half.is_multiple_of(2) {
            edge.lo
        } else {
            edge.hi
        }
    }

    /// The vertex half-edge `half` arrives at.
    pub(super) fn target(&self, half: u32) -> u32 {
        self.origin(half ^ 1)
    }

    /// The point half-edge `half` leaves from.
    pub(super) fn tail_point(&self, half: u32) -> GridPoint {
        self.vertices[self.origin(half) as usize]
    }

    /// The point half-edge `half` arrives at.
    pub(super) fn head_point(&self, half: u32) -> GridPoint {
        self.vertices[self.target(half) as usize]
    }

    fn direction(&self, half: u32) -> (i64, i64) {
        let (from, to) = (self.tail_point(half), self.head_point(half));
        (to.x - from.x, to.y - from.y)
    }

    /// How many half-edges there are.
    pub(super) fn half_count(&self) -> u32 {
        2 * self.edges.len() as u32
    }

    /// The winding number of the region on the positive side of `half`.
    pub(super) fn winding_of(&self, half: u32) -> i32 {
        self.winding[self.cycle[half as usize] as usize]
    }

    /// Whether no region is wound more than once either way: the condition
    /// under which the even-odd rule and the non-zero rule fill alike, and
    /// nothing is drawn twice.
    pub(super) fn covered_at_most_once(&self) -> bool {
        self.winding.iter().all(|&winding| winding.abs() <= 1)
    }

    /// Starting from the reverse of `half` at the vertex it arrives at,
    /// turning towards the positive side of `half`, the first half-edge
    /// leaving that vertex for which `wanted` holds.
    ///
    /// With every half-edge wanted, that is the next edge round the region
    /// on the positive side of `half`.
    pub(super) fn turn(&self, half: u32, wanted: impl Fn(u32) -> bool) -> Option<u32> {
        let vertex = self.target(half) as usize;
        let (start, end) = (self.starts[vertex], self.starts[vertex + 1]);
        let degree = end - start;
        let back = self.position[(half ^ 1) as usize] as usize - start;
        // Turning towards the positive side is going down the list sorted
        // by angle.
        (1..=degree)
            .map(|step| self.outgoing[start + (back + degree - step) % degree])
            .find(|&candidate| wanted(candidate))
    }

    /// Gives every half-edge the boundary cycle of its region.
    fn trace_cycles(&mut self) {
        let mut cycle = vec![u32::MAX; self.half_count() as usize];
        let mut count = 0;
        for first in 0..self.half_count() {
            if cycle[first as usize] != u32::MAX {
                continue;
            }
            let mut half = first;
            loop {
                cycle[half as usize] = count;
                // A planar map with every vertex of degree two or more
                // always has a next edge round a region.
                half = self.turn(half, |_| true).unwrap_or(first);
                if half == first {
                    break;
                }
            }
            count += 1;
        }
        self.cycle = cycle;
        self.winding = vec![i32::MIN; count as usize];
    }

    /// Works out the winding number of every region: by a ray cast for one
    /// edge of each connected piece of the map, and by stepping across edges
    /// for the rest of that piece.
    fn wind(&mut self) -> Result<()> {
        // The half-edges of each cycle, to step across from.
        let mut members: Vec<Vec<u32>> = vec![Vec::new(); self.winding.len()];
        for half in 0..self.half_count() {
            members[self.cycle[half as usize] as usize].push(half);
        }
        let segments: Vec<(GridPoint, GridPoint)> = self
            .edges
            .iter()
            .map(|edge| {
                (
                    self.vertices[edge.lo as usize],
                    self.vertices[edge.hi as usize],
                )
            })
            .collect();
        let slabs = Slabs::new(&segments);

        let mut queue = Vec::new();
        for (index, &(lo, hi)) in segments.iter().enumerate() {
            let half = 2 * index as u32;
            if self.winding[self.cycle[half as usize] as usize] != i32::MIN || lo.x == hi.x {
                // Already reached from another edge of its piece, or
                // vertical: every piece has an edge that is not, since its
                // edges form closed cycles, and that edge will start it.
                continue;
            }
            // The winding number just above the edge's midpoint, from
            // everything else above it.
            let middle = GridPoint::new(lo.x + hi.x, lo.y + hi.y);
            let mut above = 0;
            for &other in slabs.at(middle.x.div_euclid(2)) {
                if other as usize == index {
                    continue;
                }
                let (other_lo, other_hi) = segments[other as usize];
                match exact::crosses_above(other_lo, other_hi, middle) {
                    Some(true) => above += self.edges[other as usize].count,
                    Some(false) => {}
                    None => return Err(fault()),
                }
            }
            // Half-edge 2e runs from lo to hi, rightwards, so its positive
            // side is below; crossing the edge downwards adds its count.
            let count = self.edges[index].count;
            self.set_winding(half, above + count, &mut queue)?;
            self.set_winding(half + 1, above, &mut queue)?;
            while let Some(cycle) = queue.pop() {
                let winding = self.winding[cycle as usize];
                for &member in &members[cycle as usize] {
                    let count = self.edges[member as usize / 2].count;
                    let along = if member % 2 == 0 { count } else { -count };
                    // The region on the other side, the positive side of
                    // the twin, is wound `along` less.
                    self.set_winding(member ^ 1, winding - along, &mut queue)?;
                }
            }
        }
        if self.winding.contains(&i32::MIN) {
            return Err(fault());
        }
        Ok(())
    }

    /// Gives the region of `half` the winding number `winding`, queueing its
    /// cycle if that is new, and checking it if not.
    fn set_winding(&mut self, half: u32, winding: i32, queue: &mut Vec<u32>) -> Result<()> {
        let cycle = self.cycle[half as usize];
        match self.winding[cycle as usize] {
            i32::MIN => {
                self.winding[cycle as usize] = winding;
                queue.push(cycle);
                Ok(())
            }
            known if known == winding => Ok(()),
            _ => Err(fault()),
        }
    }
}

/// The error for a map that is not what the steps before promised: a fault
/// in this code, reported rather than written to a file.
pub(super) fn fault() -> Error {
    Error::unsupported(
        "welding these overlapping outlines: the rounded outlines did not form a clean map, \
         which is a fault in Emberline",
    )
}

/// Merges `pieces` that lie on each other into map edges with counts,
/// leaving out those whose count is zero, and numbers the vertices.
fn merge(pieces: &[Piece]) -> (Vec<GridPoint>, Vec<MapEdge>) {
    let mut ordered: Vec<(GridPoint, GridPoint, i32, u32, bool)> = pieces
        .iter()
        .map(|piece| {
            if piece.from < piece.to {
                (piece.from, piece.to, 1, piece.edge, piece.whole)
            } else {
                (piece.to, piece.from, -1, piece.edge, piece.whole)
            }
        })
        .collect();
    ordered.sort_unstable_by_key(|&(lo, hi, _, edge, _)| (lo, hi, edge));

    let mut merged: Vec<(GridPoint, GridPoint, MapEdge)> = Vec::new();
    let mut index = 0;
    while index < ordered.len() {
        let (lo, hi, _, first_source, whole) = ordered[index];
        let mut end = index;
        let mut count = 0;
        while end < ordered.len() && (ordered[end].0, ordered[end].1) == (lo, hi) {
            count += ordered[end].2;
            end += 1;
        }
        if count != 0 {
            merged.push((
                lo,
                hi,
                MapEdge {
                    lo: 0,
                    hi: 0,
                    count,
                    first_source,
                    sole_and_whole: end - index == 1 && whole,
                },
            ));
        }
        index = end;
    }

    let mut vertices: Vec<GridPoint> = merged.iter().flat_map(|&(lo, hi, _)| [lo, hi]).collect();
    vertices.sort_unstable();
    vertices.dedup();
    let number = |point: GridPoint| vertices.binary_search(&point).map_or(0, |n| n as u32);
    let edges = merged
        .iter()
        .map(|&(lo, hi, edge)| MapEdge {
            lo: number(lo),
            hi: number(hi),
            ..edge
        })
        .collect();
    (vertices, edges)
}

/// Checks what snap rounding promises: no two edges cross, and no vertex
/// lies in the middle of an edge (which is also how two edges that lie
/// partly on each other would show).
fn check_planar(vertices: &[GridPoint], edges: &[MapEdge], cells: &Cells) -> Result<()> {
    let segment = |edge: &MapEdge| (vertices[edge.lo as usize], vertices[edge.hi as usize]);
    let buckets = snap::bucket_segments(cells, edges.iter().map(segment), 0.0);
    let mut seen = vec![u32::MAX; edges.len()];
    for (i, first) in edges.iter().enumerate() {
        let (a, b) = segment(first);
        let mut clean = true;
        cells.along(a, b, 0.0, |cell| {
            for &j in buckets.in_cell(cell) {
                let j_index = j as usize;
                if j_index == i || seen[j_index] == i as u32 {
                    continue;
                }
                seen[j_index] = i as u32;
                let (c, d) = segment(&edges[j_index]);
                if exact::crossing(a, b, c, d).is_some()
                    || exact::strictly_inside(a, b, c)
                    || exact::strictly_inside(a, b, d)
                {
                    clean = false;
                }
            }
        });
        if !clean {
            return Err(fault());
        }
    }
    Ok(())
}

/// Orders directions by angle, starting along `+x` and turning towards
/// `+y`: the order in which `exact::orient` of one after the other is
/// positive.
fn by_angle(a: (i64, i64), b: (i64, i64)) -> Ordering {
    let half = |(x, y): (i64, i64)| u8::from(!(y > 0 || (y == 0 && x > 0)));
    half(a).cmp(&half(b)).then_with(|| {
        let cross = i128::from(a.0) * i128::from(b.1) - i128::from(a.1) * i128::from(b.0);
        0.cmp(&cross)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i64, y: i64) -> GridPoint {
        GridPoint::new(x, y)
    }

    /// The pieces of closed outlines, unrounded: enough for outlines that
    /// do not cross.
    fn pieces(rings: &[&[GridPoint]]) -> Vec<Piece> {
        let mut pieces = Vec::new();
        for ring in rings {
            for index in 0..ring.len() {
                pieces.push(Piece {
                    from: ring[index],
                    to: ring[(index + 1) % ring.len()],
                    edge: pieces.len() as u32,
                    whole: true,
                });
            }
        }
        pieces
    }

    fn arrangement(rings: &[&[GridPoint]]) -> Arrangement {
        let cells = Cells::over(p(-100, -100), p(100, 100), 16, 10.0);
        Arrangement::new(&pieces(rings), &cells).unwrap()
    }

    /// The winding numbers on either side of the edge from `a` to `b`: on
    /// its positive side, then its negative side.
    fn sides(map: &Arrangement, a: GridPoint, b: GridPoint) -> (i32, i32) {
        let half = (0..map.half_count())
            .find(|&half| map.tail_point(half) == a && map.head_point(half) == b)
            .unwrap();
        (map.winding_of(half), map.winding_of(half ^ 1))
    }

    #[test]
    fn directions_are_sorted_by_angle() {
        let mut directions = vec![(0, -1), (-1, 0), (1, 1), (1, 0), (0, 1), (-1, -1), (2, -1)];
        directions.sort_by(|&a, &b| by_angle(a, b));
        assert_eq!(
            directions,
            [(1, 0), (1, 1), (0, 1), (-1, 0), (-1, -1), (0, -1), (2, -1)]
        );
    }

    #[test]
    fn a_square_is_wound_once_inside_and_not_outside() {
        let square = [p(0, 0), p(10, 0), p(10, 10), p(0, 10)];
        let map = arrangement(&[&square]);
        assert_eq!(map.edges.len(), 4);
        assert_eq!(sides(&map, p(0, 0), p(10, 0)), (1, 0));
        assert_eq!(sides(&map, p(10, 10), p(10, 0)), (0, 1));
        assert!(map.covered_at_most_once());
    }

    #[test]
    fn a_square_inside_another_is_wound_twice() {
        let outer = [p(0, 0), p(30, 0), p(30, 30), p(0, 30)];
        let inner = [p(10, 10), p(20, 10), p(20, 20), p(10, 20)];
        let map = arrangement(&[&outer, &inner]);
        assert_eq!(sides(&map, p(10, 10), p(20, 10)), (2, 1));
        assert_eq!(sides(&map, p(0, 0), p(30, 0)), (1, 0));
        assert!(!map.covered_at_most_once());

        // The inner one turned round is a hole.
        let hole = [p(10, 10), p(10, 20), p(20, 20), p(20, 10)];
        let map = arrangement(&[&outer, &hole]);
        assert_eq!(sides(&map, p(10, 10), p(10, 20)), (1, 0));
        assert!(map.covered_at_most_once());
    }

    #[test]
    fn a_shared_edge_drawn_both_ways_is_left_out() {
        let left = [p(0, 0), p(10, 0), p(10, 10), p(0, 10)];
        let right = [p(10, 0), p(20, 0), p(20, 10), p(10, 10)];
        let map = arrangement(&[&left, &right]);
        // The middle edge cancels, leaving a 2 x 1 outline in six edges.
        assert_eq!(map.edges.len(), 6);
        assert!(
            map.edges
                .iter()
                .all(|edge| edge.count == 1 || edge.count == -1)
        );
        assert_eq!(sides(&map, p(10, 0), p(20, 0)), (1, 0));
    }

    #[test]
    fn the_same_outline_twice_is_one_edge_counted_twice() {
        let square = [p(0, 0), p(10, 0), p(10, 10), p(0, 10)];
        let map = arrangement(&[&square, &square]);
        assert_eq!(map.edges.len(), 4);
        assert!(map.edges.iter().all(|edge| edge.count.abs() == 2));
        assert!(map.edges.iter().all(|edge| !edge.sole_and_whole));
        assert_eq!(sides(&map, p(0, 0), p(10, 0)), (2, 0));
    }

    #[test]
    fn separate_pieces_each_find_their_winding() {
        // A square with a hole, an island inside the hole, and a square
        // elsewhere: four pieces of map, none joined to another.
        let outer = [p(0, 0), p(60, 0), p(60, 60), p(0, 60)];
        let hole = [p(10, 10), p(10, 50), p(50, 50), p(50, 10)];
        let island = [p(20, 20), p(40, 20), p(40, 40), p(20, 40)];
        let apart = [p(70, 0), p(90, 0), p(90, 20), p(70, 20)];
        let map = arrangement(&[&outer, &hole, &island, &apart]);
        assert_eq!(sides(&map, p(20, 20), p(40, 20)), (1, 0));
        assert_eq!(sides(&map, p(10, 10), p(10, 50)), (1, 0));
        assert_eq!(sides(&map, p(70, 0), p(90, 0)), (1, 0));
        assert!(map.covered_at_most_once());
    }

    #[test]
    fn edges_that_cross_are_refused_as_a_fault() {
        let first = [p(0, 0), p(10, 0), p(10, 10), p(0, 10)];
        let second = [p(5, 5), p(15, 5), p(15, 15), p(5, 15)];
        let cells = Cells::over(p(-100, -100), p(100, 100), 16, 10.0);
        let error = Arrangement::new(&pieces(&[&first, &second]), &cells)
            .err()
            .unwrap();
        assert!(error.to_string().contains("fault in Emberline"), "{error}");
    }
}
