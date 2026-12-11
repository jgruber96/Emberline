//! A card marked at its corners, found in a photograph.
//!
//! A calibration card burned on a piece of material has a solid square at
//! each of its four corners, the top-left one larger, and its corners are
//! the outer corners of those squares. Photographed, the card is a slanted
//! quadrilateral somewhere in the picture, on material that may reach well
//! past it, on a desk that may be anything, in light that may fall off from
//! one side. [`find_card`] finds its four corners, the top-left one first,
//! however the card is turned.
//!
//! # How a card is found
//!
//! It reuses what [`crate::page`] finds a page with, in four steps.
//!
//! 1. **Marks.** In a copy of the photograph no larger than [`SEARCH_PX`]
//!    on its longer side, a pixel is a mark if it is a good deal darker (or,
//!    for a material that burns light, lighter) than the mean of the pixels
//!    round it, as a share of that mean: light that falls unevenly scales
//!    both alike, so the share does not change with it. How much darker is
//!    tried at three depths ([`DEPTHS`]). A burned square is far darker than
//!    the material round it, and is a mark at all three; a desk a little
//!    darker than the material, beside a card cut flush to its corners, is a
//!    mark only at the first, where it runs into the squares at the card's
//!    edge.
//! 2. **Squares.** Each connected area of marks is reduced to its convex
//!    hull and four corners, as a page is ([`crate::page`]); one that fills
//!    its four-cornered outline and has no side much shorter than another is
//!    a square, seen at an angle.
//! 3. **The four.** Every square is tried as the larger one, with every
//!    pair of squares of the smaller size as its neighbours along the top
//!    and down the left, running clockwise, and with every square of that
//!    size that lies between those two, as seen from the first, and further
//!    off than either, as the corner opposite. Four taken, the projective
//!    map from the card to the photograph is fixed by their middles, and
//!    the guess is checked against everything else the card is known to
//!    have: each square must be the size the map makes it, the places that
//!    should be solid must look like the squares, and the places left bare
//!    must not. The guess that agrees best is the card.
//! 4. **The sides, measured.** Each side of the card runs along the outer
//!    edges of the two squares at its ends. Along those edges, in the
//!    photograph itself, the place where the lightness passes half-way from
//!    the mark to whatever lies beyond it, bare material or the desk, is
//!    found to a fraction of a pixel, a straight
//!    line is fitted through the places on both squares, and the corners
//!    are put where neighbouring lines cross: exactly as a page's sides are
//!    measured. If a side cannot be measured, the corners are where the map
//!    puts them, a pixel or two out.
//!
//! No card is reported unless all four squares are found and the card's
//! own marks agree, so a photograph without the card, or one in which a
//! corner square is hidden, cut off or lost in glare, gives none, and a
//! person places the corners.

use ember_core::geometry::Size;
use ember_core::raster::{LinearImage, Raster};
use ember_core::vector::Point;

use crate::field::Field;
use crate::page::{
    Corners, Projection, area_of, convex_hull, crossings, fitted_line, four_corners, reduced,
    sample, turn_of,
};
use crate::region::Regions;
use crate::source::{Source, encode};

/// A rectangle on a card, in millimetres from the card's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// The left edge.
    pub x: f64,
    /// The top edge.
    pub y: f64,
    /// The extent to the right.
    pub width: f64,
    /// The extent downwards.
    pub height: f64,
}

/// What is known of a card to be found.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkedCard {
    /// The card's size. Its corners are the outer corners of its corner
    /// squares.
    pub size_mm: Size,
    /// The side of the larger square, in the top-left corner.
    pub first_corner_mm: f64,
    /// The side of the three smaller squares.
    pub corner_mm: f64,
    /// Places on the card that are marked solid, besides the corner
    /// squares. The more there are, the surer a guess can be checked.
    pub solid_mm: Vec<Place>,
    /// Places on the card that are left bare. At least one is needed.
    pub bare_mm: Vec<Place>,
}

impl MarkedCard {
    /// Whether a card like this can be looked for: a size, two corner
    /// squares that fit in it, the first the larger, and at least one bare
    /// place.
    fn is_usable(&self) -> bool {
        let (width, height) = (self.size_mm.width.get(), self.size_mm.height.get());
        self.size_mm.is_positive()
            && self.corner_mm > 0.0
            && self.first_corner_mm > self.corner_mm
            && self.first_corner_mm + self.corner_mm < width.min(height)
            && !self.bare_mm.is_empty()
    }

    /// The middles of the four corner squares, clockwise from the top-left.
    fn middles(&self) -> Corners {
        let (width, height) = (self.size_mm.width.get(), self.size_mm.height.get());
        let (first, other) = (self.first_corner_mm / 2.0, self.corner_mm / 2.0);
        [
            Point::new(first, first),
            Point::new(width - other, other),
            Point::new(width - other, height - other),
            Point::new(other, height - other),
        ]
    }

    /// The four corner squares, clockwise from the top-left.
    fn squares(&self) -> [Place; 4] {
        let (width, height) = (self.size_mm.width.get(), self.size_mm.height.get());
        let (first, other) = (self.first_corner_mm, self.corner_mm);
        let square = |x: f64, y: f64, side: f64| Place {
            x,
            y,
            width: side,
            height: side,
        };
        [
            square(0.0, 0.0, first),
            square(width - other, 0.0, other),
            square(width - other, height - other, other),
            square(0.0, height - other, other),
        ]
    }

    /// The card's own corners, clockwise from the top-left.
    fn corners(&self) -> Corners {
        let (width, height) = (self.size_mm.width.get(), self.size_mm.height.get());
        [
            Point::new(0.0, 0.0),
            Point::new(width, 0.0),
            Point::new(width, height),
            Point::new(0.0, height),
        ]
    }
}

/// A card found in a photograph.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardGuess {
    /// The card's corners in the photograph, in pixels: its top-left (the
    /// corner of the larger square), top-right, bottom-right and
    /// bottom-left, whichever way the card is turned.
    pub corners: Corners,
    /// Whether the sides were measured along the squares' edges to a
    /// fraction of a pixel. If not, the corners are where the squares'
    /// middles put them, a pixel or two out.
    pub measured: bool,
}

/// The card is looked for in a copy of the photograph no larger than this
/// on its longer side, and then measured in the photograph itself.
pub const SEARCH_PX: u32 = 1200;

/// How much darker than the pixels round it a pixel must be to be a mark,
/// as a share of their mean (or lighter, for a material that burns light):
/// each is tried.
pub const DEPTHS: [f32; 3] = [0.3, 0.55, 0.8];

/// The fewest pixels of the reduced copy a corner square can have.
const LEAST_SQUARE_PX: u64 = 6;

/// The largest share of the picture a corner square can take up: a card
/// that fills the photograph has squares of well under 1%.
const MOST_SQUARE_SHARE: f64 = 0.03;

/// The least of its four-cornered outline a square fills.
const LEAST_SQUARE_FILL: f64 = 0.75;

/// The least the shortest side of a square, as seen, can be of the longest.
const LEAST_SQUARE_SIDES: f64 = 0.35;

/// How many of the largest squares are tried, at most.
const MOST_SQUARES: usize = 80;

/// How far a square's size may be from the size expected of it, either
/// way: the far end of a card seen at an angle is smaller than the near.
const SIZE_SLACK: f64 = 5.0;

/// The least difference between the solid places and the bare ones, as a
/// share of the lighter.
const LEAST_CONTRAST: f64 = 0.2;

/// The least share of the places checked that must look as they should.
const LEAST_AGREEMENT: f64 = 0.85;

/// How many points each way a place is checked at.
const CHECKS: usize = 3;

/// How many points along each square's outer edge a side is measured at.
const EDGE_POINTS: usize = 12;

/// The least share of those points that must find the edge.
const LEAST_FOUND: f64 = 0.5;

/// Looks for `card` in `source`. Returns `None` if the four corner squares
/// cannot all be found, or the card's own marks do not agree with where
/// they are.
pub fn find_card(source: &Source, card: &MarkedCard) -> Option<CardGuess> {
    if !card.is_usable() {
        return None;
    }
    let light = source.light();
    let (width, height) = (light.width(), light.height());
    let step = width.max(height).div_ceil(SEARCH_PX).max(1);
    let small = reduced(light, step);
    // Round each pixel: an eighth of the copy's longer side, so that a
    // corner square, which is far smaller than the card, sits well inside.
    let radius = (small.width().max(small.height()) / 16).max(6);
    let mean = local_mean(&small, radius);

    let mut best: Option<Match> = None;
    for dark in [true, false] {
        for depth in DEPTHS {
            let squares = squares_in(&small, &mean, dark, depth, step);
            if let Some(found) = matched(light, card, &squares, dark)
                && best
                    .as_ref()
                    .is_none_or(|best| found.agreement > best.agreement)
            {
                best = Some(found);
            }
        }
    }
    let found = best?;
    let rough = found.projection_corners(card);
    match measured(light, card, &found, &rough) {
        Some(corners) => Some(CardGuess {
            corners,
            measured: true,
        }),
        None => Some(CardGuess {
            corners: rough,
            measured: false,
        }),
    }
}

// ---- Marks and squares

/// The mean of the pixels within `radius` of each, in a square: from a
/// table of sums, so that it costs the same at any radius.
fn local_mean(plane: &Raster<f32>, radius: u32) -> Raster<f32> {
    let (width, height) = (plane.width() as usize, plane.height() as usize);
    let stride = width + 1;
    let mut sums = vec![0.0f64; stride * (height + 1)];
    for y in 0..height {
        let row = plane.row(y as u32);
        let mut across = 0.0f64;
        for x in 0..width {
            across += f64::from(row[x]);
            sums[(y + 1) * stride + x + 1] = sums[y * stride + x + 1] + across;
        }
    }
    let radius = radius as usize;
    Raster::from_fn(plane.width(), plane.height(), |x, y| {
        let (x, y) = (x as usize, y as usize);
        let (left, top) = (x.saturating_sub(radius), y.saturating_sub(radius));
        let (right, bottom) = ((x + radius + 1).min(width), (y + radius + 1).min(height));
        let sum = sums[bottom * stride + right]
            - sums[top * stride + right]
            - sums[bottom * stride + left]
            + sums[top * stride + left];
        (sum / ((right - left) * (bottom - top)) as f64) as f32
    })
    .expect("the means are the size of the plane they come from")
}

/// A square of marks in the photograph.
#[derive(Debug, Clone, Copy)]
struct Square {
    /// The middle of its four corners as seen, in the photograph's pixels.
    middle: Point,
    /// Its area, in the photograph's pixels.
    area: f64,
}

/// The squares of marks in `small`, a copy of the photograph reduced by
/// `step`: marks darker than the pixels round them by `depth` of their
/// mean, or lighter.
fn squares_in(
    small: &Raster<f32>,
    mean: &Raster<f32>,
    dark: bool,
    depth: f32,
    step: u32,
) -> Vec<Square> {
    let (width, height) = (small.width(), small.height());
    let depth = Raster::from_fn(width, height, |x, y| {
        let (value, around) = (small[(x, y)], mean[(x, y)].max(1e-4));
        let share = if dark {
            (around - value) / around
        } else {
            (value - around) / around
        };
        share - depth
    })
    .expect("the depths are the size of the picture");
    let field = Field::from_values(depth);
    let regions = Regions::of(&field);
    let most = (MOST_SQUARE_SHARE * f64::from(width) * f64::from(height)) as u64;
    let scale = f64::from(step);
    let mut squares = Vec::new();
    for (label, region) in regions.regions.iter().enumerate() {
        if !region.ink || region.on_edge || region.pixels < LEAST_SQUARE_PX || region.pixels > most
        {
            continue;
        }
        // Its outline: the outer edges of the first and the last of its
        // pixels in every row.
        let mut outline = Vec::new();
        for y in region.min_y..=region.max_y {
            let mut ends: Option<(u32, u32)> = None;
            for x in region.min_x..=region.max_x {
                if regions.label(x, y) == label as u32 {
                    ends = Some((ends.map_or(x, |(first, _)| first), x));
                }
            }
            if let Some((first, last)) = ends {
                for (x, y) in [(first, y), (last + 1, y), (first, y + 1), (last + 1, y + 1)] {
                    outline.push(Point::new(f64::from(x) * scale, f64::from(y) * scale));
                }
            }
        }
        let Some(quad) = four_corners(&convex_hull(outline)) else {
            continue;
        };
        let area = area_of(&quad).abs();
        let covered = region.pixels as f64 * scale * scale;
        let sides = (0..4).map(|index| quad[index].distance(quad[(index + 1) % 4]));
        let (shortest, longest) = sides.fold((f64::INFINITY, 0.0f64), |(low, high), side| {
            (low.min(side), high.max(side))
        });
        if area <= 0.0
            || covered < LEAST_SQUARE_FILL * area
            || shortest < LEAST_SQUARE_SIDES * longest
        {
            continue;
        }
        let middle = (quad[0] + quad[1] + quad[2] + quad[3]) * 0.25;
        squares.push(Square { middle, area });
    }
    // The largest first, and the first of equals by where it is, so that
    // the answer does not depend on the order regions were met in.
    squares.sort_by(|a, b| {
        b.area
            .total_cmp(&a.area)
            .then(a.middle.y.total_cmp(&b.middle.y))
            .then(a.middle.x.total_cmp(&b.middle.x))
    });
    squares.truncate(MOST_SQUARES);
    squares
}

// ---- The four

/// Four squares taken for the card's, and the map they fix.
struct Match {
    /// The card's corner squares, clockwise from the larger.
    squares: [Square; 4],
    /// From the card, in millimetres, to the photograph.
    projection: Projection,
    /// The share of the places checked that looked as they should.
    agreement: f64,
    /// The light the solid places and the bare ones have in the photo.
    solid: f64,
    bare: f64,
}

impl Match {
    /// The card's corners where the map puts them.
    fn projection_corners(&self, card: &MarkedCard) -> Corners {
        card.corners().map(|corner| self.projection.apply(corner))
    }
}

/// The projective map that takes `from` to `to`, four points each, both
/// running clockwise with no corner pointing inwards.
fn through(from: &Corners, to: &Corners) -> Option<Projection> {
    let onto_from = Projection::rectangle_to(1.0, 1.0, from).ok()?;
    let onto_to = Projection::rectangle_to(1.0, 1.0, to).ok()?;
    Some(onto_from.inverse().then(&onto_to))
}

/// The best four of `squares` for `card`, if any agree well enough.
fn matched(
    light: &LinearImage,
    card: &MarkedCard,
    squares: &[Square],
    dark: bool,
) -> Option<Match> {
    let (width, height) = (card.size_mm.width.get(), card.size_mm.height.get());
    let (first, other) = (card.first_corner_mm, card.corner_mm);
    let size_ratio = (first * first) / (other * other);
    // From the middle of the first square to the middles of its neighbours.
    let across = width - first / 2.0 - other / 2.0;
    let down = height - first / 2.0 - other / 2.0;
    let wanted_aspect = across / down;
    let middles = card.middles();

    let mut best: Option<Match> = None;
    for (big_index, big) in squares.iter().enumerate() {
        let expected = big.area / size_ratio;
        let smaller: Vec<usize> = (0..squares.len())
            .filter(|&index| {
                index != big_index
                    && squares[index].area >= expected / SIZE_SLACK
                    && squares[index].area <= expected * SIZE_SLACK
            })
            .collect();
        for &right in &smaller {
            for &below in &smaller {
                if right == below {
                    continue;
                }
                let (to_right, to_below) = (
                    squares[right].middle - big.middle,
                    squares[below].middle - big.middle,
                );
                // Clockwise as drawn: the top runs to the right of the left
                // side, whichever way the card is turned.
                if to_right.cross(to_below) <= 0.0 {
                    continue;
                }
                let aspect = to_right.length() / to_below.length();
                if !(wanted_aspect / 2.0..=wanted_aspect * 2.0).contains(&aspect) {
                    continue;
                }
                // Far enough apart to be a card and not a cluster.
                let side = libm::sqrt(big.area);
                if to_right.length() < 3.0 * side || to_below.length() < 3.0 * side {
                    continue;
                }
                for &last in &smaller {
                    if last == right || last == below {
                        continue;
                    }
                    // Between the other two as seen from the first, and
                    // no nearer than the further of them: under any
                    // slant, the corner opposite is.
                    let to_last = squares[last].middle - big.middle;
                    if to_right.cross(to_last) <= 0.0
                        || to_last.cross(to_below) <= 0.0
                        || to_last.length() < to_right.length().max(to_below.length())
                    {
                        continue;
                    }
                    let four = [*big, squares[right], squares[last], squares[below]];
                    let seen = four.map(|square| square.middle);
                    let Some(projection) = through(&middles, &seen) else {
                        continue;
                    };
                    let Some(found) = checked(light, card, four, projection, dark) else {
                        continue;
                    };
                    if best
                        .as_ref()
                        .is_none_or(|best| found.agreement > best.agreement)
                    {
                        best = Some(found);
                    }
                }
            }
        }
    }
    best.filter(|best| best.agreement >= LEAST_AGREEMENT)
}

/// Checks four squares taken for the card's against everything else the
/// card is known to have. Returns `None` if they cannot be the card's.
fn checked(
    light: &LinearImage,
    card: &MarkedCard,
    squares: [Square; 4],
    projection: Projection,
    dark: bool,
) -> Option<Match> {
    // Each square the size the map makes it.
    for (found, place) in squares.iter().zip(card.squares()) {
        let seen = corners_of(&place).map(|corner| projection.apply(corner));
        let expected = area_of(&seen).abs();
        if !(expected / 2.0..=expected * 2.0).contains(&found.area) {
            return None;
        }
    }
    let tones = |places: &mut dyn Iterator<Item = Place>| -> Vec<f64> {
        let mut tones = Vec::new();
        for place in places {
            for row in 0..CHECKS {
                for column in 0..CHECKS {
                    // The middle three fifths of the place.
                    let at = |index: usize| 0.2 + 0.6 * (index as f64 + 0.5) / CHECKS as f64;
                    let point = Point::new(
                        place.x + at(column) * place.width,
                        place.y + at(row) * place.height,
                    );
                    if let Some(value) = sample(light, projection.apply(point)) {
                        tones.push(f64::from(value));
                    }
                }
            }
        }
        tones
    };
    let solid = tones(&mut card.solid_mm.iter().copied().chain(card.squares()));
    let bare = tones(&mut card.bare_mm.iter().copied());
    if solid.is_empty() || bare.is_empty() {
        return None;
    }
    let (solid_tone, bare_tone) = (median(&solid), median(&bare));
    let lighter = solid_tone.max(bare_tone);
    let marked_darker = solid_tone < bare_tone;
    if marked_darker != dark
        || lighter <= 0.0
        || (bare_tone - solid_tone).abs() < LEAST_CONTRAST * lighter
    {
        return None;
    }
    let nearer_solid = |value: &f64| (value - solid_tone).abs() < (value - bare_tone).abs();
    let agreeing = solid.iter().filter(|value| nearer_solid(value)).count()
        + bare.iter().filter(|value| !nearer_solid(value)).count();
    Some(Match {
        squares,
        projection,
        agreement: agreeing as f64 / (solid.len() + bare.len()) as f64,
        solid: solid_tone,
        bare: bare_tone,
    })
}

/// The corners of a place, clockwise from its top-left.
fn corners_of(place: &Place) -> Corners {
    [
        Point::new(place.x, place.y),
        Point::new(place.x + place.width, place.y),
        Point::new(place.x + place.width, place.y + place.height),
        Point::new(place.x, place.y + place.height),
    ]
}

/// The middle value of `values`, which is not empty.
fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[sorted.len() / 2]
}

// ---- The sides, measured

/// The card's corners as its sides measure in the photograph, starting from
/// `rough` corners: the sides run along the outer edges of the corner
/// squares. Returns `None` if any side cannot be found, or if the measured
/// corners are not near the rough ones.
fn measured(
    light: &LinearImage,
    card: &MarkedCard,
    found: &Match,
    rough: &Corners,
) -> Option<Corners> {
    let contrast = f64::from((encode(found.bare as f32) - encode(found.solid as f32)).abs());
    // How far the squares reach into the card, in the photograph: the
    // edge is looked for no further in, so that the inside of the profile
    // is still the square.
    let smallest = found
        .squares
        .iter()
        .map(|square| libm::sqrt(square.area))
        .fold(f64::INFINITY, f64::min);
    let reach = (0.4 * smallest).clamp(1.5, 40.0);
    // Beyond a square may be the desk, not bare material, and the desk may
    // be nearer the mark's tone: an edge a quarter of the card's own
    // contrast is taken (`crossings` asks for half of what it is given).
    let least = contrast / 2.0;
    let first = sides_through(light, card, rough, reach, least)?;
    let corners = sides_through(light, card, &first, reach.min(4.0), least)?;
    let near = corners
        .iter()
        .zip(rough)
        .all(|(corner, rough)| corner.distance(*rough) <= 0.5 * smallest);
    let convex = (0..4).all(|index| {
        turn_of(
            corners[index],
            corners[(index + 1) % 4],
            corners[(index + 2) % 4],
        ) > 0.0
    });
    (near && convex).then_some(corners)
}

/// The corners where the card's four sides, measured along the outer edges
/// of its corner squares from where `corners` put them, cross.
fn sides_through(
    light: &LinearImage,
    card: &MarkedCard,
    corners: &Corners,
    reach: f64,
    contrast: f64,
) -> Option<Corners> {
    let (width, height) = (card.size_mm.width.get(), card.size_mm.height.get());
    let projection = Projection::rectangle_to(width, height, corners).ok()?;
    let on_card = card.corners();
    // The side of the square at each corner of the card.
    let sizes = [
        card.first_corner_mm,
        card.corner_mm,
        card.corner_mm,
        card.corner_mm,
    ];
    let mut sides = Vec::with_capacity(4);
    for index in 0..4 {
        let (start, end) = (on_card[index], on_card[(index + 1) % 4]);
        let along_mm = (end - start) * (1.0 / start.distance(end));
        let (from, to) = (projection.apply(start), projection.apply(end));
        let along = (to - from) * (1.0 / from.distance(to));
        // The material beyond the card is on the left of someone walking
        // the side.
        let outward = Point::new(along.y, -along.x);
        // Along the middle three fifths of the outer edge of the square at
        // each end of the side.
        let mut bases = Vec::with_capacity(2 * EDGE_POINTS);
        for (corner, toward, size) in [
            (start, along_mm, sizes[index]),
            (end, along_mm * -1.0, sizes[(index + 1) % 4]),
        ] {
            for point in 0..EDGE_POINTS {
                let t = 0.2 + 0.6 * (point as f64 + 0.5) / EDGE_POINTS as f64;
                bases.push(projection.apply(corner + toward * (t * size)));
            }
        }
        // On the scale the file stores the picture in, as a page's sides
        // are measured (`crate::page`).
        let edge = crossings(
            |at| sample(light, at).map(encode),
            bases.into_iter(),
            outward,
            reach,
            contrast,
        );
        if (edge.len() as f64) < LEAST_FOUND * (2 * EDGE_POINTS) as f64 {
            return None;
        }
        sides.push(fitted_line(edge)?);
    }
    let mut found = *corners;
    for (index, corner) in found.iter_mut().enumerate() {
        *corner = sides[(index + 3) % 4].meet(&sides[index])?;
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Ink;
    use ember_core::raster::Picture;
    use ember_fixtures::paper::{
        Homography, Lighting, Shot, busy_desk, photograph, photograph_over,
    };
    use ember_fixtures::render::Plane;

    /// Pixels per millimetre the card is drawn at.
    const PX_PER_MM: f64 = 10.0;

    /// The material round the card, in millimetres.
    const MARGIN_MM: f64 = 15.0;

    /// A card laid out as a ramp card is: corner squares, a row of patches
    /// with bare material between them and solid bars above and below, and
    /// a second row like it.
    fn card() -> MarkedCard {
        let mut solid_mm = Vec::new();
        let mut bare_mm = Vec::new();
        for top in [8.0, 27.0] {
            solid_mm.push(Place {
                x: 6.0,
                y: top,
                width: 54.0,
                height: 2.0,
            });
            solid_mm.push(Place {
                x: 6.0,
                y: top + 10.0,
                width: 54.0,
                height: 2.0,
            });
            for column in 0..7 {
                let x = 6.0 + 8.0 * f64::from(column);
                bare_mm.push(Place {
                    x,
                    y: top + 3.0,
                    width: 2.0,
                    height: 6.0,
                });
            }
        }
        MarkedCard {
            size_mm: Size::new(66.0, 50.0),
            first_corner_mm: 4.0,
            corner_mm: 2.5,
            solid_mm,
            bare_mm,
        }
    }

    /// The patches between the bare places: greys from nothing to solid.
    fn patches() -> Vec<(Place, f64)> {
        let mut patches = Vec::new();
        for (row, top) in [8.0, 27.0].into_iter().enumerate() {
            for column in 0..6 {
                let x = 8.5 + 8.0 * f64::from(column);
                let cover = f64::from(column + 6 * row as u32) / 11.0;
                patches.push((
                    Place {
                        x,
                        y: top + 3.0,
                        width: 5.0,
                        height: 6.0,
                    },
                    cover,
                ));
            }
        }
        patches
    }

    /// The piece of material with the card burned on it, as coverage: 1
    /// where it is marked.
    fn material(card: &MarkedCard) -> Plane {
        let (width, height) = (card.size_mm.width.get(), card.size_mm.height.get());
        let size = |mm: f64| ((mm + 2.0 * MARGIN_MM) * PX_PER_MM) as u32;
        let solid: Vec<Place> = card
            .solid_mm
            .iter()
            .copied()
            .chain(card.squares())
            .collect();
        let patches = patches();
        Plane::from_fn(size(width), size(height), |x, y| {
            let at = Point::new(
                (f64::from(x) + 0.5) / PX_PER_MM - MARGIN_MM,
                (f64::from(y) + 0.5) / PX_PER_MM - MARGIN_MM,
            );
            let inside = |place: &Place| {
                at.x >= place.x
                    && at.x < place.x + place.width
                    && at.y >= place.y
                    && at.y < place.y + place.height
            };
            if solid.iter().any(inside) {
                1.0
            } else {
                patches
                    .iter()
                    .find(|(place, _)| inside(place))
                    .map_or(0.0, |(_, cover)| *cover)
            }
        })
        .unwrap()
    }

    fn shot(corners: [Point; 4]) -> Shot {
        Shot {
            width: 1600,
            height: 1200,
            paper: 0.75,
            ink: 0.12,
            desk: 0.3,
            lighting: Lighting::EVEN,
            blur_passes: 1,
            noise: 0.01,
            corners: Some(corners),
            seed: 3,
        }
    }

    /// Where the card's corners are in a photo of the material taken with
    /// `corners`: the truth a guess is held to.
    fn truth(card: &MarkedCard, material: &Plane, corners: [Point; 4]) -> Corners {
        let to_photo = Homography::rectangle_to_quad(
            f64::from(material.width()),
            f64::from(material.height()),
            corners,
        )
        .unwrap();
        card.corners().map(|corner| {
            to_photo.apply(Point::new(
                (corner.x + MARGIN_MM) * PX_PER_MM,
                (corner.y + MARGIN_MM) * PX_PER_MM,
            ))
        })
    }

    /// Finds the card in a photo of it, and holds the corners found to the
    /// truth: measured, and within `within` pixels.
    fn finds(photo: ember_core::raster::GrayImage, card: &MarkedCard, truth: Corners, within: f64) {
        let source = Source::new(&Picture::Gray8(photo), Ink::Dark);
        let found = find_card(&source, card).expect("the card is found");
        assert!(found.measured, "the sides were not measured: {found:?}");
        for (index, (corner, truth)) in found.corners.iter().zip(truth).enumerate() {
            assert!(
                corner.distance(truth) <= within,
                "corner {index}: found {corner:?}, truly {truth:?}"
            );
        }
    }

    const SLANTED: [Point; 4] = [
        Point::new(380.0, 210.0),
        Point::new(1250.0, 160.0),
        Point::new(1340.0, 1000.0),
        Point::new(300.0, 1060.0),
    ];

    #[test]
    fn a_card_seen_nearly_square_on_is_found_to_a_fraction_of_a_pixel() {
        let card = card();
        let material = material(&card);
        let corners = [
            Point::new(300.0, 200.0),
            Point::new(1300.0, 210.0),
            Point::new(1290.0, 1040.0),
            Point::new(310.0, 1030.0),
        ];
        let photo = photograph(&material, &shot(corners)).unwrap();
        finds(photo, &card, truth(&card, &material, corners), 0.6);
    }

    #[test]
    fn a_card_photographed_at_an_angle_is_found() {
        let card = card();
        let material = material(&card);
        let photo = photograph(&material, &shot(SLANTED)).unwrap();
        finds(photo, &card, truth(&card, &material, SLANTED), 1.0);
        // Far more slanted: one end of the card half the length of the other.
        let steep = [
            Point::new(500.0, 300.0),
            Point::new(1100.0, 330.0),
            Point::new(1500.0, 1150.0),
            Point::new(100.0, 1120.0),
        ];
        let photo = photograph(&material, &shot(steep)).unwrap();
        finds(photo, &card, truth(&card, &material, steep), 1.5);
    }

    #[test]
    fn a_card_in_uneven_light_is_found() {
        let card = card();
        let material = material(&card);
        let mut shadowed = shot(SLANTED);
        shadowed.lighting = Lighting {
            near: 1.0,
            far: 0.3,
            direction: Point::new(1.0, 0.4),
            vignette: 0.35,
        };
        let photo = photograph(&material, &shadowed).unwrap();
        finds(photo, &card, truth(&card, &material, SLANTED), 1.0);
    }

    #[test]
    fn a_card_turned_any_way_is_found_with_its_larger_square_first() {
        let card = card();
        let material = material(&card);
        // A quarter turn, half a turn and three quarters, as the photo has
        // the material: its corners taken from another of the slanted ones.
        for turn in 1..4 {
            let mut corners = SLANTED;
            corners.rotate_left(turn);
            let photo = photograph(&material, &shot(corners)).unwrap();
            finds(photo, &card, truth(&card, &material, corners), 1.0);
        }
        // And an eighth of a turn, upright in no way at all.
        let (sin, cos) = libm::sincos(std::f64::consts::FRAC_PI_4 * 0.9);
        let middle = Point::new(800.0, 600.0);
        let turned = [
            (-480.0, -400.0),
            (480.0, -400.0),
            (480.0, 400.0),
            (-480.0, 400.0),
        ]
        .map(|(x, y)| middle + Point::new(x * cos - y * sin, x * sin + y * cos) * 0.9);
        let photo = photograph(&material, &shot(turned)).unwrap();
        finds(photo, &card, truth(&card, &material, turned), 1.0);
    }

    #[test]
    fn a_card_on_a_busy_desk_is_found() {
        let card = card();
        let material = material(&card);
        let mut corners = SLANTED;
        // Smaller in the photo, with more desk round it.
        for corner in &mut corners {
            *corner = Point::new(800.0, 600.0) + (*corner - Point::new(800.0, 600.0)) * 0.7;
        }
        for seed in [1, 2, 3] {
            let desk = busy_desk(1600, 1200, seed).unwrap();
            let photo = photograph_over(&material, &shot(corners), &desk).unwrap();
            finds(photo, &card, truth(&card, &material, corners), 1.0);
        }
    }

    #[test]
    fn a_card_cut_flush_to_its_corners_on_a_darker_desk_is_found() {
        let card = card();
        let material = material(&card);
        // The material cut away right up to the card's corners.
        let margin = (MARGIN_MM * PX_PER_MM) as u32;
        let cut = Plane::from_fn(
            material.width() - 2 * margin,
            material.height() - 2 * margin,
            |x, y| material[(x + margin, y + margin)],
        )
        .unwrap();
        // The desk is darker than the material, but far lighter than a mark.
        let mut flush = shot(SLANTED);
        flush.desk = 0.3;
        let photo = photograph(&cut, &flush).unwrap();
        finds(photo, &card, SLANTED, 1.0);
    }

    #[test]
    fn a_card_on_a_material_that_burns_light_is_found() {
        let card = card();
        let material = material(&card);
        let mut slate = shot(SLANTED);
        (slate.paper, slate.ink, slate.desk) = (0.12, 0.7, 0.4);
        let photo = photograph(&material, &slate).unwrap();
        finds(photo, &card, truth(&card, &material, SLANTED), 1.0);
    }

    #[test]
    fn no_card_is_found_where_there_is_none_or_a_corner_is_missing() {
        let card = card();
        // A busy desk and nothing on it.
        let desk = busy_desk(1600, 1200, 4).unwrap();
        let empty = Plane::from_fn(1600, 1200, |x, y| desk[(x, y)]).unwrap();
        let photo = photograph(
            &empty,
            &Shot {
                corners: None,
                ..shot(SLANTED)
            },
        )
        .unwrap();
        assert_eq!(
            find_card(&Source::new(&Picture::Gray8(photo), Ink::Dark), &card),
            None
        );
        // The card with its bottom-right square off the photo.
        let material = material(&card);
        let off = SLANTED.map(|corner| corner + Point::new(500.0, 250.0));
        let cut = truth(&card, &material, off)[2];
        assert!(
            cut.x > 1620.0 || cut.y > 1220.0,
            "{cut:?} is not off the photo"
        );
        let photo = photograph(&material, &shot(off)).unwrap();
        assert_eq!(
            find_card(&Source::new(&Picture::Gray8(photo), Ink::Dark), &card),
            None
        );
        // A card description that cannot be looked for.
        let photo = photograph(&material, &shot(SLANTED)).unwrap();
        let source = Source::new(&Picture::Gray8(photo), Ink::Dark);
        assert_eq!(
            find_card(
                &source,
                &MarkedCard {
                    bare_mm: Vec::new(),
                    ..card.clone()
                }
            ),
            None
        );
        assert_eq!(
            find_card(
                &source,
                &MarkedCard {
                    first_corner_mm: 2.5,
                    ..card
                }
            ),
            None
        );
    }

    #[test]
    fn maps_compose_and_the_squares_middles_fix_the_card() {
        let card = card();
        let seen = [
            Point::new(10.0, 20.0),
            Point::new(300.0, 30.0),
            Point::new(320.0, 260.0),
            Point::new(5.0, 240.0),
        ];
        let map = through(&card.middles(), &seen).unwrap();
        for (middle, seen) in card.middles().iter().zip(seen) {
            assert!(map.apply(*middle).distance(seen) < 1e-9);
        }
        // Inside out, there is no map.
        let mut backwards = seen;
        backwards.reverse();
        assert!(through(&card.middles(), &backwards).is_none());
    }
}
