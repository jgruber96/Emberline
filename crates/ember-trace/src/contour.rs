//! Contours: the boundary between ink and paper, followed to a fraction of
//! a pixel.
//!
//! The boundary is where the [`Field`] passes through zero. Between two
//! neighbouring pixels, one ink and one paper, it is put where a straight
//! line from the one value to the other reaches zero: close to the pixel
//! that is only just on its side. Joining those points round each region
//! gives closed outlines that are finer than the pixels they came from.
//! (This is the method known as marching squares.)
//!
//! # Coordinates
//!
//! Points are in pixels, with the picture reaching from `(0, 0)` to
//! `(width, height)`; the centre of pixel `(x, y)` is at `(x + 0.5, y +
//! 0.5)`. A shape that runs off the picture is closed along its edge.
//!
//! # Direction
//!
//! Every contour is followed with the ink on its right. An outline
//! therefore runs clockwise as drawn and encloses a positive area, and a
//! hole runs the other way and encloses a negative one, which is the way
//! round `ember_core::vector` wants them for the non-zero winding rule.

use ember_core::vector::Point;

use crate::field::Field;
use crate::region::Regions;

/// One connected area of ink: its outline, and the holes in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    /// The outer boundary, clockwise as drawn. The last point joins back to
    /// the first.
    pub outline: Vec<Point>,
    /// The boundaries of the holes, each running the other way.
    pub holes: Vec<Vec<Point>>,
}

impl Shape {
    /// The area of ink, in square pixels: the outline's less the holes'.
    pub fn area(&self) -> f64 {
        signed_area(&self.outline) + self.holes.iter().map(|hole| signed_area(hole)).sum::<f64>()
    }

    /// How many points the shape's contours have.
    pub fn point_count(&self) -> usize {
        self.outline.len() + self.holes.iter().map(Vec::len).sum::<usize>()
    }
}

/// The area enclosed by a closed polyline, positive when it runs clockwise
/// as drawn (with `y` down).
pub fn signed_area(points: &[Point]) -> f64 {
    let mut twice = 0.0;
    for (index, &from) in points.iter().enumerate() {
        let to = points[(index + 1) % points.len()];
        twice += from.cross(to);
    }
    twice / 2.0
}

/// The contours of a field.
#[derive(Debug, Clone, PartialEq)]
pub struct Contours {
    /// The shapes, in the order their outlines are met reading the picture
    /// row by row.
    pub shapes: Vec<Shape>,
    /// How much of the boundary lies somewhere other than half-way between
    /// two pixels, from 0 to 1. A bitmap gives 0: its edges are known to
    /// the pixel and no better. An anti-aliased picture gives nearly 1.
    pub softness: f64,
}

/// The four sides of a cell, the square between four neighbouring pixel
/// centres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Top = 0,
    Right = 1,
    Bottom = 2,
    Left = 3,
}

/// The four corners of a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Corner {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
}

/// One piece of boundary crossing a cell: the side it comes in by, the side
/// it leaves by, and a corner that is ink and lies on its right.
type Crossing = (Side, Side, Corner);

/// The closest a boundary point is put to a pixel centre, as a fraction of
/// the way to the next: it keeps two points from ever landing on each other.
const MARGIN: f64 = 1.0 / 1024.0;

/// A crossing counts as half-way when it is within this of the middle.
const HALF_WAY: f64 = 0.02;

/// Follows the boundary of every region of ink in `field`.
pub fn contours(field: &Field) -> Contours {
    follow(field, &Regions::of(field))
}

/// Follows the boundary of every region of ink in `field`, whose regions
/// are `regions`.
pub(crate) fn follow(field: &Field, regions: &Regions) -> Contours {
    Follower::new(field).run(regions)
}

struct Follower<'a> {
    field: &'a Field,
    width: usize,
    height: usize,
    /// Whether each pixel is ink, with a ring of paper round the picture.
    ink: Vec<bool>,
    /// For each cell, the sides a followed boundary has come in by.
    visited: Vec<u8>,
    soft: u64,
    crossings: u64,
}

impl<'a> Follower<'a> {
    fn new(field: &'a Field) -> Self {
        let (width, height) = (field.width() as usize, field.height() as usize);
        let mut ink = vec![false; (width + 2) * (height + 2)];
        for (y, row) in field.values().rows().enumerate() {
            let start = (y + 1) * (width + 2) + 1;
            for (padded, &value) in ink[start..start + width].iter_mut().zip(row) {
                *padded = value > 0.0;
            }
        }
        Self {
            field,
            width,
            height,
            ink,
            visited: vec![0; (width + 1) * (height + 1)],
            soft: 0,
            crossings: 0,
        }
    }

    /// Whether the pixel at `(x, y)` is ink, where `x` runs from -1 to the
    /// width and `y` from -1 to the height.
    fn is_ink(&self, x: i64, y: i64) -> bool {
        self.ink[(y + 1) as usize * (self.width + 2) + (x + 1) as usize]
    }

    /// The pieces of boundary that cross cell `(cx, cy)`: the square whose
    /// corners are the centres of pixels `(cx - 1, cy - 1)` to `(cx, cy)`.
    fn crossings_of(&self, cx: usize, cy: usize) -> ([Crossing; 2], usize) {
        use Corner::{BottomLeft, BottomRight, TopLeft, TopRight};
        use Side::{Bottom, Left, Right, Top};
        let (x, y) = (cx as i64, cy as i64);
        let top_left = self.is_ink(x - 1, y - 1);
        let top_right = self.is_ink(x, y - 1);
        let bottom_right = self.is_ink(x, y);
        let bottom_left = self.is_ink(x - 1, y);
        let none = (Top, Top, TopLeft);
        let one = |crossing: Crossing| ([crossing, none], 1);
        // Each piece runs with the ink on its right.
        match (top_left, top_right, bottom_right, bottom_left) {
            (false, false, false, false) | (true, true, true, true) => ([none, none], 0),
            // One corner of ink.
            (true, false, false, false) => one((Top, Left, TopLeft)),
            (false, true, false, false) => one((Right, Top, TopRight)),
            (false, false, true, false) => one((Bottom, Right, BottomRight)),
            (false, false, false, true) => one((Left, Bottom, BottomLeft)),
            // One corner of paper.
            (false, true, true, true) => one((Left, Top, TopRight)),
            (true, false, true, true) => one((Top, Right, TopLeft)),
            (true, true, false, true) => one((Right, Bottom, TopLeft)),
            (true, true, true, false) => one((Bottom, Left, TopLeft)),
            // Ink along one side.
            (true, true, false, false) => one((Right, Left, TopLeft)),
            (false, false, true, true) => one((Left, Right, BottomLeft)),
            (true, false, false, true) => one((Top, Bottom, TopLeft)),
            (false, true, true, false) => one((Bottom, Top, TopRight)),
            // Ink on one diagonal and paper on the other: the field says
            // which of the two is joined across the middle.
            (true, false, true, false) => {
                if self.field.saddle_joins_ink(x - 1, y - 1) {
                    ([(Top, Right, TopLeft), (Bottom, Left, BottomRight)], 2)
                } else {
                    ([(Top, Left, TopLeft), (Bottom, Right, BottomRight)], 2)
                }
            }
            (false, true, false, true) => {
                if self.field.saddle_joins_ink(x - 1, y - 1) {
                    ([(Left, Top, TopRight), (Right, Bottom, BottomLeft)], 2)
                } else {
                    ([(Right, Top, TopRight), (Left, Bottom, BottomLeft)], 2)
                }
            }
        }
    }

    /// Where the boundary crosses `side` of cell `(cx, cy)`.
    fn point_on(&mut self, cx: usize, cy: usize, side: Side) -> Point {
        let (x, y) = (cx as i64, cy as i64);
        // The two pixels the side runs between, left or upper first, so that
        // the two cells that share a side put the point in the same place.
        let ((ax, ay), (bx, by)) = match side {
            Side::Top => ((x - 1, y - 1), (x, y - 1)),
            Side::Bottom => ((x - 1, y), (x, y)),
            Side::Left => ((x - 1, y - 1), (x - 1, y)),
            Side::Right => ((x, y - 1), (x, y)),
        };
        let a = f64::from(self.field.at(ax, ay));
        let b = f64::from(self.field.at(bx, by));
        // One is ink and the other is not, so they differ.
        let along = (a / (a - b)).clamp(MARGIN, 1.0 - MARGIN);
        self.crossings += 1;
        if (along - 0.5).abs() > HALF_WAY {
            self.soft += 1;
        }
        // Pixel centres are at the half pixels.
        let (x, y) = (x as f64, y as f64);
        match side {
            Side::Top => Point::new(x - 0.5 + along, y - 0.5),
            Side::Bottom => Point::new(x - 0.5 + along, y + 0.5),
            Side::Left => Point::new(x - 0.5, y - 0.5 + along),
            Side::Right => Point::new(x + 0.5, y - 0.5 + along),
        }
    }

    /// Follows the boundary that comes into cell `(cx, cy)` by `entry`, all
    /// the way round.
    fn contour(&mut self, cx: usize, cy: usize, entry: Side) -> Vec<Point> {
        let mut points = Vec::new();
        let (mut x, mut y, mut side) = (cx, cy, entry);
        loop {
            self.visited[y * (self.width + 1) + x] |= 1 << side as u8;
            let (crossings, count) = self.crossings_of(x, y);
            let &(_, exit, _) = crossings[..count]
                .iter()
                .find(|crossing| crossing.0 == side)
                .expect("a boundary that enters a cell crosses it");
            points.push(self.point_on(x, y, exit));
            // The cell beyond the side just left, which is entered by its
            // opposite side.
            (x, y, side) = match exit {
                Side::Top => (x, y - 1, Side::Bottom),
                Side::Right => (x + 1, y, Side::Left),
                Side::Bottom => (x, y + 1, Side::Top),
                Side::Left => (x - 1, y, Side::Right),
            };
            if (x, y, side) == (cx, cy, entry) {
                return points;
            }
        }
    }

    fn run(mut self, regions: &Regions) -> Contours {
        let mut shapes: Vec<Shape> = Vec::new();
        // Which shape each region of ink has become.
        let mut shape_of: Vec<Option<usize>> = vec![None; regions.regions.len()];
        for cy in 0..=self.height {
            for cx in 0..=self.width {
                let (crossings, count) = self.crossings_of(cx, cy);
                for &(entry, _, corner) in &crossings[..count] {
                    if self.visited[cy * (self.width + 1) + cx] & (1 << entry as u8) != 0 {
                        continue;
                    }
                    let points = self.contour(cx, cy, entry);
                    // The ink on the contour's right is a pixel of the
                    // picture: there is none beyond it.
                    let (ink_x, ink_y) = match corner {
                        Corner::TopLeft => (cx - 1, cy - 1),
                        Corner::TopRight => (cx, cy - 1),
                        Corner::BottomRight => (cx, cy),
                        Corner::BottomLeft => (cx - 1, cy),
                    };
                    let region = regions.label(ink_x as u32, ink_y as u32) as usize;
                    let index = *shape_of[region].get_or_insert_with(|| {
                        shapes.push(Shape {
                            outline: Vec::new(),
                            holes: Vec::new(),
                        });
                        shapes.len() - 1
                    });
                    let shape = &mut shapes[index];
                    if signed_area(&points) > 0.0 && shape.outline.is_empty() {
                        shape.outline = points;
                    } else {
                        shape.holes.push(points);
                    }
                }
            }
        }
        debug_assert!(
            shapes.iter().all(|shape| !shape.outline.is_empty()),
            "every region of ink has an outline"
        );
        shapes.retain(|shape| !shape.outline.is_empty());
        let softness = if self.crossings == 0 {
            0.0
        } else {
            self.soft as f64 / self.crossings as f64
        };
        Contours { shapes, softness }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::raster::{BitImage, Raster};

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn field(rows: &[&str]) -> Field {
        let width = rows[0].len() as u32;
        let mask: Vec<bool> = rows
            .iter()
            .flat_map(|row| row.chars().map(|c| c == '#'))
            .collect();
        Field::from_mask(&BitImage::from_vec(width, rows.len() as u32, mask).unwrap())
    }

    #[test]
    fn a_single_pixel_is_a_diamond_round_its_centre() {
        let contours = contours(&field(&["...", ".#.", "..."]));
        assert_eq!(contours.shapes.len(), 1);
        let shape = &contours.shapes[0];
        assert!(shape.holes.is_empty());
        // Half-way to each neighbour, clockwise as drawn from the top.
        assert_eq!(
            shape.outline,
            [pt(1.5, 1.0), pt(2.0, 1.5), pt(1.5, 2.0), pt(1.0, 1.5)]
        );
        assert_eq!(shape.area(), 0.5);
        assert_eq!(contours.softness, 0.0);
    }

    #[test]
    fn a_block_has_its_edges_on_the_pixel_edges_and_its_corners_cut() {
        let contours = contours(&field(&["......", ".####.", ".####.", ".####.", "......"]));
        let shape = &contours.shapes[0];
        // A 4 x 3 block less half of a half-pixel square at each corner.
        assert_eq!(shape.area(), 12.0 - 4.0 * 0.125);
        assert_eq!(shape.outline.len(), 14);
        for point in &shape.outline {
            let on_edge = point.x == 1.0 || point.x == 5.0 || point.y == 1.0 || point.y == 4.0;
            assert!(on_edge, "{point:?} is not on the block's edge");
        }
        assert_eq!(shape.point_count(), 14);
    }

    #[test]
    fn a_hole_runs_the_other_way() {
        let contours = contours(&field(&[
            ".......", ".#####.", ".#...#.", ".#...#.", ".#####.", ".......",
        ]));
        assert_eq!(contours.shapes.len(), 1);
        let shape = &contours.shapes[0];
        assert_eq!(shape.holes.len(), 1);
        assert!(signed_area(&shape.outline) > 0.0);
        assert!(signed_area(&shape.holes[0]) < 0.0);
        // 5 x 4 less its cut corners, and a 3 x 2 hole less its own: the
        // two cancel, and the area is the fourteen pixels of ink.
        assert_eq!(signed_area(&shape.outline), 20.0 - 0.5);
        assert_eq!(signed_area(&shape.holes[0]), -(6.0 - 0.5));
        assert_eq!(shape.area(), 14.0);
    }

    #[test]
    fn an_island_in_a_hole_is_a_shape_of_its_own() {
        let contours = contours(&field(&[
            "#########",
            "#.......#",
            "#.#####.#",
            "#.#...#.#",
            "#.#.#.#.#",
            "#.#...#.#",
            "#.#####.#",
            "#.......#",
            "#########",
        ]));
        // The frame, the ring inside it, and the dot inside that.
        assert_eq!(contours.shapes.len(), 3);
        let holes: Vec<usize> = contours.shapes.iter().map(|s| s.holes.len()).collect();
        assert_eq!(holes, [1, 1, 0]);
        // Shapes come in the order their outlines are met.
        assert_eq!(contours.shapes[0].outline[0].y, 0.0);
        assert!(contours.shapes[1].outline[0].y > 1.0);
    }

    #[test]
    fn a_shape_that_runs_off_the_picture_is_closed_along_its_edge() {
        let contours = contours(&field(&["###", "###"]));
        let shape = &contours.shapes[0];
        // The whole picture, less the four cut corners.
        assert_eq!(shape.area(), 6.0 - 0.5);
        for point in &shape.outline {
            assert!((0.0..=3.0).contains(&point.x) && (0.0..=2.0).contains(&point.y));
            let on_edge = point.x == 0.0 || point.x == 3.0 || point.y == 0.0 || point.y == 2.0;
            assert!(on_edge, "{point:?}");
        }
    }

    #[test]
    fn the_edge_falls_where_the_values_say() {
        // A soft vertical edge: full ink, a pixel three quarters covered,
        // paper. With the level at one half the edge is a quarter of a
        // pixel past the middle pixel's centre.
        let values = Raster::from_fn(3, 3, |x, _| [0.5f32, 0.25, -0.5][x as usize]).unwrap();
        let contours = contours(&Field::from_values(values));
        let shape = &contours.shapes[0];
        let right = shape
            .outline
            .iter()
            .map(|point| point.x)
            .fold(f64::MIN, f64::max);
        // Between the centres at 1.5 and 2.5, a third of the way.
        assert!((right - (1.5 + 1.0 / 3.0)).abs() < 1e-9, "{right}");
        assert!(contours.softness > 0.2);
    }

    #[test]
    fn a_diagonal_hairline_is_one_shape_and_a_chessboard_is_many() {
        let line = contours(&field(&["#....", ".#...", "..#..", "...#.", "....#"]));
        assert_eq!(line.shapes.len(), 1);
        assert!(line.shapes[0].holes.is_empty());

        let board = contours(&field(&["##..", "##..", "..##", "..##"]));
        assert_eq!(board.shapes.len(), 2);
    }

    #[test]
    fn a_diagonal_gap_keeps_two_shapes_apart() {
        let contours = contours(&field(&[".####", "#.###", "##.##", "###.#", "####."]));
        assert_eq!(contours.shapes.len(), 2);
        assert!(contours.shapes.iter().all(|shape| shape.holes.is_empty()));
    }

    #[test]
    fn nothing_and_everything() {
        assert!(contours(&field(&["...", "..."])).shapes.is_empty());
        let all = contours(&field(&["#"]));
        assert_eq!(all.shapes.len(), 1);
        assert_eq!(all.shapes[0].outline.len(), 4);
        assert_eq!(all.shapes[0].area(), 0.5);
    }

    #[test]
    fn a_value_of_exactly_nothing_does_not_put_two_points_on_each_other() {
        // The paper pixel in the middle is exactly at the level.
        let values =
            Raster::from_fn(3, 3, |x, y| if (x, y) == (1, 1) { 0.0 } else { 0.5 }).unwrap();
        let contours = contours(&Field::from_values(values));
        let hole = &contours.shapes[0].holes[0];
        assert_eq!(hole.len(), 4);
        for (index, &point) in hole.iter().enumerate() {
            let next = hole[(index + 1) % hole.len()];
            assert!(point.distance(next) > 1e-4);
        }
        assert!(signed_area(hole) < 0.0);
    }

    #[test]
    fn the_areas_add_up_to_the_ink() {
        // A picture of random-looking blocks: the area of the shapes is the
        // number of ink pixels, give or take half a pixel's worth for every
        // corner cut or filled in.
        let rows = [
            "..##....#...",
            ".####..###..",
            ".##.#...#...",
            "..###.......",
            "......####..",
            ".#....#..#..",
            "......####..",
        ];
        let field = field(&rows);
        let contours = contours(&field);
        let area: f64 = contours.shapes.iter().map(Shape::area).sum();
        assert!((area - field.ink_pixels() as f64).abs() < 6.0, "{area}");
        assert_eq!(contours.shapes.len(), 4);
    }
}
