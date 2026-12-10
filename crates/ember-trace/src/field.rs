//! The ink field: a picture split into ink and paper, with the boundary
//! between them known to a fraction of a pixel.
//!
//! A [`Field`] holds one number for every pixel: greater than zero where the
//! pixel is ink, zero or less where it is paper, and of a size that says how
//! far the pixel is from the boundary. A bitmap says only which side a pixel
//! is on. The field also says where between two pixels the edge lies: a
//! pixel just above zero next to one far below it puts the edge close to the
//! first. Tracing follows that edge ([`crate::contour`]), which is how an
//! anti-aliased logo of a few hundred pixels comes out with edges finer than
//! its pixels.
//!
//! Thresholding makes a field ([`crate::threshold`]); cleanup changes it in
//! place ([`crate::region`]); a bitmap can be turned into one
//! ([`Field::from_mask`]), with its edges then half-way between pixels.

use ember_core::geometry::PixelSize;
use ember_core::raster::{BitImage, Raster};

/// The largest magnitude a field value is kept to. Anything beyond it says
/// nothing more about where an edge is.
const LIMIT: f32 = 1.0e6;

/// A picture split into ink and paper; see the [module](self).
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    values: Raster<f32>,
}

impl Field {
    /// A field from its values: greater than zero is ink. A value that is
    /// not a number counts as paper.
    pub fn from_values(mut values: Raster<f32>) -> Self {
        for value in values.as_mut_slice() {
            *value = if value.is_nan() {
                -1.0
            } else {
                value.clamp(-LIMIT, LIMIT)
            };
        }
        Self { values }
    }

    /// The field of a bitmap in which `true` is ink. Its edges lie half-way
    /// between an ink pixel and a paper one, which is where the edge of a
    /// pixel is.
    pub fn from_mask(mask: &BitImage) -> Self {
        Self {
            values: mask.map(|&ink| if ink { 0.5 } else { -0.5 }),
        }
    }

    /// The dimensions in pixels.
    pub fn size(&self) -> PixelSize {
        self.values.size()
    }

    /// Pixels per row.
    pub fn width(&self) -> u32 {
        self.values.width()
    }

    /// Number of rows.
    pub fn height(&self) -> u32 {
        self.values.height()
    }

    /// The values, row by row.
    pub fn values(&self) -> &Raster<f32> {
        &self.values
    }

    /// The values, for changing. They must stay numbers.
    pub(crate) fn values_mut(&mut self) -> &mut Raster<f32> {
        &mut self.values
    }

    /// Whether the pixel at `(x, y)` is ink. Outside the picture nothing is.
    pub fn is_ink(&self, x: u32, y: u32) -> bool {
        self.values.get(x, y).is_some_and(|&value| value > 0.0)
    }

    /// The field as a bitmap: `true` where there is ink. This is the
    /// picture a threshold preview shows.
    pub fn mask(&self) -> BitImage {
        self.values.map(|&value| value > 0.0)
    }

    /// How many pixels are ink.
    pub fn ink_pixels(&self) -> u64 {
        self.values
            .as_slice()
            .iter()
            .filter(|&&value| value > 0.0)
            .count() as u64
    }

    /// The value at a pixel that may lie outside the picture, where `x` and
    /// `y` are whole pixels and may be negative.
    ///
    /// Outside, the value is that of the nearest pixel inside, made paper:
    /// the same size with the sign of paper. An ink pixel on the picture's
    /// edge then has its boundary exactly half-way to the pixel beyond it,
    /// which is the edge of the picture, so a shape cut off by the picture
    /// is closed along that edge.
    pub(crate) fn at(&self, x: i64, y: i64) -> f32 {
        let (width, height) = (i64::from(self.width()), i64::from(self.height()));
        if x >= 0 && y >= 0 && x < width && y < height {
            self.values[(x as u32, y as u32)]
        } else {
            let inside = self.values[(x.clamp(0, width - 1) as u32, y.clamp(0, height - 1) as u32)];
            -inside.abs()
        }
    }

    /// Whether the pixel at `(x, y)`, which may lie outside the picture, is
    /// ink.
    pub(crate) fn ink_at(&self, x: i64, y: i64) -> bool {
        x >= 0 && y >= 0 && self.is_ink(x as u32, y as u32)
    }

    /// In a block of two by two pixels where ink and paper sit on opposite
    /// diagonals, whether the two ink pixels are joined (`true`) or the two
    /// paper ones are. `(x, y)` is the block's top-left pixel.
    ///
    /// Every part of tracing that has to decide this asks here, so that the
    /// regions that are counted and cleaned up are exactly the ones the
    /// outlines go round.
    ///
    /// The four values are averaged, which is the value half-way between
    /// them: ink there joins the ink. When that is exactly neither, as in a
    /// bitmap, the colour that is scarcer in the pixels around is joined, so
    /// that a diagonal hairline stays one line; and when that is even too,
    /// as on a chessboard, the paper is, so that squares meeting at a corner
    /// stay squares. (The idea of joining the scarcer colour is the
    /// "minority" turn policy of Selinger, "Potrace: a polygon-based tracing
    /// algorithm", 2003.)
    pub(crate) fn saddle_joins_ink(&self, x: i64, y: i64) -> bool {
        let middle =
            (self.at(x, y) + self.at(x + 1, y)) + (self.at(x, y + 1) + self.at(x + 1, y + 1));
        if middle > 0.0 {
            return true;
        }
        if middle < 0.0 {
            return false;
        }
        // The twelve pixels around the block, or as many of them as the
        // picture has: what lies beyond its edge is not known to be either.
        // Half of the block itself is ink, so it does not tip the count.
        let (width, height) = (i64::from(self.width()), i64::from(self.height()));
        let (mut ink, mut paper) = (0, 0);
        for dy in -1..=2 {
            for dx in -1..=2 {
                let in_block = (0..=1).contains(&dx) && (0..=1).contains(&dy);
                let (px, py) = (x + dx, y + dy);
                if in_block || px < 0 || py < 0 || px >= width || py >= height {
                    continue;
                }
                if self.values[(px as u32, py as u32)] > 0.0 {
                    ink += 1;
                } else {
                    paper += 1;
                }
            }
        }
        ink < paper
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(width: u32, rows: &[&str]) -> Field {
        let mask: Vec<bool> = rows
            .iter()
            .flat_map(|row| row.chars().map(|c| c == '#'))
            .collect();
        Field::from_mask(&BitImage::from_vec(width, rows.len() as u32, mask).unwrap())
    }

    #[test]
    fn a_bitmap_becomes_a_field_and_back() {
        let field = field(3, &["#.#", "..#"]);
        assert_eq!(field.size(), PixelSize::new(3, 2));
        assert_eq!((field.width(), field.height()), (3, 2));
        assert_eq!(field.ink_pixels(), 3);
        assert!(field.is_ink(0, 0) && !field.is_ink(1, 0) && field.is_ink(2, 1));
        assert!(!field.is_ink(3, 0) && !field.is_ink(0, 2));
        assert_eq!(
            field.mask().as_slice(),
            &[true, false, true, false, false, true]
        );
        assert_eq!(field.values()[(0, 0)], 0.5);
        assert_eq!(field.values()[(1, 0)], -0.5);
    }

    #[test]
    fn values_that_are_not_numbers_are_paper() {
        let values =
            Raster::from_vec(4, 1, vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.25]).unwrap();
        let field = Field::from_values(values);
        assert_eq!(field.mask().as_slice(), &[false, true, false, true]);
        assert!(field.values().as_slice().iter().all(|v| v.is_finite()));
        // Exactly zero is paper.
        let zero = Field::from_values(Raster::new(1, 1, 0.0).unwrap());
        assert!(!zero.is_ink(0, 0));
    }

    #[test]
    fn beyond_the_picture_is_paper_of_the_same_size() {
        let values = Raster::from_vec(2, 1, vec![0.25, -0.75]).unwrap();
        let field = Field::from_values(values);
        assert_eq!(field.at(0, 0), 0.25);
        assert_eq!(field.at(-1, 0), -0.25);
        assert_eq!(field.at(0, -1), -0.25);
        assert_eq!(field.at(-5, 9), -0.25);
        assert_eq!(field.at(2, 0), -0.75);
        assert!(!field.ink_at(-1, 0) && field.ink_at(0, 0) && !field.ink_at(1, 0));
    }

    #[test]
    fn a_diagonal_hairline_stays_one_line() {
        // Ink is scarce around every block: the diagonal is joined.
        let line = field(5, &["#....", ".#...", "..#..", "...#.", "....#"]);
        assert!(line.saddle_joins_ink(1, 1));
        // The same picture inverted: a hairline gap stays one gap.
        let gap = field(5, &[".####", "#.###", "##.##", "###.#", "####."]);
        assert!(!gap.saddle_joins_ink(1, 1));
        // At the picture's corner too, where most of the pixels around lie
        // beyond its edge and say nothing.
        assert!(line.saddle_joins_ink(0, 0) && line.saddle_joins_ink(3, 3));
        assert!(!gap.saddle_joins_ink(0, 0) && !gap.saddle_joins_ink(3, 3));
    }

    #[test]
    fn squares_meeting_at_a_corner_stay_apart() {
        let board = field(4, &["##..", "##..", "..##", "..##"]);
        assert!(!board.saddle_joins_ink(1, 1));
    }

    #[test]
    fn the_value_between_four_pixels_decides_when_it_can() {
        // Strong ink on one diagonal, faint paper on the other: the middle
        // is ink.
        let strong =
            Field::from_values(Raster::from_vec(2, 2, vec![0.4, -0.1, -0.1, 0.4]).unwrap());
        assert!(strong.saddle_joins_ink(0, 0));
        let faint = Field::from_values(Raster::from_vec(2, 2, vec![0.1, -0.4, -0.4, 0.1]).unwrap());
        assert!(!faint.saddle_joins_ink(0, 0));
    }
}
