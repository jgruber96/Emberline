//! The page in a photograph: finding its four corners, and redrawing it as
//! if it had been photographed from straight above (brief section 4.1,
//! "perspective correction").
//!
//! A drawing photographed with a phone is seldom square to the camera: the
//! page is a slanted quadrilateral with the desk showing round it, and the
//! drawing on it is squeezed the same way. Two steps put that right:
//!
//! - [`straighten`] takes the four corners of the page and redraws what
//!   lies between them as a rectangle. The corners are a person's to pick;
//! - [`find_page`] is the first guess at them, for a light page on a darker
//!   desk or the other way round.
//!
//! # How a page is straightened
//!
//! A flat page seen at an angle goes through a projective map, which four
//! pairs of points fix. The map from the rectangle to the corners is built
//! by the closed form in Heckbert, "Fundamentals of Texture Mapping and
//! Image Warping" (1989), and every pixel of the rectangle is looked up
//! through it in the photograph, in linear light, blended from the four
//! pixels around the place it lands.
//!
//! # How a page is found
//!
//! 1. The picture is divided into its lighter and its darker part (Otsu).
//!    The part that shows on most of the picture's border is the desk; the
//!    largest connected area of the other is the page.
//! 2. The page's outline is reduced to its convex hull (Andrew, "Another
//!    efficient algorithm for convex hulls in two dimensions", 1979), and
//!    the hull to the four corners that keep most of its area.
//! 3. Each side is then measured in the photograph itself: at points along
//!    it, the place where the lightness passes half-way from page to desk is
//!    found to a fraction of a pixel, a straight line is fitted to those
//!    places, and the corners are put where neighbouring lines cross. The
//!    blurred or rounded corner of a real page does not move them.
//!
//! No page is reported unless all four sides are found that way, so a
//! photograph that the page fills, or one with a shadow and no desk, gives
//! none, and a person picks the corners.
//!
//! # What it does not know
//!
//! Four corners do not say how long the page was, only what shape it has in
//! the photograph. [`page_size`] takes the shape from the lengths of the
//! sides as they appear, which is right for a page seen nearly straight on
//! and a tenth out for one seen well from the side; give it the page's true
//! shape when it is known (a sheet of A4, say).

use ember_core::error::{Error, Problems, Result};
use ember_core::geometry::PixelSize;
use ember_core::raster::{LinearImage, Raster};
use ember_core::vector::Point;

use crate::field::Field;
use crate::geom::{Line, best_line, unit};
use crate::region::Regions;
use crate::source::{Lightness, Source};
use crate::threshold::otsu;

/// The four corners of a page in a picture, in pixels from the picture's
/// top-left corner: the page's top-left, top-right, bottom-right and
/// bottom-left, in that order. A pixel is a square one unit wide, so the
/// middle of the first pixel is at `(0.5, 0.5)`.
pub type Corners = [Point; 4];

/// The corners of a page that fills a picture of `size`.
pub fn whole_picture(size: PixelSize) -> Corners {
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    [
        Point::new(0.0, 0.0),
        Point::new(width, 0.0),
        Point::new(width, height),
        Point::new(0.0, height),
    ]
}

/// Twice the area of the triangle `a`, `b`, `c`: positive when the three
/// run clockwise as drawn, with `y` down.
pub(crate) fn turn_of(a: Point, b: Point, c: Point) -> f64 {
    (b - a).cross(c - b)
}

/// Whether `corners` are four corners of a page in the order asked for:
/// finite, running clockwise as drawn, and turning the same way at each.
fn check_corners(corners: &Corners, problems: &mut Problems) {
    if !corners.iter().all(|corner| corner.is_finite()) {
        problems.add("corners", "every corner must be a pair of numbers");
        return;
    }
    let convex = (0..4).all(|index| {
        turn_of(
            corners[index],
            corners[(index + 1) % 4],
            corners[(index + 2) % 4],
        ) > 0.0
    });
    problems.require(
        convex,
        "corners",
        "must be the four corners of the page in the order top-left, top-right, bottom-right, \
         bottom-left, with no corner pointing inwards",
    );
}

/// A projective map between two planes: what a flat page goes through when
/// it is photographed at an angle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projection {
    /// The 3 by 3 matrix, row by row: `(x, y)` goes to
    /// `(m0 x + m1 y + m2, m3 x + m4 y + m5) / (m6 x + m7 y + m8)`.
    m: [f64; 9],
}

impl Projection {
    /// The map that takes the rectangle from `(0, 0)` to `(width, height)`
    /// onto `corners`.
    pub fn rectangle_to(width: f64, height: f64, corners: &Corners) -> Result<Self> {
        let mut problems = Problems::new();
        problems.require_positive("width", width);
        problems.require_positive("height", height);
        check_corners(corners, &mut problems);
        problems.finish("projection")?;

        // Heckbert's closed form for the unit square, section 2.2.3.
        let [p0, p1, p2, p3] = *corners;
        let (d1, d2, sum) = (p1 - p2, p3 - p2, p0 - p1 + p2 - p3);
        // Not zero: the corners turn the same way at each.
        let denominator = d1.cross(d2);
        let g = sum.cross(d2) / denominator;
        let h = d1.cross(sum) / denominator;
        Ok(Self {
            m: [
                (p1.x - p0.x + g * p1.x) / width,
                (p3.x - p0.x + h * p3.x) / height,
                p0.x,
                (p1.y - p0.y + g * p1.y) / width,
                (p3.y - p0.y + h * p3.y) / height,
                p0.y,
                g / width,
                h / height,
                1.0,
            ],
        })
    }

    /// Where `point` lands.
    pub fn apply(&self, point: Point) -> Point {
        let m = &self.m;
        let w = m[6] * point.x + m[7] * point.y + m[8];
        Point::new(
            (m[0] * point.x + m[1] * point.y + m[2]) / w,
            (m[3] * point.x + m[4] * point.y + m[5]) / w,
        )
    }

    /// This map and then `after`: one map that takes a point where this one
    /// does, and on to where `after` takes that.
    pub fn then(&self, after: &Projection) -> Projection {
        let (a, b) = (&after.m, &self.m);
        let mut m = [0.0; 9];
        for row in 0..3 {
            for column in 0..3 {
                m[row * 3 + column] = (0..3).map(|k| a[row * 3 + k] * b[k * 3 + column]).sum();
            }
        }
        Projection { m }
    }

    /// The map that undoes this one.
    pub fn inverse(&self) -> Projection {
        let m = &self.m;
        // The adjugate: a projective map is the same map at any scale, so
        // there is no need to divide by the determinant.
        Projection {
            m: [
                m[4] * m[8] - m[5] * m[7],
                m[2] * m[7] - m[1] * m[8],
                m[1] * m[5] - m[2] * m[4],
                m[5] * m[6] - m[3] * m[8],
                m[0] * m[8] - m[2] * m[6],
                m[2] * m[3] - m[0] * m[5],
                m[3] * m[7] - m[4] * m[6],
                m[1] * m[6] - m[0] * m[7],
                m[0] * m[4] - m[1] * m[3],
            ],
        }
    }
}

/// The largest side a straightened page is given, in pixels.
pub const MAX_PAGE_PX: u32 = 16_384;

/// The size in pixels to straighten a page to, so that nothing the
/// photograph shows of it is lost: as wide as the longer of its top and
/// bottom sides appear, and as high as the longer of its left and right.
///
/// `shape` is the page's true width divided by its height, when that is
/// known; the size is then the smallest of that shape that is no smaller
/// either way. Without it the shape is as the sides appear, which is only
/// right for a page seen nearly straight on (see the [module](self)).
pub fn page_size(corners: &Corners, shape: Option<f64>) -> Result<PixelSize> {
    let mut problems = Problems::new();
    check_corners(corners, &mut problems);
    if let Some(shape) = shape {
        problems.require_positive("shape", shape);
    }
    problems.finish("page")?;
    let [top_left, top_right, bottom_right, bottom_left] = *corners;
    let mut width = top_left
        .distance(top_right)
        .max(bottom_left.distance(bottom_right));
    let mut height = top_left
        .distance(bottom_left)
        .max(top_right.distance(bottom_right));
    if let Some(shape) = shape {
        width = width.max(height * shape);
        height = width / shape;
    }
    let pixels = |length: f64| (length.round().max(1.0)).min(f64::from(MAX_PAGE_PX)) as u32;
    Ok(PixelSize::new(pixels(width), pixels(height)))
}

/// The most samples taken along each side of a pixel when a page is made
/// smaller than it appears in the photograph.
const MAX_SAMPLES: u32 = 4;

/// Redraws the page whose corners in `source` are `corners` as a picture of
/// `size` pixels: the page as if photographed from straight above.
///
/// What lies outside the photograph, where a corner of the page was out of
/// frame, comes out as bare background. Flatten the result, not the
/// photograph ([`crate::flatten`]): the desk is then gone.
pub fn straighten(source: &Source, corners: &Corners, size: PixelSize) -> Result<Source> {
    let mut problems = Problems::new();
    problems.require(
        (1..=MAX_PAGE_PX).contains(&size.width) && (1..=MAX_PAGE_PX).contains(&size.height),
        "size",
        format!("each side must be from 1 to {MAX_PAGE_PX} pixels"),
    );
    check_corners(corners, &mut problems);
    problems.finish("straighten")?;
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let to_photo = Projection::rectangle_to(width, height, corners)?;

    // Where the page is drawn smaller than it appears, each pixel covers
    // several of the photograph's and is the mean of as many samples.
    let [top_left, top_right, bottom_right, bottom_left] = *corners;
    let across = top_left
        .distance(top_right)
        .max(bottom_left.distance(bottom_right))
        / width;
    let down = top_left
        .distance(bottom_left)
        .max(top_right.distance(bottom_right))
        / height;
    let samples = (across.max(down).ceil() as u32).clamp(1, MAX_SAMPLES);
    let offsets: Vec<f64> = (0..samples)
        .map(|index| (f64::from(index) + 0.5) / f64::from(samples))
        .collect();
    let share = 1.0 / f64::from(samples * samples);

    let light = source.light();
    let background = source.ink().background() as f32;
    let straight: LinearImage = Raster::from_fn(size.width, size.height, |x, y| {
        let mut sum = 0.0f64;
        for oy in &offsets {
            for ox in &offsets {
                let at = to_photo.apply(Point::new(f64::from(x) + ox, f64::from(y) + oy));
                sum += f64::from(sample(light, at).unwrap_or(background));
            }
        }
        (sum * share) as f32
    })?;
    Ok(Source::from_light(straight, source.ink()))
}

/// `source` with a margin of `margin_px` pixels all round made bare
/// background.
///
/// The outermost pixels of a straightened page are part page and part desk,
/// because the photograph's own pixels along the page's edge are, and a
/// sheet of paper often throws a line of shadow there besides. Left in,
/// they trace as a frame round the drawing. Two pixels is enough for a
/// photograph in focus.
pub fn trimmed(source: &Source, margin_px: u32) -> Source {
    let (width, height) = (source.width(), source.height());
    let background = source.ink().background() as f32;
    let mut light = source.light().clone();
    for y in 0..height {
        let in_margin_row = y < margin_px || y + margin_px >= height;
        for (x, value) in (0u32..).zip(light.row_mut(y)) {
            if in_margin_row || x < margin_px || x + margin_px >= width {
                *value = background;
            }
        }
    }
    Source::from_light(light, source.ink())
}

/// The value of `plane` at the point `at`, blended from the four pixels
/// around it, or `None` if the point is off the picture.
pub(crate) fn sample(plane: &Raster<f32>, at: Point) -> Option<f32> {
    let (width, height) = (f64::from(plane.width()), f64::from(plane.height()));
    // Written as "is it on the picture" so that a point that is not a
    // number is off it.
    let on_picture = at.x >= 0.0 && at.y >= 0.0 && at.x <= width && at.y <= height;
    if !on_picture {
        return None;
    }
    // Pixel centres are at half-integers; the outermost half pixel repeats
    // its edge.
    let fx = (at.x - 0.5).clamp(0.0, width - 1.0);
    let fy = (at.y - 0.5).clamp(0.0, height - 1.0);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = ((fx - x0) as f32, (fy - y0) as f32);
    let (x0, y0) = (x0 as u32, y0 as u32);
    let x1 = (x0 + 1).min(plane.width() - 1);
    let y1 = (y0 + 1).min(plane.height() - 1);
    let top = plane[(x0, y0)] + (plane[(x1, y0)] - plane[(x0, y0)]) * tx;
    let bottom = plane[(x0, y1)] + (plane[(x1, y1)] - plane[(x0, y1)]) * tx;
    Some(top + (bottom - top) * ty)
}

// ---- Finding the page

/// A first guess at where the page is in a photograph.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageGuess {
    /// The corners of the page.
    pub corners: Corners,
    /// How much of the photograph the page takes up, from 0 to 1.
    pub share: f64,
}

/// A page is looked for in a copy of the photograph no larger than this on
/// its longer side, and then measured in the photograph itself.
const SEARCH_PX: u32 = 800;

/// The least of the photograph a page takes up. Anything smaller is more
/// likely a part of the drawing.
const LEAST_SHARE: f64 = 0.1;

/// The least of its four-cornered outline a page fills. A shape that fills
/// less is not a quadrilateral.
const LEAST_FILL: f64 = 0.85;

/// Looks for a page in `source`: a light sheet on a darker desk, or a dark
/// one on a lighter. Returns `None` if nothing in the picture has four
/// straight sides with the desk showing along each, which is so when the
/// page fills the photograph.
pub fn find_page(source: &Source) -> Option<PageGuess> {
    let lightness = source.lightness();
    let (width, height) = (lightness.width(), lightness.height());
    let step = width.max(height).div_ceil(SEARCH_PX).max(1);
    let small = reduced(&lightness, step);

    // The desk is the part most of the border shows.
    let level = otsu(&small) as f32;
    let (small_width, small_height) = (small.width(), small.height());
    let (mut light, mut border) = (0u32, 0u32);
    for y in 0..small_height {
        for x in 0..small_width {
            if x == 0 || y == 0 || x + 1 == small_width || y + 1 == small_height {
                border += 1;
                light += u32::from(small[(x, y)] > level);
            }
        }
    }
    let page_is_light = light * 2 <= border;

    // The largest area of the other part, as the regions of a field in
    // which the page's side is the ink.
    let field = Field::from_values(small.map(|&value| {
        if page_is_light {
            value - level
        } else {
            level - value
        }
    }));
    let regions = Regions::of(&field);
    let (label, region) = regions
        .regions
        .iter()
        .enumerate()
        .filter(|(_, region)| region.ink)
        .max_by_key(|(index, region)| (region.pixels, std::cmp::Reverse(*index)))?;
    let label = label as u32;
    if (region.pixels as f64) < LEAST_SHARE * f64::from(small_width) * f64::from(small_height) {
        return None;
    }

    // Its outline: the first and the last of its pixels in every row. What
    // lies between them is the page, drawing and all: a stroke of ink is a
    // hole in the region, and so is whatever a closed stroke encloses.
    let scale = f64::from(step);
    let mut outline = Vec::new();
    let mut covered = 0.0;
    for y in region.min_y..=region.max_y {
        let mut ends: Option<(u32, u32)> = None;
        for x in region.min_x..=region.max_x {
            if regions.label(x, y) == label {
                ends = Some((ends.map_or(x, |(first, _)| first), x));
            }
        }
        if let Some((first, last)) = ends {
            let middle = (f64::from(y) + 0.5) * scale;
            outline.push(Point::new((f64::from(first) + 0.5) * scale, middle));
            outline.push(Point::new((f64::from(last) + 0.5) * scale, middle));
            covered += f64::from(last - first + 1) * scale * scale;
        }
    }
    let rough = four_corners(&convex_hull(outline))?;
    if covered < LEAST_FILL * area_of(&rough) {
        return None;
    }

    // The sides, measured in the photograph: first from the rough corners,
    // which are a pixel or two of the small copy inside the page, and again
    // from where that puts them.
    let (page_tone, desk_tone) = tones(&small, level, page_is_light);
    let contrast = (page_tone - desk_tone).abs();
    let reach = 2.0 * f64::from(step) + 4.0;
    let first = measured(&lightness, &rough, reach, contrast)?;
    let corners = measured(&lightness, &first, 4.0, contrast)?;

    let share = area_of(&corners) / (f64::from(width) * f64::from(height));
    let convex = (0..4).all(|index| {
        turn_of(
            corners[index],
            corners[(index + 1) % 4],
            corners[(index + 2) % 4],
        ) > 0.0
    });
    (convex && share >= LEAST_SHARE).then_some(PageGuess { corners, share })
}

/// `lightness` with every `step` by `step` pixels made one: their mean.
pub(crate) fn reduced(lightness: &Lightness, step: u32) -> Lightness {
    if step == 1 {
        return lightness.clone();
    }
    let (width, height) = (lightness.width(), lightness.height());
    let (small_width, small_height) = (width.div_ceil(step), height.div_ceil(step));
    Raster::from_fn(small_width, small_height, |x, y| {
        let (mut sum, mut count) = (0.0f32, 0.0f32);
        for row in (y * step)..((y + 1) * step).min(height) {
            let from = (x * step) as usize;
            let to = ((x + 1) * step).min(width) as usize;
            for &value in &lightness.row(row)[from..to] {
                sum += value;
                count += 1.0;
            }
        }
        sum / count
    })
    .expect("a reduced picture has at least one pixel")
}

/// The mean lightness of the page's part of a picture and of the desk's.
fn tones(lightness: &Lightness, level: f32, page_is_light: bool) -> (f64, f64) {
    let (mut light, mut lights, mut dark, mut darks) = (0.0f64, 0u64, 0.0f64, 0u64);
    for &value in lightness.as_slice() {
        if value > level {
            light += f64::from(value);
            lights += 1;
        } else {
            dark += f64::from(value);
            darks += 1;
        }
    }
    let light = light / lights.max(1) as f64;
    let dark = dark / darks.max(1) as f64;
    if page_is_light {
        (light, dark)
    } else {
        (dark, light)
    }
}

/// The convex hull of `points`, running clockwise as drawn, with no three
/// of its points in a line (Andrew's monotone chain).
pub(crate) fn convex_hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let mut hull: Vec<Point> = Vec::with_capacity(points.len() + 1);
    let chain = |hull: &mut Vec<Point>, point: Point, floor: usize| {
        while hull.len() >= floor + 2
            && turn_of(hull[hull.len() - 2], hull[hull.len() - 1], point) <= 0.0
        {
            hull.pop();
        }
        hull.push(point);
    };
    // Left to right along the top (the lesser `y`), then back along the
    // bottom: clockwise as drawn.
    for &point in &points {
        chain(&mut hull, point, 0);
    }
    let floor = hull.len() - 1;
    for &point in points.iter().rev().skip(1) {
        chain(&mut hull, point, floor);
    }
    hull.pop();
    hull
}

/// The area inside `corners`, which run clockwise.
pub(crate) fn area_of(corners: &[Point]) -> f64 {
    crate::contour::signed_area(corners)
}

/// The four corners of a convex outline that is roughly four-sided,
/// starting from the one nearest the picture's top-left corner and running
/// clockwise.
///
/// The point furthest from the outline's middle is a corner, and the point
/// furthest from that one is the corner opposite. The other two are the
/// points furthest from the line between them, one on each side.
pub(crate) fn four_corners(hull: &[Point]) -> Option<Corners> {
    if hull.len() < 4 {
        return None;
    }
    let mut middle = Point::ZERO;
    for &point in hull {
        middle = middle + point;
    }
    middle = middle * (1.0 / hull.len() as f64);
    // The first of equals, so that the answer does not depend on how the
    // search is written.
    let furthest = |measure: &dyn Fn(Point) -> f64| {
        let mut best = 0;
        for (index, &point) in hull.iter().enumerate() {
            if measure(point) > measure(hull[best]) {
                best = index;
            }
        }
        best
    };
    let first = furthest(&|point| point.distance(middle));
    let opposite = furthest(&|point| point.distance(hull[first]));
    let diagonal = hull[opposite] - hull[first];
    let right = furthest(&|point| diagonal.cross(point - hull[first]));
    let left = furthest(&|point| -diagonal.cross(point - hull[first]));
    let mut found = [first, opposite, right, left];
    // In the hull's own order, which is clockwise.
    found.sort_unstable();
    if found.windows(2).any(|pair| pair[0] == pair[1]) {
        return None;
    }
    let mut points = found.map(|index| hull[index]);
    let start = (0..4)
        .min_by(|&a, &b| (points[a].x + points[a].y).total_cmp(&(points[b].x + points[b].y)))
        .expect("there are four points");
    points.rotate_left(start);
    Some(points)
}

/// The corners of a page as its sides measure in the photograph, starting
/// from `rough` corners that are within `reach` pixels of the truth.
/// Returns `None` if any side cannot be found.
fn measured(lightness: &Lightness, rough: &Corners, reach: f64, contrast: f64) -> Option<Corners> {
    let mut sides = [Line {
        origin: Point::ZERO,
        dir: Point::new(1.0, 0.0),
    }; 4];
    for (index, side) in sides.iter_mut().enumerate() {
        *side = side_of(
            lightness,
            rough[index],
            rough[(index + 1) % 4],
            reach,
            contrast,
        )?;
    }
    let mut corners = *rough;
    for (index, corner) in corners.iter_mut().enumerate() {
        // A corner is where the side that ends there meets the one that
        // begins there.
        *corner = sides[(index + 3) % 4].meet(&sides[index])?;
    }
    Some(corners)
}

/// The least of a side's samples that must find the edge for the side to
/// count as found.
const LEAST_FOUND: f64 = 0.5;

/// The line of one side of a page, from `from` to `to` with the page on its
/// right: fitted to the places along it where the lightness passes half-way
/// from page to desk.
fn side_of(
    lightness: &Lightness,
    from: Point,
    to: Point,
    reach: f64,
    contrast: f64,
) -> Option<Line> {
    let length = from.distance(to);
    let along = unit(to - from);
    // The desk is on the left of someone walking the side.
    let outward = Point::new(along.y, -along.x);
    // Every other pixel of the side's middle four fifths, where no corner
    // is near, and at most a few hundred of them.
    let count = ((0.8 * length / 2.0) as usize).clamp(8, 400);
    let bases = (0..count).map(|index| {
        let t = 0.1 + 0.8 * (index as f64 + 0.5) / count as f64;
        from + along * (t * length)
    });
    let edge = crossings(|at| sample(lightness, at), bases, outward, reach, contrast);
    if (edge.len() as f64) < LEAST_FOUND * count as f64 {
        return None;
    }
    fitted_line(edge)
}

/// Where an edge between two tones crosses each of the lines through
/// `bases` along `outward`, from the inside (where `outward` comes from)
/// to the outside: the place within `reach` pixels of the base where the
/// lightness passes half-way between the two ends of the line, found to a
/// fraction of a pixel. A line whose ends differ by less than half of
/// `contrast`, or that runs off the picture, finds nothing.
pub(crate) fn crossings(
    lightness: impl Fn(Point) -> Option<f32>,
    bases: impl Iterator<Item = Point>,
    outward: Point,
    reach: f64,
    contrast: f64,
) -> Vec<Point> {
    let steps = reach.ceil() as i32;
    let mut profile = vec![0.0f32; 2 * steps as usize + 1];
    let mut edge = Vec::new();
    'samples: for base in bases {
        for (slot, offset) in profile.iter_mut().zip(-steps..=steps) {
            match lightness(base + outward * f64::from(offset)) {
                Some(value) => *slot = value,
                // The line runs off the photograph here.
                None => continue 'samples,
            }
        }
        let last = profile.len() - 1;
        let inside = f64::from(profile[0] + profile[1]) / 2.0;
        let outside = f64::from(profile[last] + profile[last - 1]) / 2.0;
        // Half the contrast of the two sides, at least: less is a shadow
        // or a line of the drawing, not the edge looked for.
        if (inside - outside).abs() < 0.5 * contrast {
            continue;
        }
        let half_way = (inside + outside) / 2.0;
        let on_the_inside = |value: f32| (f64::from(value) - half_way) * (inside - outside) > 0.0;
        let crossing = (0..last)
            .find(|&step| on_the_inside(profile[step]) && !on_the_inside(profile[step + 1]));
        if let Some(step) = crossing {
            let (inside, outside) = (f64::from(profile[step]), f64::from(profile[step + 1]));
            let fraction = (inside - half_way) / (inside - outside);
            let offset = f64::from(step as i32 - steps) + fraction;
            edge.push(base + outward * offset);
        }
    }
    edge
}

/// The straight line through `edge`, fitted again without the few points
/// that lie well off it: a stroke of the drawing that reaches the page's
/// edge, or a crease.
pub(crate) fn fitted_line(mut edge: Vec<Point>) -> Option<Line> {
    let line = best_line(&edge)?;
    let mut offsets: Vec<f64> = edge.iter().map(|&point| line.offset(point).abs()).collect();
    offsets.sort_by(f64::total_cmp);
    let allowed = (3.0 * offsets[offsets.len() / 2]).max(0.5);
    edge.retain(|&point| line.offset(point).abs() <= allowed);
    best_line(&edge)
}

/// The corners of a page as text for a person: `(x, y)` four times, to a
/// tenth of a pixel.
pub fn describe(corners: &Corners) -> String {
    let each: Vec<String> = corners
        .iter()
        .map(|corner| format!("({:.1}, {:.1})", corner.x, corner.y))
        .collect();
    each.join(", ")
}

/// Reads the corners of a page from eight numbers: `x` and `y` for the
/// top-left, top-right, bottom-right and bottom-left corner, in pixels.
pub fn corners_from(numbers: &[f64]) -> Result<Corners> {
    if numbers.len() != 8 {
        return Err(Error::invalid(
            "page",
            "corners",
            format!(
                "four corners are eight numbers, x and y for each; {} were given",
                numbers.len()
            ),
        ));
    }
    let corner = |index: usize| Point::new(numbers[2 * index], numbers[2 * index + 1]);
    let corners = [corner(0), corner(1), corner(2), corner(3)];
    let mut problems = Problems::new();
    check_corners(&corners, &mut problems);
    problems.finish("page")?;
    Ok(corners)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Ink;
    use ember_core::raster::Picture;

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    const SLANTED: Corners = [
        Point::new(40.0, 30.0),
        Point::new(280.0, 10.0),
        Point::new(300.0, 220.0),
        Point::new(20.0, 200.0),
    ];

    #[test]
    fn a_projection_takes_the_rectangle_to_the_corners_and_back() {
        let map = Projection::rectangle_to(200.0, 100.0, &SLANTED).unwrap();
        let rectangle = [
            pt(0.0, 0.0),
            pt(200.0, 0.0),
            pt(200.0, 100.0),
            pt(0.0, 100.0),
        ];
        for (corner, target) in rectangle.into_iter().zip(SLANTED) {
            assert!(map.apply(corner).distance(target) < 1e-9, "{corner:?}");
        }
        let back = map.inverse();
        for (x, y) in [(0.0, 0.0), (37.5, 81.0), (100.0, 50.0), (199.0, 3.0)] {
            let point = pt(x, y);
            assert!(back.apply(map.apply(point)).distance(point) < 1e-9);
        }
        // A true perspective does not keep the middle in the middle.
        let middle = map.apply(pt(100.0, 50.0));
        assert!(middle.distance(pt(160.0, 115.0)) > 1.0, "{middle:?}");
        // A parallelogram does.
        let sheared = [
            pt(10.0, 10.0),
            pt(110.0, 20.0),
            pt(130.0, 80.0),
            pt(30.0, 70.0),
        ];
        let map = Projection::rectangle_to(50.0, 25.0, &sheared).unwrap();
        assert!(map.apply(pt(25.0, 12.5)).distance(pt(70.0, 45.0)) < 1e-9);
    }

    #[test]
    fn corners_are_checked() {
        let field = |corners: Corners| {
            let error = Projection::rectangle_to(10.0, 10.0, &corners).unwrap_err();
            error.problems()[0].field.clone()
        };
        // In a line.
        let line = [pt(0.0, 0.0), pt(10.0, 0.0), pt(20.0, 0.0), pt(30.0, 0.0)];
        assert_eq!(field(line), "corners");
        // The wrong way round.
        let mut reversed = SLANTED;
        reversed.reverse();
        assert_eq!(field(reversed), "corners");
        // Crossed, and with a corner pointing inwards.
        let crossed = [SLANTED[0], SLANTED[2], SLANTED[1], SLANTED[3]];
        assert_eq!(field(crossed), "corners");
        let dented = [SLANTED[0], SLANTED[1], pt(100.0, 60.0), SLANTED[3]];
        assert_eq!(field(dented), "corners");
        let mut broken = SLANTED;
        broken[2] = pt(f64::NAN, 1.0);
        assert_eq!(field(broken), "corners");
        let error = Projection::rectangle_to(0.0, 10.0, &SLANTED).unwrap_err();
        assert_eq!(error.problems()[0].field, "width");

        assert_eq!(
            corners_from(&[40.0, 30.0, 280.0, 10.0, 300.0, 220.0, 20.0, 200.0]).unwrap(),
            SLANTED
        );
        assert!(corners_from(&[1.0, 2.0, 3.0]).is_err());
        assert!(corners_from(&[0.0; 8]).is_err());
        assert_eq!(
            describe(&SLANTED),
            "(40.0, 30.0), (280.0, 10.0), (300.0, 220.0), (20.0, 200.0)"
        );
    }

    #[test]
    fn a_page_is_sized_by_its_longer_sides() {
        let upright = whole_picture(PixelSize::new(480, 360));
        assert_eq!(page_size(&upright, None).unwrap(), PixelSize::new(480, 360));
        // The slanted page: its bottom is longer than its top and its
        // right side longer than its left.
        let size = page_size(&SLANTED, None).unwrap();
        assert_eq!(size, PixelSize::new(281, 211));
        // Known to be twice as wide as high: no smaller either way.
        assert_eq!(
            page_size(&SLANTED, Some(2.0)).unwrap(),
            PixelSize::new(422, 211)
        );
        assert_eq!(
            page_size(&SLANTED, Some(1.0)).unwrap(),
            PixelSize::new(281, 281)
        );
        assert!(page_size(&SLANTED, Some(0.0)).is_err());
        let huge = whole_picture(PixelSize::new(40_000, 100));
        assert_eq!(page_size(&huge, None).unwrap().width, MAX_PAGE_PX);
    }

    /// A page with a grid of dark squares on it, photographed so that its
    /// corners land at `corners`, on a desk: sixteen samples a pixel,
    /// blended as a file stores them, which is the scale edges are looked
    /// for on. `negative` makes it a dark page on a light desk.
    fn photographed(corners: &Corners, size: PixelSize, negative: bool) -> Source {
        const PAPER: f64 = 230.0;
        const DESK: f64 = 60.0;
        const SQUARE: f64 = 30.0;
        let to_page = Projection::rectangle_to(200.0, 100.0, corners)
            .unwrap()
            .inverse();
        let image = Raster::from_fn(size.width, size.height, |x, y| {
            let mut sum = 0.0f64;
            for oy in 0..4 {
                for ox in 0..4 {
                    let at = pt(
                        f64::from(x) + (f64::from(ox) + 0.5) / 4.0,
                        f64::from(y) + (f64::from(oy) + 0.5) / 4.0,
                    );
                    let on_page = to_page.apply(at);
                    let inside =
                        (0.0..=200.0).contains(&on_page.x) && (0.0..=100.0).contains(&on_page.y);
                    sum += if !inside {
                        DESK
                    } else if on_page.x % 40.0 > 30.0 && on_page.y % 40.0 > 30.0 {
                        SQUARE
                    } else {
                        PAPER
                    };
                }
            }
            let code = (sum / 16.0).round() as u8;
            if negative { 255 - code } else { code }
        })
        .unwrap();
        let ink = if negative { Ink::Light } else { Ink::Dark };
        Source::new(&Picture::Gray8(image), ink)
    }

    #[test]
    fn a_page_that_fills_the_picture_is_straightened_to_itself() {
        let photo = photographed(&SLANTED, PixelSize::new(320, 240), false);
        let whole = whole_picture(photo.size());
        let same = straighten(&photo, &whole, photo.size()).unwrap();
        assert!(same == photo, "the picture was changed");
        assert_eq!(same.ink(), Ink::Dark);
    }

    #[test]
    fn a_slanted_page_comes_back_square() {
        let photo = photographed(&SLANTED, PixelSize::new(320, 240), false);
        let page = straighten(&photo, &SLANTED, PixelSize::new(200, 100)).unwrap();
        assert_eq!(page.size(), PixelSize::new(200, 100));
        let light = page.light();
        // The squares of the grid are where they were drawn, and square:
        // dark from 30 to 40 and from 70 to 80 each way, paper between.
        for (x, y, dark) in [
            (35u32, 35u32, true),
            (75, 35, true),
            (195, 75, true),
            (35, 15, false),
            (55, 35, false),
            (100, 50, false),
            (3, 3, false),
            (196, 96, false),
        ] {
            let value = light[(x, y)];
            assert_eq!(value < 0.4, dark, "({x}, {y}) is {value}");
        }
        // No desk shows: the first row of the page is paper, a little darkened
        // at most where a pixel of the photograph held both (and its two
        // end pixels, at the corners, more).
        for x in 2..198 {
            assert!(light[(x, 0)] > 0.45 && light[(x, 20)] > 0.7, "{x}");
        }
        // An edge of a square is where it was drawn: paper two columns
        // before it, ink two columns after.
        let (before, after) = (light[(28, 35)], light[(31, 35)]);
        assert!(before > 0.7 && after < 0.1, "{before} {after}");
    }

    #[test]
    fn a_page_drawn_smaller_is_the_mean_of_what_it_covers() {
        // A fine chessboard of single pixels, drawn at a quarter the size:
        // every pixel covers eight dark and eight light, and comes out
        // mid-way, not one or the other.
        let board = Raster::from_fn(64, 64, |x, y| ((x + y) % 2) as f32).unwrap();
        let source = Source::from_light(board, Ink::Dark);
        let whole = whole_picture(source.size());
        let small = straighten(&source, &whole, PixelSize::new(16, 16)).unwrap();
        for &value in small.light().as_slice() {
            assert!((value - 0.5).abs() < 1e-6, "{value}");
        }
    }

    #[test]
    fn what_was_out_of_frame_comes_out_as_background() {
        let source = Source::from_light(Raster::new(40, 40, 0.3f32).unwrap(), Ink::Dark);
        let beyond = [
            pt(-20.0, 0.0),
            pt(40.0, 0.0),
            pt(40.0, 40.0),
            pt(-20.0, 40.0),
        ];
        let page = straighten(&source, &beyond, PixelSize::new(60, 40)).unwrap();
        assert_eq!(page.light()[(5, 20)], 1.0);
        assert!((page.light()[(40, 20)] - 0.3).abs() < 1e-6);
        let light = Source::from_light(Raster::new(40, 40, 0.3f32).unwrap(), Ink::Light);
        let page = straighten(&light, &beyond, PixelSize::new(60, 40)).unwrap();
        assert_eq!(page.light()[(5, 20)], 0.0);

        let error = straighten(&source, &beyond, PixelSize::new(0, 40)).unwrap_err();
        assert_eq!(error.problems()[0].field, "size");
    }

    #[test]
    fn a_trimmed_page_has_a_margin_of_background() {
        let grey = Raster::new(8, 6, 0.3f32).unwrap();
        let page = trimmed(&Source::from_light(grey.clone(), Ink::Dark), 2);
        for y in 0..6 {
            for x in 0..8 {
                let inside = (2..6).contains(&x) && (2..4).contains(&y);
                let expected = if inside { 0.3 } else { 1.0 };
                assert_eq!(page.light()[(x, y)], expected, "({x}, {y})");
            }
        }
        // Light artwork has a dark background; no margin changes nothing;
        // a margin wider than the picture leaves only background.
        let light = Source::from_light(grey, Ink::Light);
        assert_eq!(trimmed(&light, 1).light()[(0, 3)], 0.0);
        assert!(trimmed(&light, 0) == light);
        assert!(
            trimmed(&light, 9)
                .light()
                .as_slice()
                .iter()
                .all(|&v| v == 0.0)
        );
    }

    fn worst(found: &Corners, truth: &Corners) -> f64 {
        found
            .iter()
            .zip(truth)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0, f64::max)
    }

    #[test]
    fn a_light_page_on_a_dark_desk_is_found() {
        let photo = photographed(&SLANTED, PixelSize::new(320, 240), false);
        let guess = find_page(&photo).expect("there is a page");
        let error = worst(&guess.corners, &SLANTED);
        assert!(
            error < 0.1,
            "a corner is {error:.3} px out: {:?}",
            guess.corners
        );
        assert!((guess.share - 0.643).abs() < 0.002, "{}", guess.share);
    }

    #[test]
    fn a_dark_page_on_a_light_desk_is_found() {
        // A slate on a white table, with chalk squares: the same picture in
        // the negative.
        let negative = photographed(&SLANTED, PixelSize::new(320, 240), true);
        let guess = find_page(&negative).expect("there is a page");
        let error = worst(&guess.corners, &SLANTED);
        assert!(error < 0.1, "a corner is {error:.3} px out");
    }

    #[test]
    fn a_page_in_a_large_photograph_is_found_as_closely() {
        // Five times the size: the page is looked for in a smaller copy and
        // measured in the photograph itself.
        let corners = SLANTED.map(|corner| corner * 5.0);
        let photo = photographed(&corners, PixelSize::new(1600, 1200), false);
        let guess = find_page(&photo).expect("there is a page");
        let error = worst(&guess.corners, &corners);
        assert!(error < 0.15, "a corner is {error:.3} px out");
    }

    #[test]
    fn a_page_turned_well_round_is_found() {
        let centre = pt(160.0, 120.0);
        let turned: Corners = [
            (-100.0, -40.0),
            (100.0, -40.0),
            (100.0, 40.0),
            (-100.0, 40.0),
        ]
        .map(|(x, y): (f64, f64)| {
            // Turned 35 degrees: the sine and cosine as plain numbers.
            let (sin, cos) = (0.573_576_436_351_046, 0.819_152_044_288_991_8);
            centre + pt(x * cos - y * sin, x * sin + y * cos)
        });
        let photo = photographed(&turned, PixelSize::new(320, 240), false);
        let guess = find_page(&photo).expect("there is a page");
        let error = worst(&guess.corners, &turned);
        assert!(
            error < 0.1,
            "a corner is {error:.3} px out: {:?}",
            guess.corners
        );
    }

    #[test]
    fn no_page_is_found_where_there_is_none() {
        // The page fills the photograph: nothing but its drawing is dark.
        let whole = whole_picture(PixelSize::new(320, 240));
        let filled = photographed(&whole, PixelSize::new(320, 240), false);
        assert_eq!(find_page(&filled), None);
        // One flat tone.
        let flat = Source::from_light(Raster::new(64, 64, 0.5f32).unwrap(), Ink::Dark);
        assert_eq!(find_page(&flat), None);
        // A round table top: light on dark, and no four sides.
        let disc = Raster::from_fn(200, 200, |x, y| {
            let (dx, dy) = (f64::from(x) - 99.5, f64::from(y) - 99.5);
            if dx * dx + dy * dy < 70.0 * 70.0 {
                0.8
            } else {
                0.1
            }
        })
        .unwrap();
        assert_eq!(find_page(&Source::from_light(disc, Ink::Dark)), None);
        // A page with a shadow across it and no desk: the shadow's edge is
        // no edge of a page.
        let shadow = Raster::from_fn(200, 200, |x, _| if x < 90 { 0.8 } else { 0.3 }).unwrap();
        assert_eq!(find_page(&Source::from_light(shadow, Ink::Dark)), None);
    }

    #[test]
    fn a_hull_runs_clockwise_and_keeps_only_its_corners() {
        let points = vec![
            pt(0.0, 0.0),
            pt(5.0, 0.0),
            pt(10.0, 0.0),
            pt(10.0, 10.0),
            pt(0.0, 10.0),
            pt(5.0, 5.0),
            pt(2.0, 7.0),
            pt(10.0, 0.0),
        ];
        let hull = convex_hull(points);
        assert_eq!(
            hull,
            [pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0), pt(0.0, 10.0)]
        );
        assert_eq!(area_of(&hull), 100.0);
        assert_eq!(convex_hull(vec![pt(1.0, 1.0), pt(2.0, 2.0)]).len(), 2);

        // A square with its corners cut off a little: the four corners kept
        // are the ones at the ends of its long sides.
        let cut = [
            pt(1.0, 0.0),
            pt(9.0, 0.0),
            pt(10.0, 1.0),
            pt(10.0, 9.0),
            pt(9.0, 10.0),
            pt(1.0, 10.0),
            pt(0.0, 9.0),
            pt(0.0, 1.0),
        ];
        let corners = four_corners(&cut).unwrap();
        assert!(area_of(&corners) > 80.0, "{corners:?}");
        assert!(corners[0].x + corners[0].y <= 1.0);
        assert!(turn_of(corners[0], corners[1], corners[2]) > 0.0);
        assert_eq!(four_corners(&cut[..3]), None);
    }
}
