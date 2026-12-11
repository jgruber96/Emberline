//! The reference rasterizer: draws vector artwork into a plane of coverage
//! values.
//!
//! It exists so that tests have an independent, obviously correct way to turn
//! paths into pixels: the fixtures are drawn with it, and a trace test can
//! draw its traced result with it and compare. It favours being simple and
//! exact over being fast, and it uses no arithmetic whose result varies by
//! platform.
//!
//! Pixel `(x, y)` covers the square from `(x, y)` to `(x + 1, y + 1)`; its
//! centre is at `(x + 0.5, y + 0.5)`.

use ember_core::error::{Error, Result};
use ember_core::job::Operation;
use ember_core::raster::{GrayImage, Raster};
use ember_core::vector::{Point, VectorArt};

/// A grid with one number per pixel: coverage from 0 to 1, or a tone.
pub type Plane = Raster<f64>;

/// Horizontal sample lines per pixel row when filling. A power of two, so a
/// fully covered pixel sums to exactly 1.
const SUBSCANLINES: u32 = 32;

/// How finely curves are flattened before drawing, in pixels.
const FLATTEN_TOLERANCE_PX: f64 = 0.01;

fn require_finite(points: impl IntoIterator<Item = Point>, what: &str) -> Result<()> {
    if points.into_iter().all(Point::is_finite) {
        Ok(())
    } else {
        Err(Error::invalid(
            what,
            "",
            "every coordinate must be a finite number",
        ))
    }
}

/// Which points a set of closed outlines fills, from how many times they
/// wind round the point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillRule {
    /// Every point they wind round at all, either way: Emberline's rule, and
    /// an SVG path's when nothing is said.
    NonZero,
    /// Every point they wind round an odd number of times: how xTool Studio
    /// fills a layer (`docs/xtool-facts.md`), and SVG's `evenodd`.
    EvenOdd,
}

impl FillRule {
    fn fills(self, winding: i32) -> bool {
        match self {
            FillRule::NonZero => winding != 0,
            FillRule::EvenOdd => winding % 2 != 0,
        }
    }
}

/// Fills closed polygons, given in pixel coordinates, with the non-zero
/// winding rule, and returns how much of each pixel is covered (0 to 1).
///
/// The polygons are taken together as one shape: one that runs the opposite
/// way inside another is a hole. Each polygon is closed from its last point
/// back to its first.
///
/// Coverage is exact along each row and sampled on 32 lines down each pixel.
pub fn fill_polygons(polygons: &[Vec<Point>], width: u32, height: u32) -> Result<Plane> {
    fill_polygons_by(FillRule::NonZero, polygons, width, height)
}

/// Fills closed polygons as [`fill_polygons`] does, by the rule given.
pub fn fill_polygons_by(
    rule: FillRule,
    polygons: &[Vec<Point>],
    width: u32,
    height: u32,
) -> Result<Plane> {
    require_finite(polygons.iter().flatten().copied(), "polygons")?;
    let mut plane = Plane::new(width, height, 0.0)?;

    // Every edge that is not horizontal, as (from, to).
    let mut edges: Vec<(Point, Point)> = Vec::new();
    for polygon in polygons {
        for (index, &from) in polygon.iter().enumerate() {
            let to = polygon[(index + 1) % polygon.len()];
            if from.y != to.y {
                edges.push((from, to));
            }
        }
    }

    let weight = 1.0 / f64::from(SUBSCANLINES);
    let mut crossings: Vec<(f64, i32)> = Vec::new();
    for y in 0..height {
        let row = plane.row_mut(y);
        for sub in 0..SUBSCANLINES {
            let sample_y = f64::from(y) + (f64::from(sub) + 0.5) * weight;
            crossings.clear();
            for &(from, to) in &edges {
                // Half-open, so a vertex lying on the line is counted once.
                if (from.y <= sample_y) != (to.y <= sample_y) {
                    let x = from.x + (sample_y - from.y) * (to.x - from.x) / (to.y - from.y);
                    crossings.push((x, if to.y > from.y { 1 } else { -1 }));
                }
            }
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0;
            let mut span_start = 0.0;
            for &(x, direction) in &crossings {
                if rule.fills(winding) {
                    add_span(row, span_start, x, weight);
                }
                winding += direction;
                span_start = x;
            }
        }
        // Thirty-two additions can overshoot 1 by a rounding error.
        for value in row.iter_mut() {
            *value = value.min(1.0);
        }
    }
    Ok(plane)
}

/// Adds `weight` times the length of the overlap of `x0..x1` with each pixel
/// of `row`.
fn add_span(row: &mut [f64], x0: f64, x1: f64, weight: f64) {
    let x0 = x0.max(0.0);
    let x1 = x1.min(row.len() as f64);
    if x1 <= x0 {
        return;
    }
    let first = x0.floor() as usize;
    let end = (x1.ceil() as usize).min(row.len());
    for (index, value) in row.iter_mut().enumerate().take(end).skip(first) {
        let left = x0.max(index as f64);
        let right = x1.min((index + 1) as f64);
        if right > left {
            *value += (right - left) * weight;
        }
    }
}

/// Draws polylines, given in pixel coordinates, with a round pen `pen_width`
/// pixels wide, and returns how much of each pixel is covered (0 to 1).
///
/// A polyline of a single point is a round dot. Where strokes overlap the
/// coverage is that of the stronger one, so crossings are not doubled.
///
/// Each pixel's coverage is the exact overlap of a pixel-wide window with the
/// stroke's width, measured along the line from the pixel's centre to the
/// nearest point of the stroke. That is exact for a straight stroke running
/// along the pixel grid and close elsewhere, and it keeps the ink of a stroke
/// thinner than a pixel right.
pub fn stroke_polylines(
    polylines: &[Vec<Point>],
    pen_width: f64,
    width: u32,
    height: u32,
) -> Result<Plane> {
    require_finite(polylines.iter().flatten().copied(), "polylines")?;
    if !(pen_width.is_finite() && pen_width > 0.0) {
        return Err(Error::invalid(
            "stroke",
            "pen_width",
            "must be greater than zero",
        ));
    }
    let mut plane = Plane::new(width, height, 0.0)?;
    let radius = pen_width / 2.0;
    let reach = radius + 1.0;

    for polyline in polylines {
        let Some(&first) = polyline.first() else {
            continue;
        };
        // A lone point is drawn as a segment of no length.
        let ends = polyline
            .iter()
            .skip(1)
            .copied()
            .chain((polyline.len() == 1).then_some(first));
        let starts = polyline.iter().copied();
        for (a, b) in starts.zip(ends) {
            let x_from = pixel_floor(a.x.min(b.x) - reach, width);
            let x_to = pixel_ceil(a.x.max(b.x) + reach, width);
            let y_from = pixel_floor(a.y.min(b.y) - reach, height);
            let y_to = pixel_ceil(a.y.max(b.y) + reach, height);
            let along = b - a;
            let length_squared = along.dot(along);
            for y in y_from..y_to {
                let row = plane.row_mut(y);
                for x in x_from..x_to {
                    let centre = Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
                    let t = if length_squared == 0.0 {
                        0.0
                    } else {
                        ((centre - a).dot(along) / length_squared).clamp(0.0, 1.0)
                    };
                    let distance = centre.distance(a + along * t);
                    // Overlap of the window distance-0.5..distance+0.5 with the
                    // stroke's extent -radius..radius. A window wholly inside
                    // is exactly 1, with no rounding from the subtraction.
                    let coverage = if distance + 0.5 <= radius {
                        1.0
                    } else {
                        (radius - (distance - 0.5).max(-radius)).clamp(0.0, 1.0)
                    };
                    let value = &mut row[x as usize];
                    *value = value.max(coverage);
                }
            }
        }
    }
    Ok(plane)
}

/// The first pixel index at or below `value`, kept within `0..=limit`.
fn pixel_floor(value: f64, limit: u32) -> u32 {
    value.floor().clamp(0.0, f64::from(limit)) as u32
}

/// One past the last pixel index touched by `value`, kept within `0..=limit`.
fn pixel_ceil(value: f64, limit: u32) -> u32 {
    value.ceil().clamp(0.0, f64::from(limit)) as u32
}

/// How [`rasterize`] turns millimetres into pixels and draws strokes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RasterizeOptions {
    /// Pixels per millimetre of the result.
    pub pixels_per_mm: f64,
    /// Pen width for [`Operation::Score`] layers, which have no width of
    /// their own, in millimetres.
    pub stroke_width_mm: f64,
}

/// Draws vector artwork into a plane of coverage: 1 where the laser would
/// mark the material, 0 where it would not, and in between along edges.
///
/// The plane has the artwork's page size at `pixels_per_mm`, rounded to whole
/// pixels. Filled layers are filled with the non-zero winding rule, each path
/// on its own; scored layers are drawn with a round pen.
/// Where shapes overlap the coverage is that of the stronger one.
pub fn rasterize(art: &VectorArt, options: RasterizeOptions) -> Result<Plane> {
    let scale = options.pixels_per_mm;
    if !(scale.is_finite() && scale > 0.0) {
        return Err(Error::invalid(
            "rasterize",
            "pixels_per_mm",
            "must be greater than zero",
        ));
    }
    art.validate()?;
    let (width, height) = page_pixels(art, scale)?;

    let mut plane = Plane::new(width, height, 0.0)?;
    let to_pixels = |point: Point| point * scale;
    for layer in &art.layers {
        for path in &layer.paths {
            let outlines: Vec<Vec<Point>> = path
                .contours
                .iter()
                .map(|contour| contour.map_points(to_pixels).flatten(FLATTEN_TOLERANCE_PX))
                .collect();
            let coverage = if layer.operation == Operation::FillEngrave {
                fill_polygons(&outlines, width, height)?
            } else {
                // A closed stroke returns to where it began.
                let strokes: Vec<Vec<Point>> = outlines
                    .into_iter()
                    .zip(&path.contours)
                    .map(|(mut points, contour)| {
                        if contour.closed {
                            points.push(points[0]);
                        }
                        points
                    })
                    .collect();
                stroke_polylines(&strokes, options.stroke_width_mm * scale, width, height)?
            };
            strongest(&mut plane, &coverage);
        }
    }
    Ok(plane)
}

/// The size in pixels of `art`'s page at `scale` pixels per millimetre.
fn page_pixels(art: &VectorArt, scale: f64) -> Result<(u32, u32)> {
    let dimension = |mm: f64| -> Result<u32> {
        let pixels = (mm * scale).round();
        if (1.0..=f64::from(u32::MAX)).contains(&pixels) {
            Ok(pixels as u32)
        } else {
            Err(Error::invalid(
                "rasterize",
                "size_mm",
                format!("{mm} mm does not fit the image"),
            ))
        }
    };
    Ok((
        dimension(art.size_mm.width.get())?,
        dimension(art.size_mm.height.get())?,
    ))
}

/// Fills one filled layer of `art`, all its paths together as one shape, by
/// `rule`: the way xTool Studio fills a layer when `rule` is
/// [`FillRule::EvenOdd`]. The plane has the page's size at `pixels_per_mm`,
/// as [`rasterize`] makes it.
pub fn fill_layer(
    art: &VectorArt,
    layer: usize,
    pixels_per_mm: f64,
    rule: FillRule,
) -> Result<Plane> {
    if !(pixels_per_mm.is_finite() && pixels_per_mm > 0.0) {
        return Err(Error::invalid(
            "rasterize",
            "pixels_per_mm",
            "must be greater than zero",
        ));
    }
    art.validate()?;
    let Some(found) = art.layers.get(layer) else {
        return Err(Error::invalid(
            "rasterize",
            "layer",
            "there is no such layer",
        ));
    };
    if found.operation != Operation::FillEngrave {
        return Err(Error::invalid(
            "rasterize",
            "layer",
            "is not a filled layer",
        ));
    }
    let (width, height) = page_pixels(art, pixels_per_mm)?;
    let outlines: Vec<Vec<Point>> = found
        .paths
        .iter()
        .flat_map(|path| &path.contours)
        .map(|contour| {
            contour
                .map_points(|point| point * pixels_per_mm)
                .flatten(FLATTEN_TOLERANCE_PX)
        })
        .collect();
    fill_polygons_by(rule, &outlines, width, height)
}

/// Raises each pixel of `plane` to the value in `other` where that is larger.
/// Both must be the same size.
pub fn strongest(plane: &mut Plane, other: &Plane) {
    assert_eq!(plane.size(), other.size(), "planes of different sizes");
    for (value, &candidate) in plane.as_mut_slice().iter_mut().zip(other.as_slice()) {
        *value = value.max(candidate);
    }
}

/// Paints `ink` over `tone` wherever `coverage` says so: each pixel of `tone`
/// moves towards `ink` by its coverage. Both planes must be the same size.
pub fn paint(tone: &mut Plane, coverage: &Plane, ink: f64) {
    assert_eq!(tone.size(), coverage.size(), "planes of different sizes");
    for (value, &cover) in tone.as_mut_slice().iter_mut().zip(coverage.as_slice()) {
        // In this form full coverage gives exactly `ink` and none leaves the
        // tone exactly as it was.
        *value = *value * (1.0 - cover) + ink * cover;
    }
}

/// Turns a plane of tones (0 black to 1 white) into an 8-bit grey image,
/// clamping and rounding to the nearest level.
pub fn to_gray(tone: &Plane) -> GrayImage {
    tone.map(|&value| quantize(value))
}

/// The 8-bit level nearest to `value` on a scale where 0 is 0 and 1 is 255.
pub fn quantize(value: f64) -> u8 {
    // A NaN passes through the clamp and the cast then makes it 0.
    (value.clamp(0.0, 1.0) * 255.0 + 0.5).floor() as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::geometry::Size;
    use ember_core::vector::{Contour, Path, VectorLayer};

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn total(plane: &Plane) -> f64 {
        plane.as_slice().iter().sum()
    }

    fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
        vec![pt(x0, y0), pt(x1, y0), pt(x1, y1), pt(x0, y1)]
    }

    #[test]
    fn a_square_on_the_pixel_grid_is_filled_exactly() {
        let plane = fill_polygons(&[square(2.0, 3.0, 6.0, 5.0)], 8, 8).unwrap();
        for y in 0..8 {
            for x in 0..8 {
                let inside = (2..6).contains(&x) && (3..5).contains(&y);
                assert_eq!(
                    plane[(x, y)],
                    if inside { 1.0 } else { 0.0 },
                    "pixel ({x}, {y})"
                );
            }
        }
    }

    #[test]
    fn partial_pixels_get_their_exact_share() {
        // Half a pixel in on the left and right, a quarter in at the top.
        let plane = fill_polygons(&[square(1.5, 1.25, 4.5, 3.0)], 6, 4).unwrap();
        assert_eq!(plane[(1, 2)], 0.5);
        assert_eq!(plane[(4, 2)], 0.5);
        assert_eq!(plane[(2, 1)], 0.75);
        assert_eq!(plane[(1, 1)], 0.375);
        assert_eq!(plane[(2, 2)], 1.0);
        assert!((total(&plane) - 3.0 * 1.75).abs() < 1e-12);
    }

    #[test]
    fn direction_does_not_matter_for_a_single_shape() {
        let forwards = square(1.2, 1.7, 6.4, 5.1);
        let mut backwards = forwards.clone();
        backwards.reverse();
        assert_eq!(
            fill_polygons(&[forwards], 8, 8).unwrap(),
            fill_polygons(&[backwards], 8, 8).unwrap()
        );
    }

    #[test]
    fn a_contour_running_the_other_way_is_a_hole() {
        let outer = square(1.0, 1.0, 9.0, 9.0);
        let mut hole = square(3.0, 3.0, 7.0, 7.0);
        hole.reverse();
        let plane = fill_polygons(&[outer.clone(), hole.clone()], 10, 10).unwrap();
        assert_eq!(plane[(5, 5)], 0.0);
        assert_eq!(plane[(2, 2)], 1.0);
        assert!((total(&plane) - (64.0 - 16.0)).abs() < 1e-12);

        // Running the same way, the inner square is just more of the shape.
        hole.reverse();
        let solid = fill_polygons(&[outer, hole], 10, 10).unwrap();
        assert_eq!(solid[(5, 5)], 1.0);
        assert!((total(&solid) - 64.0).abs() < 1e-12);
    }

    #[test]
    fn overlapping_shapes_are_not_counted_twice() {
        let plane = fill_polygons(
            &[square(1.0, 1.0, 6.0, 6.0), square(4.0, 4.0, 9.0, 9.0)],
            10,
            10,
        )
        .unwrap();
        assert_eq!(plane[(5, 5)], 1.0);
        assert!((total(&plane) - (25.0 + 25.0 - 4.0)).abs() < 1e-12);
    }

    #[test]
    fn by_the_even_odd_rule_an_overlap_is_a_hole() {
        let overlapping = [square(1.0, 1.0, 6.0, 6.0), square(4.0, 4.0, 9.0, 9.0)];
        let plane = fill_polygons_by(FillRule::EvenOdd, &overlapping, 10, 10).unwrap();
        assert_eq!(plane[(4, 4)], 0.0);
        assert_eq!(plane[(2, 2)], 1.0);
        assert!((total(&plane) - (25.0 + 25.0 - 2.0 * 4.0)).abs() < 1e-12);
        // A hole that runs the other way is a hole by either rule.
        let outer = square(1.0, 1.0, 9.0, 9.0);
        let mut hole = square(3.0, 3.0, 7.0, 7.0);
        hole.reverse();
        let shape = [outer, hole];
        assert_eq!(
            fill_polygons_by(FillRule::EvenOdd, &shape, 10, 10).unwrap(),
            fill_polygons(&shape, 10, 10).unwrap()
        );
    }

    #[test]
    fn a_layer_is_filled_as_one_shape() {
        let art = VectorArt {
            size_mm: Size::new(10.0, 10.0),
            layers: vec![
                VectorLayer {
                    name: "Fill".to_owned(),
                    operation: Operation::FillEngrave,
                    paths: vec![
                        Path::from(Contour::polygon(&square(1.0, 1.0, 6.0, 6.0)).unwrap()),
                        Path::from(Contour::polygon(&square(4.0, 4.0, 9.0, 9.0)).unwrap()),
                    ],
                },
                VectorLayer {
                    name: "Score".to_owned(),
                    operation: Operation::Score,
                    paths: Vec::new(),
                },
            ],
        };
        let non_zero = fill_layer(&art, 0, 2.0, FillRule::NonZero).unwrap();
        let even_odd = fill_layer(&art, 0, 2.0, FillRule::EvenOdd).unwrap();
        assert_eq!(non_zero.size(), even_odd.size());
        assert!((total(&non_zero) - 4.0 * 46.0).abs() < 1e-9);
        assert!((total(&even_odd) - 4.0 * 42.0).abs() < 1e-9);
        assert!(fill_layer(&art, 1, 2.0, FillRule::NonZero).is_err());
        assert!(fill_layer(&art, 2, 2.0, FillRule::NonZero).is_err());
        assert!(fill_layer(&art, 0, 0.0, FillRule::NonZero).is_err());
    }

    #[test]
    fn the_area_of_a_slanted_shape_is_close() {
        // A triangle with no edge on the grid: area 0.5 * 40 * 30.
        let triangle = vec![pt(5.3, 4.1), pt(45.3, 9.1), pt(12.3, 36.6)];
        let plane = fill_polygons(std::slice::from_ref(&triangle), 50, 40).unwrap();
        let exact = Contour::polygon(&triangle).unwrap().signed_area().abs();
        assert!(
            (total(&plane) - exact).abs() < exact * 2e-3,
            "{} vs {exact}",
            total(&plane)
        );
        assert!(
            plane
                .as_slice()
                .iter()
                .all(|value| (0.0..=1.0).contains(value))
        );
    }

    #[test]
    fn shapes_are_clipped_to_the_image() {
        let plane = fill_polygons(&[square(-5.0, -5.0, 2.5, 100.0)], 4, 4).unwrap();
        assert_eq!(plane[(0, 0)], 1.0);
        assert_eq!(plane[(2, 3)], 0.5);
        assert_eq!(plane[(3, 0)], 0.0);
        assert!((total(&plane) - 10.0).abs() < 1e-12);
    }

    #[test]
    fn empty_and_degenerate_polygons_draw_nothing() {
        let nothing: Vec<Vec<Point>> = vec![
            Vec::new(),
            vec![pt(1.0, 1.0)],
            vec![pt(1.0, 1.0), pt(3.0, 3.0)],
        ];
        assert_eq!(total(&fill_polygons(&nothing, 4, 4).unwrap()), 0.0);
        assert_eq!(total(&fill_polygons(&[], 4, 4).unwrap()), 0.0);
    }

    #[test]
    fn non_finite_coordinates_are_refused() {
        assert!(
            fill_polygons(&[vec![pt(f64::NAN, 0.0), pt(1.0, 1.0), pt(0.0, 1.0)]], 4, 4).is_err()
        );
        assert!(stroke_polylines(&[vec![pt(0.0, f64::INFINITY)]], 1.0, 4, 4).is_err());
        assert!(stroke_polylines(&[vec![pt(0.0, 0.0)]], 0.0, 4, 4).is_err());
        assert!(stroke_polylines(&[vec![pt(0.0, 0.0)]], f64::NAN, 4, 4).is_err());
    }

    #[test]
    fn a_stroke_along_the_grid_has_its_exact_width() {
        // A horizontal stroke 3 pixels wide centred on y = 10.5.
        let plane = stroke_polylines(&[vec![pt(4.0, 10.5), pt(36.0, 10.5)]], 3.0, 40, 20).unwrap();
        // Well inside the stroke's length, a column holds exactly its width.
        let column: f64 = (0..20).map(|y| plane[(20, y)]).sum();
        assert!((column - 3.0).abs() < 1e-12, "{column}");
        assert_eq!(plane[(20, 10)], 1.0);
        assert_eq!(plane[(20, 9)], 1.0);
        assert_eq!(plane[(20, 8)], 0.0);

        // Centred between two rows, the width is shared between them.
        let plane = stroke_polylines(&[vec![pt(4.0, 10.0), pt(36.0, 10.0)]], 1.0, 40, 20).unwrap();
        assert_eq!(plane[(20, 9)], 0.5);
        assert_eq!(plane[(20, 10)], 0.5);
    }

    #[test]
    fn a_stroke_thinner_than_a_pixel_keeps_its_ink() {
        for pen in [0.25, 0.5, 0.8] {
            let plane =
                stroke_polylines(&[vec![pt(4.0, 10.5), pt(36.0, 10.5)]], pen, 40, 20).unwrap();
            let column: f64 = (0..20).map(|y| plane[(20, y)]).sum();
            assert!((column - pen).abs() < 1e-12, "pen {pen}: {column}");
        }
    }

    #[test]
    fn a_lone_point_is_a_round_dot() {
        let plane = stroke_polylines(&[vec![pt(10.0, 10.0)]], 8.0, 20, 20).unwrap();
        let area = std::f64::consts::PI * 16.0;
        assert!(
            (total(&plane) - area).abs() < area * 0.02,
            "{} vs {area}",
            total(&plane)
        );
        assert_eq!(plane[(10, 10)], 1.0);
        assert_eq!(plane[(0, 0)], 0.0);
    }

    #[test]
    fn crossing_strokes_are_not_doubled() {
        let cross = vec![
            vec![pt(2.0, 10.0), pt(18.0, 10.0)],
            vec![pt(10.0, 2.0), pt(10.0, 18.0)],
        ];
        let plane = stroke_polylines(&cross, 2.0, 20, 20).unwrap();
        assert!(
            plane
                .as_slice()
                .iter()
                .all(|value| (0.0..=1.0).contains(value))
        );
        assert_eq!(plane[(10, 10)], 1.0);
    }

    #[test]
    fn strokes_are_clipped_to_the_image() {
        let plane = stroke_polylines(&[vec![pt(-50.0, 2.0), pt(50.0, 2.0)]], 2.0, 8, 4).unwrap();
        assert_eq!(plane.row(1), &[1.0; 8]);
        assert_eq!(plane.row(3), &[0.0; 8]);
    }

    fn art(operation: Operation, contours: Vec<Contour>) -> VectorArt {
        VectorArt {
            size_mm: Size::new(4.0, 3.0),
            layers: vec![VectorLayer {
                name: "Layer".to_owned(),
                operation,
                paths: vec![Path::new(contours)],
            }],
        }
    }

    const OPTIONS: RasterizeOptions = RasterizeOptions {
        pixels_per_mm: 10.0,
        stroke_width_mm: 0.2,
    };

    #[test]
    fn rasterize_scales_millimetres_to_pixels() {
        let rectangle =
            Contour::polygon(&[pt(1.0, 1.0), pt(3.0, 1.0), pt(3.0, 2.0), pt(1.0, 2.0)]).unwrap();
        let plane = rasterize(&art(Operation::FillEngrave, vec![rectangle]), OPTIONS).unwrap();
        assert_eq!((plane.width(), plane.height()), (40, 30));
        assert_eq!(plane[(15, 15)], 1.0);
        assert_eq!(plane[(5, 5)], 0.0);
        assert!((total(&plane) - 200.0).abs() < 1e-9);
    }

    #[test]
    fn rasterize_draws_scored_layers_with_the_pen() {
        let line = Contour::new(pt(0.5, 1.5)).line_to(pt(3.5, 1.5));
        let plane = rasterize(&art(Operation::Score, vec![line]), OPTIONS).unwrap();
        // 0.2 mm at 10 px/mm is a 2-pixel pen.
        let column: f64 = (0..30).map(|y| plane[(20, y)]).sum();
        assert!((column - 2.0).abs() < 1e-12);

        // A closed scored contour is stroked all the way round.
        let triangle = Contour::polygon(&[pt(0.5, 0.5), pt(3.5, 0.5), pt(0.5, 2.5)]).unwrap();
        let plane = rasterize(&art(Operation::Score, vec![triangle]), OPTIONS).unwrap();
        assert_eq!(plane[(5, 15)], 1.0, "the closing edge is drawn");
        assert_eq!(plane[(12, 10)], 0.0, "the inside is not filled");
    }

    #[test]
    fn rasterize_follows_curves() {
        let kappa = 0.552_284_749_830_793_4;
        let (cx, cy, r) = (2.0, 1.5, 1.0);
        let k = kappa * r;
        let circle = Contour::new(pt(cx + r, cy))
            .cubic_to(pt(cx + r, cy + k), pt(cx + k, cy + r), pt(cx, cy + r))
            .cubic_to(pt(cx - k, cy + r), pt(cx - r, cy + k), pt(cx - r, cy))
            .cubic_to(pt(cx - r, cy - k), pt(cx - k, cy - r), pt(cx, cy - r))
            .cubic_to(pt(cx + k, cy - r), pt(cx + r, cy - k), pt(cx + r, cy))
            .close();
        let exact = circle.signed_area() * 100.0;
        let plane = rasterize(&art(Operation::FillEngrave, vec![circle]), OPTIONS).unwrap();
        assert!(
            (total(&plane) - exact).abs() < exact * 2e-3,
            "{} vs {exact}",
            total(&plane)
        );
    }

    #[test]
    fn rasterize_refuses_bad_input() {
        let rectangle =
            Contour::polygon(&[pt(1.0, 1.0), pt(3.0, 1.0), pt(3.0, 2.0), pt(1.0, 2.0)]).unwrap();
        let good = art(Operation::FillEngrave, vec![rectangle]);
        let zero_scale = RasterizeOptions {
            pixels_per_mm: 0.0,
            ..OPTIONS
        };
        assert!(rasterize(&good, zero_scale).is_err());
        let tiny_scale = RasterizeOptions {
            pixels_per_mm: 0.01,
            ..OPTIONS
        };
        assert!(rasterize(&good, tiny_scale).is_err());
        let mut open = good.clone();
        open.layers[0].paths[0].contours[0].closed = false;
        assert!(rasterize(&open, OPTIONS).is_err());
    }

    #[test]
    fn painting_and_quantizing() {
        let mut tone = Plane::new(2, 1, 1.0).unwrap();
        let coverage = Plane::from_vec(2, 1, vec![1.0, 0.5]).unwrap();
        paint(&mut tone, &coverage, 0.2);
        assert_eq!(tone.as_slice(), &[0.2, 0.6]);
        assert_eq!(to_gray(&tone).as_slice(), &[51, 153]);

        assert_eq!(quantize(0.0), 0);
        assert_eq!(quantize(1.0), 255);
        assert_eq!(quantize(0.5), 128);
        assert_eq!(quantize(-3.0), 0);
        assert_eq!(quantize(7.0), 255);
        assert_eq!(quantize(f64::NAN), 0);

        let mut plane = Plane::from_vec(2, 1, vec![0.2, 0.9]).unwrap();
        strongest(&mut plane, &Plane::from_vec(2, 1, vec![0.5, 0.1]).unwrap());
        assert_eq!(plane.as_slice(), &[0.5, 0.9]);
    }
}
