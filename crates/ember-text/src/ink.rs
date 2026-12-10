//! Whether the ink of two glyphs touches.
//!
//! This answers one question for the layouts: is this text in a joined-up
//! script, whose letters run into one another? Text on an arc is curved
//! differently if it is ([`crate::arc`]). The answer is taken from the
//! outlines themselves, since a font does not say.
//!
//! The outlines are flattened to polygons and compared: two shapes touch if
//! an edge of one crosses an edge of the other, or if one lies inside the
//! other. It is a judgement about letterforms, not a measurement, and is
//! made in ordinary floating point.

use ember_core::vector::{Bounds, Contour, Point};

use crate::shape::{Line, Outlines};

/// A glyph's ink as polygons, where it stands in its line.
struct Shape {
    polygons: Vec<Vec<Point>>,
    bounds: Bounds,
}

impl Shape {
    /// The contours, moved by `at` and flattened to within `tolerance`.
    fn new(contours: &[Contour], at: Point, tolerance: f64) -> Option<Shape> {
        let polygons: Vec<Vec<Point>> = contours
            .iter()
            .map(|contour| {
                contour
                    .flatten(tolerance)
                    .into_iter()
                    .map(|point| point + at)
                    .collect::<Vec<Point>>()
            })
            .filter(|polygon| polygon.len() >= 3)
            .collect();
        let mut points = polygons.iter().flatten().copied();
        let mut bounds = Bounds::at(points.next()?);
        for point in points {
            bounds.include(point);
        }
        Some(Shape { polygons, bounds })
    }

    /// The edges of every polygon, each closed back to its start.
    fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.polygons.iter().flat_map(|polygon| {
            polygon
                .iter()
                .zip(polygon.iter().cycle().skip(1))
                .map(|(&from, &to)| (from, to))
        })
    }

    /// Whether `point` is inside the shape, by the non-zero rule.
    fn contains(&self, point: Point) -> bool {
        let mut winding = 0;
        for (from, to) in self.edges() {
            // Edges that cross the horizontal line through the point, each
            // counted at its lower end and not at its upper.
            if (from.y <= point.y) == (to.y <= point.y) {
                continue;
            }
            let side = (to - from).cross(point - from);
            if from.y <= point.y && side > 0.0 {
                winding += 1;
            } else if from.y > point.y && side < 0.0 {
                winding -= 1;
            }
        }
        winding != 0
    }
}

fn boxes_overlap(a: &Bounds, b: &Bounds) -> bool {
    a.min.x <= b.max.x && b.min.x <= a.max.x && a.min.y <= b.max.y && b.min.y <= a.max.y
}

/// Whether the segments `a` and `b` have a point in common.
fn segments_meet(a: (Point, Point), b: (Point, Point)) -> bool {
    let side = |from: Point, to: Point, point: Point| (to - from).cross(point - from);
    let (d1, d2) = (side(b.0, b.1, a.0), side(b.0, b.1, a.1));
    let (d3, d4) = (side(a.0, a.1, b.0), side(a.0, a.1, b.1));
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return true;
    }
    // An end of one lying on the other.
    let within = |from: Point, to: Point, point: Point| {
        point.x >= from.x.min(to.x)
            && point.x <= from.x.max(to.x)
            && point.y >= from.y.min(to.y)
            && point.y <= from.y.max(to.y)
    };
    (d1 == 0.0 && within(b.0, b.1, a.0))
        || (d2 == 0.0 && within(b.0, b.1, a.1))
        || (d3 == 0.0 && within(a.0, a.1, b.0))
        || (d4 == 0.0 && within(a.0, a.1, b.1))
}

fn touching(a: &Shape, b: &Shape) -> bool {
    if !boxes_overlap(&a.bounds, &b.bounds) {
        return false;
    }
    let crossing = a.edges().any(|edge| {
        let reach = Bounds {
            min: Point::new(edge.0.x.min(edge.1.x), edge.0.y.min(edge.1.y)),
            max: Point::new(edge.0.x.max(edge.1.x), edge.0.y.max(edge.1.y)),
        };
        boxes_overlap(&reach, &b.bounds) && b.edges().any(|other| segments_meet(edge, other))
    });
    // With no edges crossing, one can still lie wholly inside the other.
    crossing
        || a.polygons
            .first()
            .is_some_and(|polygon| b.contains(polygon[0]))
        || b.polygons
            .first()
            .is_some_and(|polygon| a.contains(polygon[0]))
}

/// Whether `line` is set in a joined-up hand: whether, of the letters that
/// stand next to each other with no space between, at least half touch.
///
/// A line with no two letters side by side is not joined.
pub(crate) fn is_joined(outlines: &mut Outlines<'_, '_>, line: &Line, units_per_em: f64) -> bool {
    // Fine enough to tell a stroke from the gap beside it, and no finer.
    let tolerance = units_per_em / 400.0;
    let shapes: Vec<Option<Shape>> = line
        .glyphs
        .iter()
        .map(|glyph| Shape::new(outlines.of(glyph.id), Point::new(glyph.x, 0.0), tolerance))
        .collect();
    let (mut pairs, mut joined) = (0usize, 0usize);
    for pair in shapes.windows(2) {
        if let [Some(first), Some(second)] = pair {
            pairs += 1;
            if touching(first, second) {
                joined += 1;
            }
        }
    }
    pairs > 0 && joined * 2 >= pairs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::{Spacing, shape};
    use crate::testfont::blocks_font;

    fn square(x: f64, y: f64, side: f64) -> Contour {
        Contour::polygon(&[
            Point::new(x, y),
            Point::new(x + side, y),
            Point::new(x + side, y + side),
            Point::new(x, y + side),
        ])
        .unwrap()
    }

    fn shape_of(contours: &[Contour]) -> Shape {
        Shape::new(contours, Point::ZERO, 0.1).unwrap()
    }

    #[test]
    fn shapes_touch_when_they_cross_abut_or_nest() {
        let a = shape_of(&[square(0.0, 0.0, 10.0)]);
        // Overlapping.
        assert!(touching(&a, &shape_of(&[square(5.0, 5.0, 10.0)])));
        // Sharing an edge, and sharing one corner.
        assert!(touching(&a, &shape_of(&[square(10.0, 0.0, 10.0)])));
        assert!(touching(&a, &shape_of(&[square(10.0, 10.0, 10.0)])));
        // One inside the other, either way round.
        let inner = shape_of(&[square(4.0, 4.0, 2.0)]);
        assert!(touching(&a, &inner) && touching(&inner, &a));
        // Apart, by a little and by a lot.
        assert!(!touching(&a, &shape_of(&[square(10.5, 0.0, 10.0)])));
        assert!(!touching(&a, &shape_of(&[square(100.0, 100.0, 10.0)])));
        // Boxes that overlap around shapes that do not: two triangles
        // facing each other across a diagonal gap.
        let lower = Contour::polygon(&[
            Point::new(0.0, 0.0),
            Point::new(0.0, 10.0),
            Point::new(9.0, 10.0),
        ])
        .unwrap();
        let upper = Contour::polygon(&[
            Point::new(1.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
        ])
        .unwrap();
        assert!(!touching(&shape_of(&[lower]), &shape_of(&[upper])));
    }

    #[test]
    fn a_point_in_a_hole_is_not_inside() {
        let ring = shape_of(&[square(0.0, 0.0, 10.0), square(3.0, 3.0, 4.0).reversed()]);
        assert!(ring.contains(Point::new(1.0, 1.0)));
        assert!(!ring.contains(Point::new(5.0, 5.0)));
        assert!(!ring.contains(Point::new(11.0, 5.0)));
        // A shape sitting in the hole touches nothing.
        assert!(!touching(&ring, &shape_of(&[square(4.0, 4.0, 2.0)])));
    }

    #[test]
    fn separate_letters_are_not_a_joined_hand() {
        let font = blocks_font();
        let reader = font.reader();
        let mut outlines = Outlines::new(&reader);
        let joined = |text: &str, letter: f64| {
            let spacing = Spacing {
                letter,
                ..Spacing::default()
            };
            let line = shape(&font, text, &spacing).unwrap();
            let mut outlines = Outlines::new(&reader);
            is_joined(&mut outlines, &line, 1000.0)
        };
        assert!(!joined("HIH", 0.0));
        // One letter, or letters with spaces between, have no neighbours.
        assert!(!joined("H", 0.0));
        assert!(!joined("H H H", 0.0));
        // Set tight enough to overlap, the same letters are joined: H is a
        // block from 50 to 650 of a 700-unit advance.
        assert!(joined("HHH", -0.2));
        // Half the pairs touching is enough: A and V kern into each other
        // only if pulled.
        assert!(!joined("HoH", -0.05));
        let line = shape(&font, "HH", &Spacing::default()).unwrap();
        assert!(!is_joined(&mut outlines, &line, 1000.0));
    }
}
