//! Previewing vector artwork: filled layers and scored ones.
//!
//! A filled layer is engraved the way a raster is, line by line at an
//! interval set in the control software, with the beam on while its centre
//! is inside a shape. So it is previewed through the same model
//! ([`super::model`]): the shapes are cut into scan lines at the interval,
//! each line holding exactly how much of each cell lies inside a shape, and
//! the lines are exposed as a raster's rows are.
//!
//! A scored layer is followed once by the beam. It marks what the spot
//! sweeps over along the path.

use ember_core::error::{Error, Result};
use ember_core::geometry::PixelSize;
use ember_core::job::Operation;
use ember_core::units::LineInterval;
use ember_core::vector::{Contour, Point, VectorArt, VectorLayer};

use super::expose::Levels;
use super::{Appearance, Preview, Spot, View, marks_of};

/// How closely a curve is followed when it is cut into straight pieces, in
/// millimetres: a sixteenth of the blue laser's spot.
const FLATTEN_MM: f64 = 0.005;

/// What a preview of vector artwork is drawn with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArtOptions<'a> {
    /// The laser's spot.
    pub spot: Spot,
    /// The material's two colours.
    pub appearance: Appearance,
    /// The line interval at which filled layers are engraved. An SVG does
    /// not say; it is set for each layer in the control software, and the
    /// job holds it.
    pub fill_interval: LineInterval,
    /// How strongly each layer marks, by its name, from 0 to 1. A layer
    /// that is not named marks fully. The layers of a multi-tone trace are
    /// each meant for a different power, and so for a different strength.
    pub strengths: &'a [(&'a str, f64)],
}

/// Previews vector artwork: the picture its filled and scored layers are
/// predicted to leave on the material, over the part of the page that
/// `view` shows.
///
/// Where layers overlap, each marks what the others left unmarked.
pub fn render_art(art: &VectorArt, options: &ArtOptions<'_>, view: &View) -> Result<Preview> {
    art.validate()?;
    let mut problems = ember_core::error::Problems::new();
    for (index, (name, strength)) in options.strengths.iter().enumerate() {
        problems.require(
            strength.is_finite() && (0.0..=1.0).contains(strength),
            &format!("strengths[{index}]"),
            format!("the strength of {name:?} must be between 0 and 1"),
        );
    }
    problems.finish("preview")?;

    let pixels = view.size.pixel_count() as usize;
    let mut unmarked = vec![1.0; pixels];
    for layer in &art.layers {
        let strength = options
            .strengths
            .iter()
            .find(|(name, _)| *name == layer.name)
            .map_or(1.0, |(_, strength)| *strength);
        if strength == 0.0 || layer.paths.is_empty() {
            continue;
        }
        let marks = match layer.operation {
            Operation::FillEngrave => {
                let scan = Scan::new(art, layer, options.fill_interval)?;
                marks_of(
                    &scan,
                    options.fill_interval.mm(),
                    options.spot,
                    view,
                    None,
                    None,
                )?
            }
            Operation::Score => scored(layer, options.spot, view),
            // `validate` has refused anything else.
            other => {
                return Err(Error::invalid(
                    "vector artwork",
                    "operation",
                    format!("{other} is not a vector operation"),
                ));
            }
        };
        for (left, mark) in unmarked.iter_mut().zip(marks) {
            *left *= 1.0 - strength * mark.clamp(0.0, 1.0);
        }
    }
    let marks: Vec<f64> = unmarked.into_iter().map(|left| 1.0 - left).collect();
    Preview::from_marks(&marks, *view, options.appearance)
}

/// One straight edge of a shape, running down the page.
struct Edge {
    top: Point,
    bottom: Point,
    /// 1 if the edge ran down the page as drawn, -1 if up.
    winding: i32,
    /// Which path of the layer it belongs to.
    path: u32,
}

/// A filled layer cut into scan lines: a grid of levels at the fill
/// interval, each the share of its cell's width that lies inside a shape at
/// the height of the row's centre.
struct Scan {
    size: PixelSize,
    pitch: f64,
    edges: Vec<Edge>,
    /// For each row, the edges that cross the height of its centre.
    crossing: Vec<Vec<u32>>,
}

impl Scan {
    fn new(art: &VectorArt, layer: &VectorLayer, interval: LineInterval) -> Result<Self> {
        let pitch = interval.mm();
        let cells = |length: f64| -> Result<u32> {
            let count = (length / pitch - 1e-9).ceil().max(1.0);
            if count <= f64::from(u32::MAX) {
                Ok(count as u32)
            } else {
                Err(Error::invalid(
                    "preview",
                    "fill_interval",
                    "the page is too many lines at this interval",
                ))
            }
        };
        let size = PixelSize::new(
            cells(art.size_mm.width.get())?,
            cells(art.size_mm.height.get())?,
        );
        let mut edges = Vec::new();
        for (path, shape) in layer.paths.iter().enumerate() {
            for contour in &shape.contours {
                let points = contour.flatten(FLATTEN_MM);
                for (index, &from) in points.iter().enumerate() {
                    let to = points[(index + 1) % points.len()];
                    if from.y == to.y {
                        continue;
                    }
                    let down = to.y > from.y;
                    edges.push(Edge {
                        top: if down { from } else { to },
                        bottom: if down { to } else { from },
                        winding: if down { 1 } else { -1 },
                        path: path as u32,
                    });
                }
            }
        }
        let mut crossing = vec![Vec::new(); size.height as usize];
        for (index, edge) in edges.iter().enumerate() {
            // The rows whose centre lies from the edge's top up to, but not
            // at, its bottom, so that a corner on a centre counts once.
            let first = (edge.top.y / pitch - 0.5).ceil().max(0.0);
            let end = (edge.bottom.y / pitch - 0.5)
                .ceil()
                .min(f64::from(size.height));
            let mut row = first as usize;
            while (row as f64) < end {
                crossing[row].push(index as u32);
                row += 1;
            }
        }
        Ok(Self {
            size,
            pitch,
            edges,
            crossing,
        })
    }
}

impl Levels for Scan {
    fn size(&self) -> PixelSize {
        self.size
    }

    fn bits(&self, _y: u32) -> Option<&[bool]> {
        None
    }

    fn fill(&self, y: u32, out: &mut [f64]) {
        out.fill(0.0);
        let height = (f64::from(y) + 0.5) * self.pitch;
        // Where each edge crosses this height, in cells, left to right.
        let mut crossings: Vec<(f64, i32, u32)> = self.crossing[y as usize]
            .iter()
            .map(|&index| {
                let edge = &self.edges[index as usize];
                let along = (height - edge.top.y) / (edge.bottom.y - edge.top.y);
                let x = edge.top.x + along * (edge.bottom.x - edge.top.x);
                (x / self.pitch, edge.winding, edge.path)
            })
            .collect();
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Inside the layer wherever any of its paths winds round the
        // point: the non-zero rule, path by path.
        let mut winding: Vec<(u32, i32)> = Vec::new();
        let mut inside = 0usize;
        let mut entered = 0.0;
        for (x, direction, path) in crossings {
            let place = match winding.iter().position(|(known, _)| *known == path) {
                Some(place) => place,
                None => {
                    winding.push((path, 0));
                    winding.len() - 1
                }
            };
            let before = winding[place].1;
            let after = before + direction;
            winding[place].1 = after;
            if before == 0 && after != 0 {
                if inside == 0 {
                    entered = x;
                }
                inside += 1;
            } else if before != 0 && after == 0 {
                inside -= 1;
                if inside == 0 {
                    cover(out, entered, x);
                }
            }
        }
        for level in out.iter_mut() {
            // Additions can overshoot a whole cell by a rounding error.
            *level = level.min(1.0);
        }
    }
}

/// Adds to each cell of `row` the length of it that lies between `from` and
/// `to`, in cells.
fn cover(row: &mut [f64], from: f64, to: f64) {
    let from = from.max(0.0);
    let to = to.min(row.len() as f64);
    if to <= from {
        return;
    }
    let first = from.floor() as usize;
    for (index, level) in row.iter_mut().enumerate().skip(first) {
        let low = from.max(index as f64);
        let high = to.min(index as f64 + 1.0);
        if high <= low {
            break;
        }
        *level += high - low;
    }
}

/// The mean mark over each pixel of `view` left by a scored layer: 1 where
/// the spot passes as it follows the paths, 0 elsewhere.
fn scored(layer: &VectorLayer, spot: Spot, view: &View) -> Vec<f64> {
    let (width, height) = (view.size.width as usize, view.size.height as usize);
    let mut plane = vec![0.0; width * height];
    // Into pixels of the picture.
    let scale = 1.0 / view.mm_per_px;
    let place = |point: Point| (point - view.origin) * scale;
    let half = Point::new(spot.width() / 2.0 * scale, spot.height() / 2.0 * scale);
    for contour in layer.paths.iter().flat_map(|path| &path.contours) {
        let points = polyline(contour);
        for pair in points.windows(2) {
            let swept = swept(place(pair[0]), place(pair[1]), half);
            paint(&swept, &mut plane, width, height);
        }
        if let [only] = points.as_slice() {
            let swept = swept(place(*only), place(*only), half);
            paint(&swept, &mut plane, width, height);
        }
    }
    plane
}

/// A contour as the points the beam visits, the first repeated at the end
/// if the contour is closed.
fn polyline(contour: &Contour) -> Vec<Point> {
    let mut points = contour.flatten(FLATTEN_MM);
    if contour.closed && points.len() > 1 {
        points.push(points[0]);
    }
    points
}

/// What a rectangle of half-size `half` sweeps over as its centre moves in
/// a straight line from `from` to `to`: the convex hull of the rectangle at
/// both ends, clockwise as drawn.
fn swept(from: Point, to: Point, half: Point) -> Vec<Point> {
    let mut corners = Vec::with_capacity(8);
    for centre in [from, to] {
        for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            corners.push(Point::new(centre.x + dx * half.x, centre.y + dy * half.y));
        }
    }
    hull(corners)
}

/// The convex hull of `points`, by Andrew's monotone chain (A. M. Andrew,
/// "Another efficient algorithm for convex hulls in two dimensions", 1979):
/// sort by x, then build the lower and the upper chain, dropping every point
/// that would make a turn the wrong way.
fn hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let turn = |a: Point, b: Point, c: Point| (b - a).cross(c - b);
    let mut chain: Vec<Point> = Vec::with_capacity(points.len() + 1);
    for pass in 0..2 {
        let start = chain.len();
        let ordered: Box<dyn Iterator<Item = &Point>> = if pass == 0 {
            Box::new(points.iter())
        } else {
            Box::new(points.iter().rev())
        };
        for &point in ordered {
            while chain.len() >= start + 2
                && turn(chain[chain.len() - 2], chain[chain.len() - 1], point) <= 0.0
            {
                chain.pop();
            }
            chain.push(point);
        }
        // The last point of each chain is the first of the other.
        chain.pop();
    }
    chain
}

/// Raises each pixel of `plane` to the share of it that the convex polygon
/// `shape` covers, where that is more than it holds. `shape` is in pixels.
fn paint(shape: &[Point], plane: &mut [f64], width: usize, height: usize) {
    if shape.len() < 3 {
        return;
    }
    let top = shape.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let bottom = shape.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    if !(top.is_finite() && bottom.is_finite()) {
        return;
    }
    let first = top.floor().max(0.0) as usize;
    let end = (bottom.ceil().max(0.0) as usize).min(height);
    for row in first..end {
        // The part of the shape within this row of pixels.
        let strip = clip(shape, |p| p.y - row as f64, |p| row as f64 + 1.0 - p.y);
        if strip.len() < 3 {
            continue;
        }
        let left = strip.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let right = strip.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
        let from = left.floor().max(0.0) as usize;
        let to = (right.ceil().max(0.0) as usize).min(width);
        for column in from..to {
            let cell = clip(
                &strip,
                |p| p.x - column as f64,
                |p| column as f64 + 1.0 - p.x,
            );
            let pixel = &mut plane[row * width + column];
            *pixel = pixel.max(area(&cell).min(1.0));
        }
    }
}

/// The part of the convex polygon `shape` where both `first` and `second`
/// are not negative: Sutherland and Hodgman's clipping ("Reentrant polygon
/// clipping", 1974), against two half-planes one after the other.
fn clip(
    shape: &[Point],
    first: impl Fn(Point) -> f64,
    second: impl Fn(Point) -> f64,
) -> Vec<Point> {
    fn against(shape: &[Point], side: impl Fn(Point) -> f64) -> Vec<Point> {
        let mut kept = Vec::with_capacity(shape.len() + 2);
        for (index, &from) in shape.iter().enumerate() {
            let to = shape[(index + 1) % shape.len()];
            let (at_from, at_to) = (side(from), side(to));
            if at_from >= 0.0 {
                kept.push(from);
            }
            if (at_from >= 0.0) != (at_to >= 0.0) {
                kept.push(from.lerp(to, at_from / (at_from - at_to)));
            }
        }
        kept
    }
    against(&against(shape, first), second)
}

/// The area of a polygon, whichever way it runs.
fn area(shape: &[Point]) -> f64 {
    let mut twice = 0.0;
    for (index, &from) in shape.iter().enumerate() {
        twice += from.cross(shape[(index + 1) % shape.len()]);
    }
    twice.abs() / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::geometry::Size;
    use ember_core::vector::Path;

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Contour {
        Contour::polygon(&[
            pt(x, y),
            pt(x + width, y),
            pt(x + width, y + height),
            pt(x, y + height),
        ])
        .unwrap()
    }

    fn filled(size: Size, paths: Vec<Path>) -> VectorArt {
        VectorArt {
            size_mm: size,
            layers: vec![VectorLayer {
                name: "Fill".to_owned(),
                operation: Operation::FillEngrave,
                paths,
            }],
        }
    }

    fn row_of(scan: &Scan, y: u32) -> Vec<f64> {
        let mut row = vec![0.0; scan.size.width as usize];
        scan.fill(y, &mut row);
        row
    }

    #[test]
    fn a_scan_line_holds_how_much_of_each_cell_is_inside() {
        // A rectangle from 0.25 to 1.5 mm across, 1 to 3 mm down, at lines
        // 1 mm apart.
        let art = filled(
            Size::new(4.0, 4.0),
            vec![Path::from(rectangle(0.25, 1.0, 1.25, 2.0))],
        );
        let scan = Scan::new(&art, &art.layers[0], LineInterval::offered(10).unwrap()).unwrap();
        assert_eq!(scan.size, PixelSize::new(4, 4));
        // Rows are sampled at their centres: 0.5 misses, 1.5 and 2.5 hit,
        // 3.5 misses.
        assert_eq!(row_of(&scan, 0), [0.0; 4]);
        assert_eq!(row_of(&scan, 1), [0.75, 0.5, 0.0, 0.0]);
        assert_eq!(row_of(&scan, 2), [0.75, 0.5, 0.0, 0.0]);
        assert_eq!(row_of(&scan, 3), [0.0; 4]);
    }

    #[test]
    fn a_hole_runs_the_other_way_and_is_left_out() {
        let outer = rectangle(0.0, 0.0, 4.0, 3.0);
        let hole = rectangle(1.0, 1.0, 2.0, 1.0).reversed();
        let art = filled(Size::new(4.0, 3.0), vec![Path::new(vec![outer, hole])]);
        let scan = Scan::new(&art, &art.layers[0], LineInterval::offered(10).unwrap()).unwrap();
        assert_eq!(row_of(&scan, 0), [1.0; 4]);
        assert_eq!(row_of(&scan, 1), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(row_of(&scan, 2), [1.0; 4]);
    }

    #[test]
    fn shapes_that_overlap_are_filled_once() {
        // Two paths lying over each other, and one path drawn twice over
        // itself the same way round: all one filled area.
        let art = filled(
            Size::new(4.0, 2.0),
            vec![
                Path::from(rectangle(0.0, 0.0, 2.5, 2.0)),
                Path::from(rectangle(1.5, 0.0, 2.5, 2.0)),
                Path::new(vec![
                    rectangle(0.0, 0.0, 1.0, 2.0),
                    rectangle(0.5, 0.0, 1.0, 2.0),
                ]),
            ],
        );
        let scan = Scan::new(&art, &art.layers[0], LineInterval::offered(10).unwrap()).unwrap();
        assert_eq!(row_of(&scan, 0), [1.0; 4]);
        assert_eq!(row_of(&scan, 1), [1.0; 4]);
    }

    #[test]
    fn a_slanted_edge_is_cut_where_it_crosses_the_line() {
        // A right triangle: at the height of each row's centre its width
        // is what the slant gives.
        let triangle = Contour::polygon(&[pt(0.0, 0.0), pt(4.0, 4.0), pt(0.0, 4.0)]).unwrap();
        let art = filled(Size::new(4.0, 4.0), vec![Path::from(triangle)]);
        let scan = Scan::new(&art, &art.layers[0], LineInterval::offered(10).unwrap()).unwrap();
        assert_eq!(row_of(&scan, 0), [0.5, 0.0, 0.0, 0.0]);
        assert_eq!(row_of(&scan, 1), [1.0, 0.5, 0.0, 0.0]);
        assert_eq!(row_of(&scan, 3), [1.0, 1.0, 1.0, 0.5]);
    }

    #[test]
    fn the_hull_of_a_sweep_is_the_six_corners_that_stick_out() {
        // A unit square moved to the right and down: two corners of each
        // end are inside the sweep.
        let shape = swept(pt(1.0, 1.0), pt(4.0, 3.0), pt(0.5, 0.5));
        assert_eq!(shape.len(), 6);
        assert!((area(&shape) - (1.0 + 3.0 + 2.0)).abs() < 1e-12);
        // Not moved at all: the square itself.
        let still = swept(pt(1.0, 1.0), pt(1.0, 1.0), pt(0.5, 0.25));
        assert_eq!(still.len(), 4);
        assert!((area(&still) - 0.5).abs() < 1e-12);
        // Straight across: a longer rectangle.
        let across = swept(pt(0.0, 0.0), pt(5.0, 0.0), pt(0.5, 0.5));
        assert_eq!(across.len(), 4);
        assert!((area(&across) - 6.0).abs() < 1e-12);
    }

    #[test]
    fn painting_gives_each_pixel_the_share_that_is_covered() {
        let mut plane = vec![0.0; 4 * 3];
        // From 0.5 to 2.5 across and 0.25 to 1.25 down.
        let shape = [pt(0.5, 0.25), pt(2.5, 0.25), pt(2.5, 1.25), pt(0.5, 1.25)];
        paint(&shape, &mut plane, 4, 3);
        let expected = [
            0.375, 0.75, 0.375, 0.0, //
            0.125, 0.25, 0.125, 0.0, //
            0.0, 0.0, 0.0, 0.0,
        ];
        for (value, expected) in plane.iter().zip(expected) {
            assert!((value - expected).abs() < 1e-12, "{plane:?}");
        }
        // The total is the area of the shape.
        assert!((plane.iter().sum::<f64>() - 2.0).abs() < 1e-12);
        // Painting again changes nothing: the stronger of the two is kept.
        let before = plane.clone();
        paint(&shape, &mut plane, 4, 3);
        assert_eq!(plane, before);
        // A shape off the picture paints nothing and does not panic.
        let far = [pt(-9.0, -9.0), pt(-8.0, -9.0), pt(-8.0, -8.0)];
        paint(&far, &mut plane, 4, 3);
        let wide = [pt(-50.0, 1.0), pt(50.0, 1.0), pt(50.0, 2.0), pt(-50.0, 2.0)];
        paint(&wide, &mut plane, 4, 3);
        assert_eq!(&plane[4..8], &[1.0; 4]);
        assert_eq!(plane, {
            let mut expected = before;
            expected[4..8].fill(1.0);
            expected
        });
    }
}
