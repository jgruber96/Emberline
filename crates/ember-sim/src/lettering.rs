//! The lettering the calibration cards are labelled with.
//!
//! "Each card prints its own labels" (brief section 4.6), on a raster card
//! as pixels and on a vector card as paths, so the cards need letters of
//! their own: a small single-line alphabet, drawn here, of capitals, digits
//! and the punctuation a label uses. It is not a font for artwork; names and
//! text for engraving are `ember-text`'s, set in real fonts.
//!
//! A glyph is a few pen strokes on a grid six units high. From the strokes
//! come the three forms the cards use:
//!
//! - [`centre_lines`]: the strokes themselves, for a scored layer, where the
//!   beam is the pen;
//! - [`outlines`]: the area a round pen of a given width covers, as closed
//!   paths for a filled layer. Each glyph is one shape whose contours never
//!   cross or overlap, with holes running the other way, so it fills the
//!   same under any fill rule;
//! - [`bitmap`]: the same area as pixels, for a raster.
//!
//! The outline is found from the distance to the strokes: it is the line
//! along which that distance is half the pen's width, followed through a
//! fine grid by marching squares (W. Lorensen and H. Cline, "Marching
//! cubes", 1987, in its two-dimensional form). Along the side of a straight
//! stroke the distance changes evenly, so the line found there is exact.

use std::sync::OnceLock;

use ember_core::error::{Error, Result};
use ember_core::raster::BitImage;
use ember_core::vector::{Contour, Path, Point};

/// The height of a capital, in the units glyphs are drawn in.
const CAP: f64 = 6.0;

/// The space between two glyphs, in the same units.
const GAP: f64 = 1.9;

/// The radius a corner is rounded with when a glyph asks for a round corner
/// and gives no radius.
const DEFAULT_RADIUS: f64 = 1.0;

/// How many straight pieces a rounded corner is drawn with.
const CORNER_PIECES: usize = 6;

/// Every glyph: its character, its width, and its strokes.
///
/// A stroke is a run of points `x,y`, with `x` to the right and `y` down
/// from the top of a capital; strokes are separated by `;`. A point followed
/// by `r` is a corner to round, with the radius after the `r` if one is
/// given. A stroke ending in `z` is closed.
const GLYPHS: &[(char, f64, &str)] = &[
    (' ', 2.2, ""),
    ('A', 4.0, "0,6 2,0 4,6; 0.75,3.8 3.25,3.8"),
    (
        'B',
        4.0,
        "0,6 0,0 3.5,0r1.5 3.5,3r1.5 0,3 4,3r1.5 4,6r1.5 0,6",
    ),
    ('C', 4.0, "4,1.4 4,0r1.4 0,0r2 0,6r2 4,6r1.4 4,4.6"),
    ('D', 4.0, "0,6 0,0 4,0r2.2 4,6r2.2 0,6"),
    ('E', 3.7, "3.7,0 0,0 0,6 3.7,6; 0,3 3,3"),
    ('F', 3.7, "3.7,0 0,0 0,6; 0,3 3,3"),
    ('G', 4.0, "4,1.4 4,0r1.4 0,0r2 0,6r2 4,6r1.4 4,3.2 2.2,3.2"),
    ('H', 4.0, "0,0 0,6; 4,0 4,6; 0,3 4,3"),
    ('I', 0.0, "0,0 0,6"),
    ('J', 3.0, "3,0 3,6r1.5 0,6r1.5 0,4.4"),
    ('K', 4.0, "0,0 0,6; 3.8,0 0,3.6; 1.3,2.4 4,6"),
    ('L', 3.5, "0,0 0,6 3.5,6"),
    ('M', 5.0, "0,6 0,0 2.5,3.6 5,0 5,6"),
    ('N', 4.0, "0,6 0,0 4,6 4,0"),
    ('O', 4.0, "0,0r2 4,0r2 4,6r2 0,6r2 z"),
    ('P', 4.0, "0,6 0,0 3.5,0r1.6 3.5,3.2r1.6 0,3.2"),
    ('Q', 4.0, "0,0r2 4,0r2 4,6r2 0,6r2 z; 2.4,4.2 4.1,6.2"),
    ('R', 4.0, "0,6 0,0 3.5,0r1.6 3.5,3.2r1.6 0,3.2; 1.8,3.2 4,6"),
    (
        'S',
        4.0,
        "4,1.2 4,0r1.2 0,0r1.5 0,3r1.5 4,3r1.5 4,6r1.5 0,6r1.2 0,4.8",
    ),
    ('T', 4.0, "0,0 4,0; 2,0 2,6"),
    ('U', 4.0, "0,0 0,6r2 4,6r2 4,0"),
    ('V', 4.0, "0,0 2,6 4,0"),
    ('W', 5.6, "0,0 1.4,6 2.8,1.6 4.2,6 5.6,0"),
    ('X', 4.0, "0,0 4,6; 4,0 0,6"),
    ('Y', 4.0, "0,0 2,3 4,0; 2,3 2,6"),
    ('Z', 4.0, "0,0 4,0 0,6 4,6"),
    ('0', 3.4, "0,0r1.7 3.4,0r1.7 3.4,6r1.7 0,6r1.7 z"),
    ('1', 3.4, "0.7,1.5 2.1,0 2.1,6"),
    ('2', 3.4, "0,1.5 0,0r1.5 3.4,0r1.7 3.4,2.6r0.9 0,6 3.4,6"),
    (
        '3',
        3.4,
        "0.2,0 3.4,0r1.45 3.4,2.9r1.45 1.2,2.9 3.4,2.9r1.55 3.4,6r1.55 0.2,6",
    ),
    ('4', 3.4, "2.7,6 2.7,0 0,4.2 3.4,4.2"),
    (
        '5',
        3.4,
        "3.2,0 0.2,0 0.2,2.6 3.4,2.6r1.6 3.4,6r1.7 0,6r0.9 0,5.1",
    ),
    (
        '6',
        3.4,
        "3.3,1.1 3.3,0r1.1 0,0r1.7 0,6r1.7 3.4,6r1.7 3.4,2.7r1.6 0,2.7",
    ),
    ('7', 3.4, "0,0 3.4,0 1.2,6"),
    (
        '8',
        3.4,
        "0.2,0r1.45 3.2,0r1.45 3.2,2.9r1.45 0.2,2.9r1.45 z; \
         0,2.9r1.55 3.4,2.9r1.55 3.4,6r1.55 0,6r1.55 z",
    ),
    (
        '9',
        3.4,
        "0.1,4.9 0.1,6r1.1 3.4,6r1.7 3.4,0r1.7 0,0r1.7 0,3.3r1.6 3.4,3.3",
    ),
    ('.', 0.0, "0,5.75 0,6"),
    (',', 0.6, "0.6,5.6 0.6,6 0,7"),
    (':', 0.0, "0,2.2 0,2.45; 0,5.75 0,6"),
    (';', 0.6, "0.6,2.2 0.6,2.45; 0.6,5.6 0.6,6 0,7"),
    ('-', 2.4, "0,3.3 2.4,3.3"),
    ('+', 3.0, "0,3.3 3,3.3; 1.5,1.8 1.5,4.8"),
    ('=', 3.0, "0,2.5 3,2.5; 0,4.1 3,4.1"),
    ('/', 2.6, "0,6 2.6,0"),
    (
        '%',
        4.2,
        "0.3,6 3.9,0; 0,0r0.8 1.6,0r0.8 1.6,1.9r0.8 0,1.9r0.8 z; \
         2.6,4.1r0.8 4.2,4.1r0.8 4.2,6r0.8 2.6,6r0.8 z",
    ),
    ('(', 1.3, "1.3,-0.3 0,1.5r1.5 0,4.5r1.5 1.3,6.3"),
    (')', 1.3, "0,-0.3 1.3,1.5r1.5 1.3,4.5r1.5 0,6.3"),
    (
        '#',
        3.6,
        "1.3,0.5 0.9,5.5; 2.7,0.5 2.3,5.5; 0,2.2 3.6,2.2; 0,3.9 3.6,3.9",
    ),
    ('\'', 0.0, "0,0 0,1.4"),
    ('"', 1.3, "0,0 0,1.4; 1.3,0 1.3,1.4"),
    ('!', 0.0, "0,0 0,4; 0,5.75 0,6"),
    (
        '?',
        3.2,
        "0,1.3 0,0r1.3 3.2,0r1.5 3.2,2.9r1.4 1.6,2.9 1.6,4.2; 1.6,5.75 1.6,6",
    ),
    ('<', 3.0, "3,1 0,3.3 3,5.6"),
    ('>', 3.0, "0,1 3,3.3 0,5.6"),
    ('*', 2.6, "1.3,1 1.3,3.6; 0.2,1.7 2.4,2.9; 2.4,1.7 0.2,2.9"),
    ('_', 4.0, "0,6.9 4,6.9"),
    ('|', 0.0, "0,-0.3 0,6.3"),
    ('\u{d7}', 2.4, "0,2.1 2.4,4.5; 2.4,2.1 0,4.5"),
];

/// One glyph, ready to draw: its strokes as runs of points with every round
/// corner already drawn.
struct Glyph {
    character: char,
    width: f64,
    strokes: Vec<Vec<Point>>,
}

/// One point of a stroke as it is written in [`GLYPHS`].
struct Vertex {
    at: Point,
    /// The radius to round the corner with, if it is to be rounded.
    radius: Option<f64>,
}

fn glyphs() -> &'static [Glyph] {
    static GLYPHS_READY: OnceLock<Vec<Glyph>> = OnceLock::new();
    GLYPHS_READY.get_or_init(|| {
        GLYPHS
            .iter()
            .map(|&(character, width, strokes)| Glyph {
                character,
                width,
                strokes: strokes
                    .split(';')
                    .filter(|stroke| !stroke.trim().is_empty())
                    .map(|stroke| {
                        parse(stroke).unwrap_or_else(|| {
                            panic!("the glyph {character:?} is written wrongly: {stroke:?}")
                        })
                    })
                    .collect(),
            })
            .collect()
    })
}

/// Reads one stroke of [`GLYPHS`] and draws its round corners. `None` if it
/// is not written as that table's comment says.
fn parse(stroke: &str) -> Option<Vec<Point>> {
    let mut vertices = Vec::new();
    let mut closed = false;
    for word in stroke.split_whitespace() {
        if word == "z" {
            closed = true;
            continue;
        }
        let (point, radius) = match word.split_once('r') {
            Some((point, "")) => (point, Some(DEFAULT_RADIUS)),
            Some((point, radius)) => (point, Some(radius.parse().ok()?)),
            None => (word, None),
        };
        let (x, y) = point.split_once(',')?;
        vertices.push(Vertex {
            at: Point::new(x.parse().ok()?, y.parse().ok()?),
            radius,
        });
    }
    (vertices.len() >= 2).then(|| rounded(&vertices, closed))
}

/// A stroke as a run of points, each corner that is to be rounded replaced
/// by a curve that leaves one side and joins the next smoothly. A closed
/// stroke ends where it began.
fn rounded(vertices: &[Vertex], closed: bool) -> Vec<Point> {
    let count = vertices.len();
    let length = |from: usize, to: usize| vertices[from].at.distance(vertices[to].at);
    // The radius asked for at each vertex that has a corner to round: not
    // the ends of an open stroke.
    let wanted: Vec<f64> = (0..count)
        .map(|index| match vertices[index].radius {
            Some(radius) if closed || (index > 0 && index + 1 < count) => radius,
            _ => 0.0,
        })
        .collect();
    // How far along its two sides each corner's curve begins and ends:
    // the radius, or less where two curves would meet on a side too short
    // for both.
    let reach = |index: usize, other: usize| {
        let side = length(index, other);
        let both = wanted[index] + wanted[other];
        if both > side {
            wanted[index] * side / both
        } else {
            wanted[index]
        }
    };
    let mut points = Vec::new();
    for index in 0..count {
        let here = vertices[index].at;
        if wanted[index] == 0.0 {
            points.push(here);
            continue;
        }
        let before = (index + count - 1) % count;
        let after = (index + 1) % count;
        let enter = here.lerp(
            vertices[before].at,
            reach(index, before) / length(index, before),
        );
        let leave = here.lerp(
            vertices[after].at,
            reach(index, after) / length(index, after),
        );
        for piece in 0..=CORNER_PIECES {
            let t = piece as f64 / CORNER_PIECES as f64;
            // A curve from `enter` to `leave` that is drawn towards the
            // corner: a quadratic Bezier with the corner as its control.
            points.push(enter.lerp(here, t).lerp(here.lerp(leave, t), t));
        }
    }
    if closed {
        points.push(points[0]);
    }
    points.dedup();
    points
}

fn glyph(character: char) -> Option<&'static Glyph> {
    let character = character.to_ascii_uppercase();
    glyphs().iter().find(|glyph| glyph.character == character)
}

/// Whether there is a glyph for `character`. Small letters are drawn as
/// capitals.
pub fn supports(character: char) -> bool {
    glyph(character).is_some()
}

/// The characters there are glyphs for, in the order they are kept.
pub fn characters() -> impl Iterator<Item = char> {
    glyphs().iter().map(|glyph| glyph.character)
}

/// How lettering is sized: the height of a capital from the top of its ink
/// to the bottom, and the width of the pen. Both are in whatever unit the
/// lettering is being drawn in: millimetres for paths, pixels for a bitmap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    /// The height of a capital, ink to ink.
    pub height: f64,
    /// The width of the pen. A capital's strokes run down the middle of the
    /// pen, so the strokes themselves are `pen` less than `height` high.
    pub pen: f64,
}

impl Style {
    /// Lettering `height` high with a pen a seventh of that wide, which
    /// reads well small.
    pub fn of_height(height: f64) -> Self {
        Self {
            height,
            pen: height / 7.0,
        }
    }

    fn check(&self) -> Result<()> {
        let mut problems = ember_core::error::Problems::new();
        problems.require_positive("pen", self.pen);
        problems.require(
            self.height.is_finite() && self.height > self.pen,
            "height",
            "must be greater than the width of the pen",
        );
        problems.finish("lettering")
    }

    /// How large one unit of a glyph is drawn.
    fn unit(&self) -> f64 {
        (self.height - self.pen) / CAP
    }
}

/// The glyphs of `text`, or an error naming the first character there is no
/// glyph for.
fn glyphs_of(text: &str) -> Result<Vec<&'static Glyph>> {
    text.chars()
        .map(|character| {
            glyph(character).ok_or_else(|| {
                Error::invalid(
                    "lettering",
                    "text",
                    format!(
                        "there is no letter for {character:?} in {text:?}; a label may use \
                         capitals, digits and . , : ; - + = / % ( ) # ' \" ! ? < > * _ |"
                    ),
                )
            })
        })
        .collect()
}

/// The width of `text` in `style`, from the left of its ink to the right.
/// Text with nothing to draw is as wide as its spaces.
pub fn width(text: &str, style: Style) -> Result<f64> {
    style.check()?;
    let glyphs = glyphs_of(text)?;
    Ok(advance(&glyphs) * style.unit() + style.pen)
}

/// How far the strokes of `glyphs` run from the first to the last, in glyph
/// units.
fn advance(glyphs: &[&Glyph]) -> f64 {
    let widths: f64 = glyphs.iter().map(|glyph| glyph.width).sum();
    widths + GAP * glyphs.len().saturating_sub(1) as f64
}

/// The strokes of `text`, glyph by glyph, placed so that the ink of the
/// text has its top-left corner at `origin`.
fn placed(text: &str, origin: Point, style: Style) -> Result<Vec<Vec<Vec<Point>>>> {
    style.check()?;
    let unit = style.unit();
    let inset = style.pen / 2.0;
    let mut left = 0.0;
    Ok(glyphs_of(text)?
        .into_iter()
        .map(|glyph| {
            let start = left;
            left += glyph.width + GAP;
            glyph
                .strokes
                .iter()
                .map(|stroke| {
                    stroke
                        .iter()
                        .map(|point| {
                            Point::new(
                                origin.x + inset + (start + point.x) * unit,
                                origin.y + inset + point.y * unit,
                            )
                        })
                        .collect()
                })
                .collect()
        })
        .collect())
}

/// The pen strokes of `text`, each a run of points, placed so that the ink
/// of a pen `style.pen` wide following them has its top-left corner at
/// `origin` and capitals `style.height` high. For a scored layer.
pub fn centre_lines(text: &str, origin: Point, style: Style) -> Result<Vec<Vec<Point>>> {
    Ok(placed(text, origin, style)?.into_iter().flatten().collect())
}

/// The distance from `point` to the nearest of `strokes`.
fn distance(strokes: &[Vec<Point>], point: Point) -> f64 {
    let mut nearest = f64::INFINITY;
    for stroke in strokes {
        for pair in stroke.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            let along = to - from;
            let length_squared = along.dot(along);
            let t = if length_squared == 0.0 {
                0.0
            } else {
                ((point - from).dot(along) / length_squared).clamp(0.0, 1.0)
            };
            nearest = nearest.min(point.distance(from + along * t));
        }
    }
    nearest
}

/// `text` as pixels: `true` where the ink of a round pen falls. The bitmap
/// is just large enough for the ink; `style` is in pixels.
///
/// A pixel is inked if its centre is within half the pen's width of a
/// stroke, so with a pen a whole number of pixels wide and a height a whole
/// number of pixels, level strokes come out as whole rows.
pub fn bitmap(text: &str, style: Style) -> Result<BitImage> {
    let strokes: Vec<Vec<Point>> = centre_lines(text, Point::ZERO, style)?;
    let pixels = |length: f64| -> Result<u32> {
        let whole = (length - 1e-9).ceil().max(1.0);
        if whole <= f64::from(u16::MAX) {
            Ok(whole as u32)
        } else {
            Err(Error::invalid(
                "lettering",
                "height",
                "the text would be too large a picture",
            ))
        }
    };
    let width = pixels(width(text, style)?)?;
    // Low enough for the tail of a comma, which hangs below the line.
    let lowest = strokes
        .iter()
        .flatten()
        .map(|point| point.y)
        .fold(style.height - style.pen / 2.0, f64::max);
    let height = pixels(lowest + style.pen / 2.0)?;
    let reach = style.pen / 2.0;
    BitImage::from_fn(width, height, |x, y| {
        let centre = Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
        // The edge of the pen counts as ink, so that a pen two pixels wide
        // on a stroke between two rows inks both.
        distance(&strokes, centre) <= reach + 1e-9
    })
}

/// `text` as filled shapes: one [`Path`] for each glyph that has ink, its
/// contours the outline of what a round pen `style.pen` wide covers, placed
/// with the top-left corner of the ink at `origin`. For a filled layer.
///
/// Outer contours run clockwise as drawn and holes the other way; no two
/// contours of the text cross or overlap.
pub fn outlines(text: &str, origin: Point, style: Style) -> Result<Vec<Path>> {
    Ok(placed(text, origin, style)?
        .into_iter()
        .filter(|strokes| !strokes.is_empty())
        .map(|strokes| Path::new(outline(&strokes, style.pen)))
        .filter(|path| !path.contours.is_empty())
        .collect())
}

/// The outline of what a round pen `pen` wide covers as it follows
/// `strokes`: the line on which the distance to the strokes is half the
/// pen's width.
fn outline(strokes: &[Vec<Point>], pen: f64) -> Vec<Contour> {
    let radius = pen / 2.0;
    // Six steps across the pen keeps a round end within a hundredth of the
    // pen's width of a true circle.
    let step = pen / 6.0;
    let points = strokes.iter().flatten();
    let (mut left, mut top, mut right, mut bottom) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for point in points {
        left = left.min(point.x);
        top = top.min(point.y);
        right = right.max(point.x);
        bottom = bottom.max(point.y);
    }
    if !(left.is_finite() && top.is_finite()) {
        return Vec::new();
    }
    // A grid that reaches two steps past the ink all round, so that every
    // contour closes within it.
    let (left, top) = (left - radius - 2.0 * step, top - radius - 2.0 * step);
    let columns = ((right + radius + 2.0 * step - left) / step).ceil() as usize + 1;
    let rows = ((bottom + radius + 2.0 * step - top) / step).ceil() as usize + 1;
    let node = |column: usize, row: usize| {
        Point::new(left + column as f64 * step, top + row as f64 * step)
    };
    // How far inside the ink each node is; negative outside.
    let inside: Vec<f64> = (0..rows * columns)
        .map(|index| radius - distance(strokes, node(index % columns, index / columns)))
        .collect();
    let value = |column: usize, row: usize| inside[row * columns + column];

    // An edge of the grid is named by the node at its left or top end and
    // which way it runs. Where the outline crosses an edge:
    let crossing = |edge: Edge| -> Point {
        let (from, to) = edge.ends();
        let (a, b) = (value(from.0, from.1), value(to.0, to.1));
        node(from.0, from.1).lerp(node(to.0, to.1), a / (a - b))
    };
    // Each cell's pieces of the outline, as "from this edge to that", with
    // the ink on the right hand: so a shape is walked clockwise as drawn,
    // and a hole the other way.
    let mut next: std::collections::HashMap<Edge, Edge> = std::collections::HashMap::new();
    for row in 0..rows - 1 {
        for column in 0..columns - 1 {
            let top_edge = Edge::across(column, row);
            let bottom_edge = Edge::across(column, row + 1);
            let left_edge = Edge::down(column, row);
            let right_edge = Edge::down(column + 1, row);
            let corner = |column: usize, row: usize| value(column, row) > 0.0;
            let case = usize::from(corner(column, row))
                | usize::from(corner(column + 1, row)) << 1
                | usize::from(corner(column + 1, row + 1)) << 2
                | usize::from(corner(column, row + 1)) << 3;
            // Two opposite corners inked: joined through the middle of the
            // cell if the middle is inked.
            let joined = value(column, row)
                + value(column + 1, row)
                + value(column + 1, row + 1)
                + value(column, row + 1)
                > 0.0;
            let (t, r, b, l) = (top_edge, right_edge, bottom_edge, left_edge);
            let pieces: &[(Edge, Edge)] = match case {
                0 | 15 => &[],
                1 => &[(t, l)],
                2 => &[(r, t)],
                3 => &[(r, l)],
                4 => &[(b, r)],
                6 => &[(b, t)],
                7 => &[(b, l)],
                8 => &[(l, b)],
                9 => &[(t, b)],
                11 => &[(r, b)],
                12 => &[(l, r)],
                13 => &[(t, r)],
                14 => &[(l, t)],
                5 if joined => &[(t, r), (b, l)],
                5 => &[(t, l), (b, r)],
                10 if joined => &[(l, t), (r, b)],
                _ => &[(r, t), (l, b)],
            };
            for &(from, to) in pieces {
                next.insert(from, to);
            }
        }
    }

    // Follow the pieces round into closed contours, in an order that does
    // not depend on how the pieces happen to be stored.
    let mut starts: Vec<Edge> = next.keys().copied().collect();
    starts.sort();
    let mut seen = std::collections::HashSet::new();
    let mut contours = Vec::new();
    for start in starts {
        if seen.contains(&start) {
            continue;
        }
        let mut loop_points = Vec::new();
        let mut edge = start;
        while seen.insert(edge) {
            loop_points.push(crossing(edge));
            match next.get(&edge) {
                Some(&following) => edge = following,
                None => break,
            }
        }
        let tidy = straightened(loop_points, pen / 500.0);
        if let Some(contour) = Contour::polygon(&tidy) {
            contours.push(contour);
        }
    }
    contours
}

/// An edge of the grid the outline is followed through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Edge {
    row: usize,
    column: usize,
    /// Whether the edge runs down from its node; otherwise it runs across.
    down: bool,
}

impl Edge {
    fn across(column: usize, row: usize) -> Self {
        Self {
            row,
            column,
            down: false,
        }
    }

    fn down(column: usize, row: usize) -> Self {
        Self {
            row,
            column,
            down: true,
        }
    }

    /// The nodes at the edge's two ends, as (column, row).
    fn ends(self) -> ((usize, usize), (usize, usize)) {
        let from = (self.column, self.row);
        if self.down {
            (from, (self.column, self.row + 1))
        } else {
            (from, (self.column + 1, self.row))
        }
    }
}

/// A closed run of points without those that lie, within `tolerance`, on
/// the straight line between the points kept either side of them.
fn straightened(points: Vec<Point>, tolerance: f64) -> Vec<Point> {
    let mut points = points;
    points.dedup();
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    if points.len() < 3 {
        return points;
    }
    // Start at a corner that is certainly kept: the leftmost of the
    // topmost points lies on the outline's hull.
    let first = (0..points.len())
        .min_by(|&a, &b| {
            points[a]
                .y
                .total_cmp(&points[b].y)
                .then(points[a].x.total_cmp(&points[b].x))
        })
        .unwrap_or(0);
    points.rotate_left(first);
    let off_line = |from: Point, to: Point, point: Point| {
        let along = to - from;
        let length = along.length();
        if length == 0.0 {
            point.distance(from)
        } else {
            ((point - from).cross(along) / length).abs()
        }
    };
    let mut kept = vec![points[0]];
    let mut anchor = 0;
    for index in 1..points.len() {
        let following = points[(index + 1) % points.len()];
        // Every point passed over since the last one kept must lie on the
        // line from that one to the next candidate.
        let straight = (anchor + 1..=index)
            .all(|between| off_line(points[anchor], following, points[between]) <= tolerance);
        if !straight {
            kept.push(points[index]);
            anchor = index;
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() <= tolerance
    }

    #[test]
    fn every_glyph_is_written_rightly_and_stays_in_its_box() {
        let mut seen = Vec::new();
        for glyph in glyphs() {
            assert!(
                !seen.contains(&glyph.character),
                "{:?} twice",
                glyph.character
            );
            seen.push(glyph.character);
            for stroke in &glyph.strokes {
                assert!(stroke.len() >= 2, "{:?}", glyph.character);
                for point in stroke {
                    assert!(point.is_finite());
                    // Within the glyph's width; a little above a capital
                    // and below the line is allowed (brackets, a comma).
                    assert!(
                        point.x >= -1e-9 && point.x <= glyph.width + 0.2 + 1e-9,
                        "{:?} reaches x {}",
                        glyph.character,
                        point.x
                    );
                    assert!(
                        (-0.5..=7.2).contains(&point.y),
                        "{:?} reaches y {}",
                        glyph.character,
                        point.y
                    );
                }
            }
            assert_eq!(glyph.strokes.is_empty(), glyph.character == ' ');
        }
        for character in ('A'..='Z')
            .chain('0'..='9')
            .chain(" .,:;-+=/%()#'\"!?<>*_|".chars())
        {
            assert!(supports(character), "{character:?}");
            assert!(supports(character.to_ascii_lowercase()), "{character:?}");
        }
        assert!(supports('\u{d7}'));
        assert!(!supports('\u{e9}') && !supports('@') && !supports('\n'));
        assert_eq!(characters().count(), GLYPHS.len());
    }

    #[test]
    fn a_stroke_is_read_with_its_round_corners() {
        // No corners to round: the points as written.
        assert_eq!(
            parse("0,6 2,0 4,6").unwrap(),
            [
                Point::new(0.0, 6.0),
                Point::new(2.0, 0.0),
                Point::new(4.0, 6.0)
            ]
        );
        // A rounded corner begins and ends its radius away along each side
        // and never reaches the corner itself.
        let stroke = parse("0,4 0,0r1 4,0").unwrap();
        assert_eq!(stroke[0], Point::new(0.0, 4.0));
        assert_eq!(stroke[1], Point::new(0.0, 1.0));
        assert_eq!(stroke[stroke.len() - 2], Point::new(1.0, 0.0));
        assert_eq!(stroke[stroke.len() - 1], Point::new(4.0, 0.0));
        assert!(stroke.iter().all(|point| point.distance(Point::ZERO) > 0.2));
        assert_eq!(stroke.len(), 2 + CORNER_PIECES + 1);
        // Two corners on a side too short for both share it.
        let stroke = parse("0,4 0,0r3 2,0r3 2,4").unwrap();
        assert!(stroke.contains(&Point::new(1.0, 0.0)));
        // A closed stroke ends where it began, and its first corner is
        // rounded like the rest.
        let ring = parse("0,0r1 4,0r1 4,6r1 0,6r1 z").unwrap();
        assert_eq!(ring.first(), ring.last());
        assert!(!ring.contains(&Point::ZERO));
        // The end of an open stroke is not a corner.
        assert_eq!(
            parse("0,0r 4,0r").unwrap(),
            [Point::ZERO, Point::new(4.0, 0.0)]
        );
        for wrong in ["", "0,0", "0;0 1,1", "0,0 1,x", "0,0 1,1rx", "a,b c,d"] {
            assert!(parse(wrong).is_none(), "{wrong:?}");
        }
    }

    #[test]
    fn text_is_as_wide_as_its_glyphs_and_the_spaces_between_them() {
        let style = Style {
            height: 7.0,
            pen: 1.0,
        };
        // One unit of a glyph is then one unit of the result.
        assert_eq!(width("H", style).unwrap(), 4.0 + 1.0);
        assert_eq!(width("HI", style).unwrap(), 4.0 + GAP + 0.0 + 1.0);
        assert_eq!(width("hi", style).unwrap(), width("HI", style).unwrap());
        assert_eq!(width("", style).unwrap(), 1.0);
        // Twice the size, twice the width.
        let twice = Style {
            height: 14.0,
            pen: 2.0,
        };
        assert_eq!(
            width("RAMP 125", twice).unwrap(),
            2.0 * width("RAMP 125", style).unwrap()
        );
        assert_eq!(Style::of_height(3.5).pen, 0.5);
    }

    #[test]
    fn a_character_with_no_glyph_is_named() {
        let error = width("caf\u{e9}", Style::of_height(2.0)).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("there is no letter for '\u{e9}' in \"caf\u{e9}\""),
            "{error}"
        );
        for bad in [
            Style {
                height: 1.0,
                pen: 1.0,
            },
            Style {
                height: 2.0,
                pen: 0.0,
            },
            Style {
                height: f64::NAN,
                pen: 0.2,
            },
            Style {
                height: 2.0,
                pen: -0.1,
            },
        ] {
            assert!(width("A", bad).is_err(), "{bad:?}");
            assert!(bitmap("A", bad).is_err(), "{bad:?}");
            assert!(outlines("A", Point::ZERO, bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn centre_lines_put_the_ink_where_it_is_asked_for() {
        let style = Style {
            height: 7.0,
            pen: 1.0,
        };
        let strokes = centre_lines("H", Point::new(10.0, 20.0), style).unwrap();
        assert_eq!(strokes.len(), 3);
        // The pen runs half its width inside the ink's edge.
        assert_eq!(strokes[0], [Point::new(10.5, 20.5), Point::new(10.5, 26.5)]);
        assert_eq!(strokes[1], [Point::new(14.5, 20.5), Point::new(14.5, 26.5)]);
        // The second glyph starts a gap after the first.
        let both = centre_lines("HI", Point::new(10.0, 20.0), style).unwrap();
        assert_eq!(both[3][0], Point::new(10.5 + 4.0 + GAP, 20.5));
    }

    #[test]
    fn a_bitmap_is_the_ink_in_whole_pixels() {
        // Capitals 14 pixels high with a pen 2 wide: one unit is 2 pixels.
        let style = Style {
            height: 14.0,
            pen: 2.0,
        };
        let image = bitmap("H", style).unwrap();
        assert_eq!((image.width(), image.height()), (10, 14));
        for y in 0..14 {
            let row: String = image
                .row(y)
                .iter()
                .map(|&on| if on { '#' } else { '.' })
                .collect();
            // Two stems two pixels wide, joined by a bar two pixels high
            // across the middle.
            let expected = if (6..8).contains(&y) {
                "##########"
            } else {
                "##......##"
            };
            assert_eq!(row, expected, "row {y}");
        }
        // A level stroke at the top and at the bottom is two whole rows.
        let image = bitmap("Z", style).unwrap();
        assert!(image.row(0).iter().all(|&on| on));
        assert!(image.row(13).iter().all(|&on| on));
        assert!(!image[(5, 3)]);
        // A comma hangs below the line, and the picture makes room.
        let comma = bitmap(",", style).unwrap();
        assert!(comma.height() > 14);
        // Nothing to draw is still a picture.
        let space = bitmap(" ", style).unwrap();
        assert!(space.as_slice().iter().all(|&on| !on));
    }

    fn area_of(paths: &[Path]) -> f64 {
        paths
            .iter()
            .flat_map(|path| &path.contours)
            .map(Contour::signed_area)
            .sum()
    }

    #[test]
    fn an_outline_is_the_ink_of_a_round_pen() {
        let style = Style {
            height: 7.0,
            pen: 1.0,
        };
        // A single stem: a stadium, 6 long between its round ends.
        let paths = outlines("I", Point::new(3.0, 5.0), style).unwrap();
        assert_eq!(paths.len(), 1);
        assert_eq!(paths[0].contours.len(), 1);
        let contour = &paths[0].contours[0];
        assert!(contour.closed);
        let expected = 6.0 * 1.0 + std::f64::consts::PI * 0.25;
        // The round ends are followed in short straight pieces that lie
        // just inside the true curve, so the area is a little under.
        assert!(
            close(contour.signed_area(), expected, 0.02) && contour.signed_area() <= expected,
            "{} not {expected}",
            contour.signed_area()
        );
        let bounds = contour.bounds();
        assert!(close(bounds.min.x, 3.0, 1e-9) && close(bounds.max.x, 4.0, 1e-9));
        assert!(close(bounds.min.y, 5.0, 2e-3) && close(bounds.max.y, 12.0, 2e-3));
        // Its long sides are straight: after the round ends, few points.
        assert!(contour.segments.len() < 40, "{}", contour.segments.len());
    }

    #[test]
    fn holes_run_the_other_way_and_shapes_do_not_overlap() {
        let style = Style {
            height: 7.0,
            pen: 1.0,
        };
        for (text, holes) in [("O", 1), ("B", 2), ("8", 2), ("A", 1), ("H", 0), ("%", 2)] {
            let paths = outlines(text, Point::ZERO, style).unwrap();
            assert_eq!(paths.len(), 1, "{text}");
            let areas: Vec<f64> = paths[0].contours.iter().map(Contour::signed_area).collect();
            let outer = areas.iter().filter(|area| **area > 0.0).count();
            let inner = areas.iter().filter(|area| **area < 0.0).count();
            assert_eq!(inner, holes, "{text}: {areas:?}");
            assert_eq!(outer, if text == "%" { 3 } else { 1 }, "{text}: {areas:?}");
        }
        // The area of the outline is the area the pen inks, counted by
        // pixels of a fine bitmap of the same text.
        for text in ["EMBERLINE", "RAMP 125", "0123456789", "Q%(?)#;"] {
            let fine = Style {
                height: 70.0,
                pen: 10.0,
            };
            let inked = bitmap(text, fine)
                .unwrap()
                .as_slice()
                .iter()
                .filter(|&&on| on)
                .count() as f64
                / 100.0;
            let outlined = area_of(&outlines(text, Point::ZERO, style).unwrap());
            assert!(
                close(outlined, inked, 0.02 * inked),
                "{text}: outline {outlined}, ink {inked}"
            );
        }
    }

    #[test]
    fn every_glyph_makes_a_valid_filled_layer() {
        use ember_core::geometry::Size;
        use ember_core::job::Operation;
        use ember_core::vector::{VectorArt, VectorLayer};
        let all: String = characters().collect();
        let style = Style::of_height(3.0);
        let wide = width(&all, style).unwrap();
        let paths = outlines(&all, Point::new(1.0, 1.0), style).unwrap();
        // Every glyph but the space has ink.
        assert_eq!(paths.len(), GLYPHS.len() - 1);
        let art = VectorArt {
            size_mm: Size::new(wide + 2.0, 6.0),
            layers: vec![VectorLayer {
                name: "Labels".to_owned(),
                operation: Operation::FillEngrave,
                paths,
            }],
        };
        art.validate().unwrap();
        // The same text gives the same paths every time.
        let again = outlines(&all, Point::new(1.0, 1.0), style).unwrap();
        assert_eq!(art.layers[0].paths, again);
    }

    #[test]
    fn points_on_a_straight_line_are_dropped() {
        let square: Vec<Point> = [
            (0.0, 0.0),
            (1.0, 0.0),
            (2.0, 0.0),
            (2.0, 1.0),
            (2.0, 2.0),
            (1.0, 2.0),
            (0.0, 2.0),
            (0.0, 1.0),
        ]
        .into_iter()
        .map(|(x, y)| Point::new(x, y))
        .collect();
        let tidy = straightened(square, 1e-9);
        assert_eq!(
            tidy,
            [
                Point::new(0.0, 0.0),
                Point::new(2.0, 0.0),
                Point::new(2.0, 2.0),
                Point::new(0.0, 2.0)
            ]
        );
        // A point off the line by more than the tolerance stays.
        let bent = vec![
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.1),
            Point::new(2.0, 0.0),
            Point::new(1.0, 2.0),
        ];
        assert_eq!(straightened(bent.clone(), 0.01).len(), 4);
        assert_eq!(straightened(bent, 0.5).len(), 3);
    }
}
