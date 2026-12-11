//! A coarse grid of cells over the artwork, for finding what is near a
//! segment without looking at everything.
//!
//! The cells only narrow the search; every decision is made afterwards by
//! the exact tests of `exact.rs`. So the arithmetic here may round, as long
//! as it only ever errs towards listing a cell too many.

use super::exact::GridPoint;

/// The cells: a rectangle of square cells, each `size` grid units across,
/// with its top-left corner at `origin`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Cells {
    origin: GridPoint,
    size: i64,
    columns: i64,
    rows: i64,
}

impl Cells {
    /// Cells over the box from `min` to `max`, sized so that `count` items
    /// of about `typical` grid units each spread over them a few to a cell.
    pub(super) fn over(min: GridPoint, max: GridPoint, count: usize, typical: f64) -> Self {
        let width = (max.x - min.x + 1) as f64;
        let height = (max.y - min.y + 1) as f64;
        // About as many cells as items, but none smaller than a typical
        // item, which would then be listed in many cells.
        let by_count = (width * height / count.max(1) as f64).sqrt();
        let size = by_count.max(typical).max(1.0).ceil() as i64;
        // Also no more than about four million cells, whatever the shape.
        let size = size.max(((width * height) / 4.0e6).sqrt().ceil() as i64);
        Self {
            origin: min,
            size,
            columns: (max.x - min.x) / size + 1,
            rows: (max.y - min.y) / size + 1,
        }
    }

    /// How many cells there are.
    pub(super) fn count(&self) -> usize {
        (self.columns * self.rows) as usize
    }

    fn column(&self, x: f64) -> i64 {
        (((x - self.origin.x as f64) / self.size as f64).floor() as i64).clamp(0, self.columns - 1)
    }

    fn row(&self, y: f64) -> i64 {
        (((y - self.origin.y as f64) / self.size as f64).floor() as i64).clamp(0, self.rows - 1)
    }

    /// The cell that holds `point`.
    pub(super) fn of_point(&self, point: GridPoint) -> usize {
        (self.row(point.y as f64) * self.columns + self.column(point.x as f64)) as usize
    }

    /// Calls `visit` once for every cell that comes within `margin` grid
    /// units of the segment from `a` to `b`, and perhaps for a few more.
    pub(super) fn along(
        &self,
        a: GridPoint,
        b: GridPoint,
        margin: f64,
        mut visit: impl FnMut(usize),
    ) {
        // A unit more than asked, for the rounding below.
        let margin = margin + 1.0;
        let (ax, ay, bx, by) = (a.x as f64, a.y as f64, b.x as f64, b.y as f64);
        let first_row = self.row(ay.min(by) - margin);
        let last_row = self.row(ay.max(by) + margin);
        for row in first_row..=last_row {
            // The stretch of the segment within this row's band, widened
            // by the margin.
            let top = (self.origin.y + row * self.size) as f64 - margin;
            let bottom = top + self.size as f64 + 2.0 * margin;
            let (left, right) = if ay == by {
                (ax.min(bx), ax.max(bx))
            } else {
                let t_top = (top - ay) / (by - ay);
                let t_bottom = (bottom - ay) / (by - ay);
                let (t0, t1) = (
                    t_top.min(t_bottom).clamp(0.0, 1.0),
                    t_top.max(t_bottom).clamp(0.0, 1.0),
                );
                let (x0, x1) = (ax + t0 * (bx - ax), ax + t1 * (bx - ax));
                (x0.min(x1), x0.max(x1))
            };
            let first_column = self.column(left - margin);
            let last_column = self.column(right + margin);
            for column in first_column..=last_column {
                visit((row * self.columns + column) as usize);
            }
        }
    }
}

/// Items listed by cell: for each cell, the items in it, in the order they
/// were given.
#[derive(Debug)]
pub(super) struct Buckets {
    starts: Vec<usize>,
    items: Vec<u32>,
}

impl Buckets {
    /// Buckets for `cells`, from pairs of cell and item.
    pub(super) fn new(cells: &Cells, pairs: Vec<(usize, u32)>) -> Self {
        Self::numbered(cells.count(), pairs)
    }

    /// `count` buckets, from pairs of bucket number and item.
    fn numbered(count: usize, mut pairs: Vec<(usize, u32)>) -> Self {
        // Sorted by bucket and then by item: the same order every time.
        pairs.sort_unstable();
        pairs.dedup();
        let mut starts = vec![0; count + 1];
        for &(bucket, _) in &pairs {
            starts[bucket + 1] += 1;
        }
        for bucket in 0..count {
            starts[bucket + 1] += starts[bucket];
        }
        Self {
            starts,
            items: pairs.into_iter().map(|(_, item)| item).collect(),
        }
    }

    /// The items listed in `cell`.
    pub(super) fn in_cell(&self, cell: usize) -> &[u32] {
        &self.items[self.starts[cell]..self.starts[cell + 1]]
    }
}

/// Segments listed by the vertical slabs their `x` extent covers, for
/// casting a ray straight up from a point: only the segments in the point's
/// slab can cross it.
///
/// A segment from `lo` to `hi`, with `lo.x < hi.x`, covers the columns
/// `lo.x` to `hi.x - 1`: exactly those `x` for which a ray at `x` plus a
/// little crosses it. A vertical segment covers none, as such a ray never
/// crosses one.
#[derive(Debug)]
pub(super) struct Slabs {
    origin: i64,
    width: i64,
    count: usize,
    buckets: Buckets,
}

impl Slabs {
    /// Slabs over `segments`, each given with its left end first.
    pub(super) fn new(segments: &[(GridPoint, GridPoint)]) -> Self {
        let spanning = || segments.iter().filter(|(lo, hi)| lo.x < hi.x);
        let origin = spanning().map(|(lo, _)| lo.x).min().unwrap_or(0);
        let end = spanning().map(|(_, hi)| hi.x).max().unwrap_or(1);
        // About as many slabs as the square root of the segments: a ray
        // then meets few, and few segments are listed in many slabs.
        let wanted = (segments.len() as f64).sqrt().ceil().max(1.0) as i64;
        let width = ((end - origin) / wanted).max(1);
        let count = ((end - origin) / width + 1) as usize;
        let mut pairs = Vec::new();
        for (index, (lo, hi)) in segments.iter().enumerate() {
            if lo.x < hi.x {
                let first = (lo.x - origin) / width;
                let last = (hi.x - 1 - origin) / width;
                for slab in first..=last {
                    pairs.push((slab as usize, index as u32));
                }
            }
        }
        Self {
            origin,
            width,
            count,
            buckets: Buckets::numbered(count, pairs),
        }
    }

    /// The segments that may cover column `x`.
    pub(super) fn at(&self, x: i64) -> &[u32] {
        let slab = (x - self.origin).div_euclid(self.width);
        if slab < 0 || slab as usize >= self.count {
            &[]
        } else {
            self.buckets.in_cell(slab as usize)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i64, y: i64) -> GridPoint {
        GridPoint::new(x, y)
    }

    #[test]
    fn slabs_list_every_segment_that_covers_a_column() {
        let segments: Vec<(GridPoint, GridPoint)> = (0..200)
            .map(|n| {
                let x = (n * 37) % 1000;
                (p(x, n), p(x + (n * 13) % 300, n + 5))
            })
            .chain([(p(500, 0), p(500, 50)), (p(-20, 3), p(1300, 3))])
            .collect();
        let slabs = Slabs::new(&segments);
        for x in -30..1310 {
            let listed = slabs.at(x);
            for (index, (lo, hi)) in segments.iter().enumerate() {
                if lo.x <= x && x < hi.x {
                    assert!(listed.contains(&(index as u32)), "{x}: {index}");
                }
            }
        }
        // The vertical one is never listed.
        assert!((-30..1310).all(|x| !slabs.at(x).contains(&200)));
        assert!(Slabs::new(&[]).at(0).is_empty());
    }

    /// How near a cell's square comes to the segment, found by sampling
    /// the segment finely: the distance from each sample to the square.
    fn nearest(cells: &Cells, cell: usize, a: GridPoint, b: GridPoint) -> f64 {
        let (row, column) = (cell as i64 / cells.columns, cell as i64 % cells.columns);
        let size = cells.size as f64;
        let left = cells.origin.x as f64 + column as f64 * size;
        let top = cells.origin.y as f64 + row as f64 * size;
        (0..=10_000)
            .map(|step| {
                let t = f64::from(step) / 10_000.0;
                let x = a.x as f64 + t * (b.x - a.x) as f64;
                let y = a.y as f64 + t * (b.y - a.y) as f64;
                let dx = (left - x).max(x - (left + size)).max(0.0);
                let dy = (top - y).max(y - (top + size)).max(0.0);
                (dx * dx + dy * dy).sqrt()
            })
            .fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn every_cell_near_a_segment_is_visited() {
        let cells = Cells::over(p(0, 0), p(999, 999), 100, 1.0);
        assert_eq!(cells.size, 100);
        for (a, b) in [
            (p(5, 5), p(990, 990)),
            (p(990, 5), p(5, 990)),
            (p(0, 500), p(999, 500)),
            (p(500, 0), p(500, 999)),
            (p(310, 420), p(310, 420)),
            (p(10, 900), p(950, 870)),
        ] {
            for margin in [0.0, 30.0, 150.0] {
                let mut visited = vec![false; cells.count()];
                cells.along(a, b, margin, |cell| visited[cell] = true);
                for (cell, &seen) in visited.iter().enumerate() {
                    if !seen {
                        // A cell left out is well clear of the segment.
                        assert!(
                            nearest(&cells, cell, a, b) > margin,
                            "{a:?} {b:?} margin {margin}: cell {cell} left out"
                        );
                    }
                }
                // And not everything was visited for a short one.
                if a == b && margin == 0.0 {
                    assert!(visited.iter().filter(|&&seen| seen).count() <= 4);
                }
            }
        }
    }

    #[test]
    fn buckets_list_items_by_cell_in_order() {
        let cells = Cells::over(p(0, 0), p(9, 9), 100, 1.0);
        let buckets = Buckets::new(&cells, vec![(3, 7), (0, 2), (3, 1), (3, 7), (99, 4)]);
        assert_eq!(buckets.in_cell(0), [2]);
        assert_eq!(buckets.in_cell(3), [1, 7]);
        assert_eq!(buckets.in_cell(1), [] as [u32; 0]);
        assert_eq!(buckets.in_cell(99), [4]);
    }

    #[test]
    fn points_land_in_their_cells() {
        let cells = Cells::over(p(-50, -50), p(49, 49), 100, 1.0);
        assert_eq!(cells.size, 10);
        assert_eq!(cells.of_point(p(-50, -50)), 0);
        assert_eq!(cells.of_point(p(-41, -50)), 0);
        assert_eq!(cells.of_point(p(-40, -50)), 1);
        assert_eq!(cells.of_point(p(49, 49)), 99);
        // Outside the box is kept to its edge.
        assert_eq!(cells.of_point(p(500, 500)), 99);
    }
}
