//! Regions: the connected areas of ink and of paper, and the cleanup pass
//! that removes specks.
//!
//! Brief section 4.1 asks for "a cleanup pass that removes specks smaller
//! than a size the laser can't reproduce anyway". A speck here is a region
//! that is small **in every direction**: one that fits in a square of the
//! given side. A hairline is long, so it is not a speck however little ink
//! it holds; it is the minimum-feature check's business
//! (not built yet; `PLAN.md`). The same goes for paper: a pinhole in an area of
//! ink is filled, a thin white line across it is not.
//!
//! Regions are joined exactly as the outlines will go round them
//! ([`crate::field::Field::saddle_joins_ink`]), so what is counted here is
//! what is traced.

use serde::Serialize;

use crate::field::Field;

/// One connected area of ink or of paper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Region {
    /// Whether it is ink.
    pub ink: bool,
    /// How many pixels it has.
    pub pixels: u64,
    /// The smallest and largest column and row it reaches.
    pub min_x: u32,
    pub max_x: u32,
    pub min_y: u32,
    pub max_y: u32,
    /// Whether it reaches the edge of the picture.
    pub on_edge: bool,
    /// The region that lies all round it, or `None` if that is the outside
    /// of the picture.
    pub around: Option<u32>,
}

impl Region {
    /// Whether the region fits in a square of `side` pixels.
    fn fits(&self, side: f64) -> bool {
        f64::from(self.max_x - self.min_x + 1) <= side
            && f64::from(self.max_y - self.min_y + 1) <= side
    }
}

/// The regions of a field: which one every pixel belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Regions {
    width: u32,
    /// The region of every pixel, row by row.
    labels: Vec<u32>,
    /// The regions, in the order their first pixel is met reading the
    /// picture row by row.
    pub regions: Vec<Region>,
}

/// Finds the parent of `label`, shortening the path on the way.
fn find(parents: &mut [u32], mut label: u32) -> u32 {
    while parents[label as usize] != label {
        let parent = parents[label as usize];
        parents[label as usize] = parents[parent as usize];
        label = parent;
    }
    label
}

fn union(parents: &mut [u32], a: u32, b: u32) -> u32 {
    let (a, b) = (find(parents, a), find(parents, b));
    // The lower label wins, so that the result does not depend on the order
    // the two were met in.
    let (low, high) = (a.min(b), a.max(b));
    parents[high as usize] = low;
    low
}

impl Regions {
    /// Finds the regions of `field`.
    ///
    /// Two pixels side by side are in one region if both are ink or both
    /// paper. Two that touch only at a corner are joined when the field says
    /// that colour is the one joined across that corner.
    pub(crate) fn of(field: &Field) -> Self {
        let (width, height) = (field.width() as usize, field.height() as usize);
        let ink: Vec<bool> = field
            .values()
            .as_slice()
            .iter()
            .map(|&value| value > 0.0)
            .collect();
        let at = |x: usize, y: usize| ink[y * width + x];

        // First pass: provisional labels, and which of them turn out to be
        // one region.
        let mut labels = vec![0u32; width * height];
        let mut parents: Vec<u32> = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let here = at(x, y);
                let mut label: Option<u32> = None;
                let mut join = |other: u32, parents: &mut Vec<u32>| {
                    label = Some(match label {
                        Some(label) => union(parents, label, other),
                        None => other,
                    });
                };
                if x > 0 && at(x - 1, y) == here {
                    join(labels[y * width + x - 1], &mut parents);
                }
                if y > 0 {
                    if at(x, y - 1) == here {
                        join(labels[(y - 1) * width + x], &mut parents);
                    }
                    // Up and to the left, across a corner: only if the two
                    // pixels beside the corner are the other colour, and the
                    // field joins this colour there.
                    if x > 0
                        && at(x - 1, y - 1) == here
                        && at(x, y - 1) != here
                        && at(x - 1, y) != here
                        && field.saddle_joins_ink(x as i64 - 1, y as i64 - 1) == here
                    {
                        join(labels[(y - 1) * width + x - 1], &mut parents);
                    }
                    // Up and to the right, likewise.
                    if x + 1 < width
                        && at(x + 1, y - 1) == here
                        && at(x, y - 1) != here
                        && at(x + 1, y) != here
                        && field.saddle_joins_ink(x as i64, y as i64 - 1) == here
                    {
                        join(labels[(y - 1) * width + x + 1], &mut parents);
                    }
                }
                labels[y * width + x] = label.unwrap_or_else(|| {
                    let new = parents.len() as u32;
                    parents.push(new);
                    new
                });
            }
        }

        // Second pass: final labels, numbered in the order regions are met,
        // and what is known of each.
        const UNSEEN: u32 = u32::MAX;
        let mut numbers = vec![UNSEEN; parents.len()];
        let mut regions: Vec<Region> = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let index = y * width + x;
                let root = find(&mut parents, labels[index]) as usize;
                let on_edge = x == 0 || y == 0 || x + 1 == width || y + 1 == height;
                let (x32, y32) = (x as u32, y as u32);
                if numbers[root] == UNSEEN {
                    numbers[root] = regions.len() as u32;
                    // The first pixel of a region, reading row by row, is
                    // its topmost row's leftmost. The pixel to its left is
                    // of the other colour and outside the region's outline,
                    // so it belongs to the region that lies all round this
                    // one. Regions are met in reading order, so that one
                    // already has its number.
                    let around = (x > 0).then(|| labels[index - 1]);
                    regions.push(Region {
                        ink: ink[index],
                        pixels: 0,
                        min_x: x32,
                        max_x: x32,
                        min_y: y32,
                        max_y: y32,
                        on_edge: false,
                        around,
                    });
                }
                let number = numbers[root];
                labels[index] = number;
                let region = &mut regions[number as usize];
                region.pixels += 1;
                region.min_x = region.min_x.min(x32);
                region.max_x = region.max_x.max(x32);
                region.max_y = y32;
                region.on_edge |= on_edge;
            }
        }
        Self {
            width: field.width(),
            labels,
            regions,
        }
    }

    /// The region of the pixel at `(x, y)`.
    pub(crate) fn label(&self, x: u32, y: u32) -> u32 {
        self.labels[y as usize * self.width as usize + x as usize]
    }

    /// How many regions of ink there are.
    #[cfg(test)]
    pub(crate) fn ink_regions(&self) -> usize {
        self.regions.iter().filter(|region| region.ink).count()
    }
}

/// What the cleanup pass did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Cleaned {
    /// Specks of ink that were removed.
    pub specks_removed: usize,
    /// Pinholes in the ink that were filled.
    pub holes_filled: usize,
}

/// Removes specks from `field` and fills pinholes: every region of ink, and
/// every region of paper enclosed by ink, that fits in a square of
/// `speck_px` pixels a side. A side of less than one pixel removes nothing.
///
/// A speck inside a speck goes the way of the outermost: a dot of ink with a
/// pinhole in it disappears whole.
///
/// Returns the regions of the cleaned field with what was done.
pub(crate) fn clean(field: &mut Field, speck_px: f64) -> (Regions, Cleaned) {
    let mut regions = Regions::of(field);
    let mut cleaned = Cleaned::default();
    if speck_px.is_nan() || speck_px < 1.0 {
        return (regions, cleaned);
    }

    // A region of paper that reaches the picture's edge is open to the
    // outside: it is background, never a hole.
    let is_speck: Vec<bool> = regions
        .regions
        .iter()
        .map(|region| region.fits(speck_px) && (region.ink || !region.on_edge))
        .collect();
    if !is_speck.contains(&true) {
        return (regions, cleaned);
    }

    // Each speck becomes part of the nearest region around it that is not
    // one. Regions are numbered so that the one around comes first, so one
    // pass in order settles every speck.
    const OUTSIDE: u32 = u32::MAX;
    let mut becomes: Vec<u32> = (0..regions.regions.len() as u32).collect();
    for (index, region) in regions.regions.iter().enumerate() {
        if is_speck[index] {
            becomes[index] = match region.around {
                Some(around) => becomes[around as usize],
                None => OUTSIDE,
            };
        }
    }
    let ink_of =
        |label: u32, regions: &Regions| label != OUTSIDE && regions.regions[label as usize].ink;
    for (index, region) in regions.regions.iter().enumerate() {
        if is_speck[index] && region.ink != ink_of(becomes[index], &regions) {
            if region.ink {
                cleaned.specks_removed += 1;
            } else {
                cleaned.holes_filled += 1;
            }
        }
    }

    // Change the pixels: a speck takes the colour of what it becomes part
    // of. Its values keep their size, so that nothing nearby moves.
    for (index, value) in field.values_mut().as_mut_slice().iter_mut().enumerate() {
        let label = regions.labels[index];
        if !is_speck[label as usize] {
            continue;
        }
        let target = becomes[label as usize];
        let ink = ink_of(target, &regions);
        if (*value > 0.0) != ink {
            *value = if ink {
                // A filled pinhole lies wholly among ink, so its size
                // places no edge; it need only be ink.
                value.abs().max(f32::MIN_POSITIVE)
            } else {
                -value.abs()
            };
        }
    }

    // The regions as they now are. Merging changes the counts and extents
    // of the regions that grew, and none of that is needed again, so the
    // simplest thing that is certainly right is to find them afresh.
    regions = Regions::of(field);
    (regions, cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::raster::BitImage;

    fn field(rows: &[&str]) -> Field {
        let width = rows[0].len() as u32;
        let mask: Vec<bool> = rows
            .iter()
            .flat_map(|row| row.chars().map(|c| c == '#'))
            .collect();
        Field::from_mask(&BitImage::from_vec(width, rows.len() as u32, mask).unwrap())
    }

    fn picture(field: &Field) -> Vec<String> {
        field
            .mask()
            .rows()
            .map(|row| row.iter().map(|&ink| if ink { '#' } else { '.' }).collect())
            .collect()
    }

    #[test]
    fn regions_are_found_with_their_extents() {
        let field = field(&["........", ".###....", ".#.#..#.", ".###....", "........"]);
        let regions = Regions::of(&field);
        // The background, the ring, the dot and the hole in the ring.
        assert_eq!(regions.regions.len(), 4);
        assert_eq!(regions.ink_regions(), 2);
        let background = &regions.regions[0];
        assert!(!background.ink && background.on_edge);
        assert_eq!(background.around, None);
        let ring = &regions.regions[1];
        assert!(ring.ink && !ring.on_edge);
        assert_eq!(ring.pixels, 8);
        assert_eq!(
            (ring.min_x, ring.max_x, ring.min_y, ring.max_y),
            (1, 3, 1, 3)
        );
        assert_eq!(ring.around, Some(0));
        let hole = &regions.regions[2];
        assert!(!hole.ink && !hole.on_edge);
        assert_eq!(hole.pixels, 1);
        assert_eq!(hole.around, Some(1), "the hole lies in the ring");
        let dot = &regions.regions[3];
        assert!(dot.ink);
        assert_eq!(dot.around, Some(0));
        assert_eq!(regions.label(2, 2), 2);
        assert_eq!(regions.label(6, 2), 3);
        assert_eq!(regions.label(7, 4), 0);
    }

    #[test]
    fn pixels_touching_at_a_corner_are_joined_as_the_field_says() {
        // A diagonal hairline is one region.
        let line = field(&["#....", ".#...", "..#..", "...#.", "....#"]);
        let regions = Regions::of(&line);
        assert_eq!(regions.ink_regions(), 1);
        assert_eq!(regions.regions.iter().filter(|r| !r.ink).count(), 2);

        // Squares meeting at a corner are two regions, and the paper is one.
        let board = field(&["##..", "##..", "..##", "..##"]);
        let regions = Regions::of(&board);
        assert_eq!(regions.ink_regions(), 2);
        assert_eq!(regions.regions.len(), 3);
    }

    #[test]
    fn specks_go_and_pinholes_are_filled() {
        let mut field = field(&[
            "..........",
            ".#....#...",
            "......##..",
            "..######..",
            "..##.###..",
            "..######..",
            "..######..",
            "..........",
        ]);
        let (regions, cleaned) = clean(&mut field, 2.0);
        assert_eq!(
            cleaned,
            Cleaned {
                specks_removed: 1,
                holes_filled: 1
            }
        );
        assert_eq!(
            picture(&field),
            [
                "..........",
                "......#...",
                "......##..",
                "..######..",
                "..######..",
                "..######..",
                "..######..",
                "..........",
            ]
        );
        assert_eq!(regions.regions.len(), 2);
        assert_eq!(regions.ink_regions(), 1);
    }

    #[test]
    fn a_hairline_is_not_a_speck() {
        let rows = [
            "............",
            ".##########.",
            "............",
            ".#.#........",
            "............",
        ];
        let mut field = field(&rows);
        let (_, cleaned) = clean(&mut field, 3.0);
        // The line holds ten pixels and the two dots one each, but only the
        // dots are small in every direction.
        assert_eq!(cleaned.specks_removed, 2);
        assert_eq!(picture(&field)[1], ".##########.");
        assert_eq!(picture(&field)[3], "............");
    }

    #[test]
    fn a_white_line_across_ink_is_not_a_pinhole() {
        let rows = [
            "............",
            ".##########.",
            ".#........#.",
            ".##########.",
            ".####.#####.",
            ".##########.",
            "............",
        ];
        let mut field = field(&rows);
        let (_, cleaned) = clean(&mut field, 3.0);
        assert_eq!(cleaned.holes_filled, 1);
        assert_eq!(picture(&field)[2], ".#........#.");
        assert_eq!(picture(&field)[4], ".##########.");
    }

    #[test]
    fn a_speck_inside_a_speck_goes_with_it() {
        // A ring three pixels across with a hole: the whole thing is a
        // speck, so the hole is not filled, it disappears with the ring.
        let mut field = field(&[".......", ".###...", ".#.#...", ".###...", "......."]);
        let (regions, cleaned) = clean(&mut field, 3.0);
        assert_eq!(cleaned.specks_removed, 1);
        assert_eq!(cleaned.holes_filled, 0);
        assert_eq!(field.ink_pixels(), 0);
        assert_eq!(regions.regions.len(), 1);

        // The same ring as a hole in a field of ink: filled, dot and all.
        let mut field = self::field(&[
            "#######", "#...###", "#.#.###", "#...###", "#######", "#######",
        ]);
        let (_, cleaned) = clean(&mut field, 3.0);
        assert_eq!(cleaned.holes_filled, 1);
        assert_eq!(cleaned.specks_removed, 0);
        assert_eq!(field.ink_pixels(), 42);
    }

    #[test]
    fn paper_open_to_the_edge_is_never_filled() {
        let mut field = field(&["#####", "#.###", "###.#", "###.#"]);
        let (_, cleaned) = clean(&mut field, 3.0);
        // The pinhole is filled; the notch that reaches the edge is not.
        assert_eq!(cleaned.holes_filled, 1);
        assert_eq!(picture(&field), ["#####", "#####", "###.#", "###.#"]);
    }

    #[test]
    fn a_side_of_less_than_a_pixel_removes_nothing() {
        let rows = ["....", ".#..", "....", "...."];
        for side in [0.0, 0.8, f64::NAN, -3.0] {
            let mut field = field(&rows);
            let (_, cleaned) = clean(&mut field, side);
            assert_eq!(cleaned, Cleaned::default(), "{side}");
            assert_eq!(field.ink_pixels(), 1);
        }
        // One pixel is the smallest speck there is.
        let mut field = field(&rows);
        let (_, cleaned) = clean(&mut field, 1.0);
        assert_eq!(cleaned.specks_removed, 1);
    }

    #[test]
    fn cleaning_keeps_the_size_of_the_values_it_changes() {
        use ember_core::raster::Raster;
        let values = Raster::from_vec(
            3,
            3,
            vec![-0.5, -0.5, -0.5, -0.5, 0.2, -0.5, -0.5, -0.5, -0.5],
        )
        .unwrap();
        let mut field = Field::from_values(values);
        clean(&mut field, 1.0);
        assert_eq!(field.values()[(1, 1)], -0.2);
    }
}
