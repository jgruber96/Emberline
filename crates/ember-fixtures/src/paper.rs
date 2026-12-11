//! Synthetic "photographed paper": a drawing on a sheet, as a phone camera
//! would see it.
//!
//! Hand drawings reach Emberline as photos, with a shadow across the page,
//! sensor noise, soft focus and often a slant. [`photograph`] puts a clean
//! drawing through all of that, in a repeatable way, so tracing can be tested
//! against input that is hard in the same ways without any real photo in the
//! repository.

use ember_core::error::{Error, Result};
use ember_core::raster::GrayImage;
use ember_core::vector::Point;

use crate::render::{Plane, quantize};
use crate::rng::Rng;

/// A projective map between two planes: what a flat page goes through when it
/// is photographed at an angle.
///
/// Built from where the four corners of a rectangle land, by the closed form
/// in Paul Heckbert's "Fundamentals of Texture Mapping and Image Warping"
/// (1989).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Homography {
    /// The 3 by 3 matrix, row by row; a point `(x, y)` maps to
    /// `(m0 x + m1 y + m2, m3 x + m4 y + m5) / (m6 x + m7 y + m8)`.
    m: [f64; 9],
}

impl Homography {
    /// The map that sends the rectangle from `(0, 0)` to `(width, height)`
    /// onto the quadrilateral `corners`, given in the order top-left,
    /// top-right, bottom-right, bottom-left.
    ///
    /// Fails if the corners do not form a proper quadrilateral (three of them
    /// in a line, say).
    pub fn rectangle_to_quad(width: f64, height: f64, corners: [Point; 4]) -> Result<Self> {
        let [p0, p1, p2, p3] = corners;
        let d1 = p1 - p2;
        let d2 = p3 - p2;
        let d3 = p0 - p1 + p2 - p3;
        let denominator = d1.cross(d2);
        let usable = width.is_finite()
            && height.is_finite()
            && width > 0.0
            && height > 0.0
            && corners.iter().all(|corner| corner.is_finite())
            && denominator != 0.0;
        if !usable {
            return Err(Error::invalid(
                "homography",
                "corners",
                "the four corners must form a quadrilateral and the rectangle must have a size",
            ));
        }
        let g = d3.cross(d2) / denominator;
        let h = d1.cross(d3) / denominator;
        // Unit square to quad, then scaled so the rectangle is the source.
        let unit = [
            p1.x - p0.x + g * p1.x,
            p3.x - p0.x + h * p3.x,
            p0.x,
            p1.y - p0.y + g * p1.y,
            p3.y - p0.y + h * p3.y,
            p0.y,
            g,
            h,
            1.0,
        ];
        let m = [
            unit[0] / width,
            unit[1] / height,
            unit[2],
            unit[3] / width,
            unit[4] / height,
            unit[5],
            unit[6] / width,
            unit[7] / height,
            unit[8],
        ];
        Ok(Self { m })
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

    /// The map that undoes this one.
    pub fn inverse(&self) -> Homography {
        let m = &self.m;
        // The adjugate; a projective map is unchanged by an overall scale,
        // so there is no need to divide by the determinant.
        Homography {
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

/// How the light falls across the photo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lighting {
    /// Brightness at the corner the light comes from (1 is full).
    pub near: f64,
    /// Brightness at the opposite corner, in shadow.
    pub far: f64,
    /// The direction the light falls off in, as a vector in image space; it
    /// need not be unit length. `(1, 1)` darkens towards the bottom-right.
    pub direction: Point,
    /// How much the corners darken on top of that, as a lens does: 0 for not
    /// at all, 0.3 for a strong vignette.
    pub vignette: f64,
}

impl Lighting {
    /// Even light: nothing is changed.
    pub const EVEN: Lighting = Lighting {
        near: 1.0,
        far: 1.0,
        direction: Point::new(1.0, 0.0),
        vignette: 0.0,
    };

    /// The brightness at `(x, y)` of an image `width` by `height`.
    fn at(&self, x: f64, y: f64, width: f64, height: f64) -> f64 {
        // How far along the fall-off direction, from 0 at the brightest
        // corner to 1 at the darkest.
        let extent = self.direction.x.abs() * width + self.direction.y.abs() * height;
        let along = if extent == 0.0 {
            0.0
        } else {
            let from_x = if self.direction.x >= 0.0 {
                x
            } else {
                width - x
            };
            let from_y = if self.direction.y >= 0.0 {
                y
            } else {
                height - y
            };
            (self.direction.x.abs() * from_x + self.direction.y.abs() * from_y) / extent
        };
        let (dx, dy) = (2.0 * x / width - 1.0, 2.0 * y / height - 1.0);
        let corner = (dx * dx + dy * dy) / 2.0;
        (self.near + (self.far - self.near) * along) * (1.0 - self.vignette * corner)
    }
}

/// Everything about a simulated photograph of a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    /// Width of the photo in pixels.
    pub width: u32,
    /// Height of the photo in pixels.
    pub height: u32,
    /// Tone of the bare paper, 0 black to 1 white.
    pub paper: f64,
    /// Tone of the pen or pencil line.
    pub ink: f64,
    /// Tone of the desk around the page, seen only when `corners` is set.
    pub desk: f64,
    /// How the light falls.
    pub lighting: Lighting,
    /// Soft focus: how many times a small blur is applied. 0 for none.
    pub blur_passes: u32,
    /// Standard deviation of the sensor noise, on the 0 to 1 tone scale.
    pub noise: f64,
    /// Where the page's corners land in the photo (top-left, top-right,
    /// bottom-right, bottom-left), for a page photographed at an angle.
    /// `None` when the page fills the photo exactly.
    pub corners: Option<[Point; 4]>,
    /// Seed for the noise.
    pub seed: u64,
}

/// Photographs a page.
///
/// `page` is the drawing on the flat page as coverage: 1 where there is ink,
/// 0 where there is bare paper. The result is the photo, as an 8-bit grey
/// image, after perspective, lighting, soft focus and noise, in that order.
///
/// Without `corners` the page must be the same size as the photo.
pub fn photograph(page: &Plane, shot: &Shot) -> Result<GrayImage> {
    take(page, shot, &|_, _| shot.desk)
}

/// Photographs a page lying on a desk that is not one even tone: `desk` is
/// its tone at every pixel of the photo, before the light falls on it, and
/// must be the size of the photo. `shot.desk` is not used. Everything else
/// is as [`photograph`] does it.
pub fn photograph_over(page: &Plane, shot: &Shot, desk: &Plane) -> Result<GrayImage> {
    if (desk.width(), desk.height()) != (shot.width, shot.height) {
        return Err(Error::invalid(
            "shot",
            "desk",
            format!(
                "the desk must be the size of the photo, {} x {} px; it is {}",
                shot.width,
                shot.height,
                desk.size()
            ),
        ));
    }
    take(page, shot, &|x, y| desk[(x, y)])
}

/// A cluttered desk to photograph a page on, `width` by `height` pixels:
/// the grain of wood in two tones, and over it things left lying about,
/// some light and some as dark as ink, square ones among them. The same
/// `seed` draws the same desk.
pub fn busy_desk(width: u32, height: u32, seed: u64) -> Result<Plane> {
    let mut rng = Rng::new(seed);
    let (w, h) = (f64::from(width), f64::from(height));
    // The grain: bands across the desk that wander a little.
    let period = rng.range(0.03, 0.06) * w.max(h);
    let phase = rng.range(0.0, 1.0);
    let mut desk = Plane::from_fn(width, height, |x, y| {
        let (x, y) = (f64::from(x), f64::from(y));
        let wander = 0.15 * period * crate::math::sin_cos(y / (0.37 * period)).0;
        let along = (x + wander) / period + phase;
        let band = along - along.floor();
        if band < 0.35 { 0.42 } else { 0.55 }
    })?;
    // Things on it: rectangles and discs of every tone, from about a tenth
    // of the desk's shorter side down to a fiftieth.
    let shorter = w.min(h);
    for _ in 0..40 {
        let size = rng.range(0.02, 0.1) * shorter;
        let (cx, cy) = (rng.range(0.0, w), rng.range(0.0, h));
        let tone = if rng.uniform() < 0.5 {
            rng.range(0.02, 0.15)
        } else {
            rng.range(0.6, 0.95)
        };
        let shape = rng.uniform();
        let (half_w, half_h) = if shape < 0.4 {
            // A square.
            (size / 2.0, size / 2.0)
        } else {
            (size / 2.0, rng.range(0.3, 1.5) * size / 2.0)
        };
        let disc = shape > 0.8;
        let from_y = (cy - half_h).max(0.0) as u32;
        let to_y = ((cy + half_h).ceil().max(0.0) as u32).min(height);
        let from_x = (cx - half_w).max(0.0) as u32;
        let to_x = ((cx + half_w).ceil().max(0.0) as u32).min(width);
        for y in from_y..to_y {
            for x in from_x..to_x {
                let (dx, dy) = (
                    (f64::from(x) + 0.5 - cx) / half_w,
                    (f64::from(y) + 0.5 - cy) / half_h,
                );
                if !disc || dx * dx + dy * dy <= 1.0 {
                    desk[(x, y)] = tone;
                }
            }
        }
    }
    Ok(desk)
}

/// Takes the photograph: `desk` is the desk's tone at a pixel of the photo.
fn take(page: &Plane, shot: &Shot, desk: &dyn Fn(u32, u32) -> f64) -> Result<GrayImage> {
    let (width, height) = (shot.width, shot.height);
    let mut photo = match shot.corners {
        None => {
            if (page.width(), page.height()) != (width, height) {
                return Err(Error::invalid(
                    "shot",
                    "corners",
                    format!(
                        "a page of {} must be the size of the photo, {width} x {height} px, \
                         unless its corners are given",
                        page.size()
                    ),
                ));
            }
            page.map(|&cover| shot.paper * (1.0 - cover) + shot.ink * cover)
        }
        Some(corners) => {
            let to_photo = Homography::rectangle_to_quad(
                f64::from(page.width()),
                f64::from(page.height()),
                corners,
            )?;
            let to_page = to_photo.inverse();
            Plane::from_fn(width, height, |x, y| {
                // Four samples a pixel soften the edge of the page.
                let mut sum = 0.0;
                for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let on_page = to_page.apply(Point::new(f64::from(x) + ox, f64::from(y) + oy));
                    sum += match sample(page, on_page) {
                        Some(cover) => shot.paper * (1.0 - cover) + shot.ink * cover,
                        None => desk(x, y),
                    };
                }
                sum / 4.0
            })?
        }
    };

    let (w, h) = (f64::from(width), f64::from(height));
    for y in 0..height {
        for (x, value) in (0u32..).zip(photo.row_mut(y)) {
            *value *= shot
                .lighting
                .at(f64::from(x) + 0.5, f64::from(y) + 0.5, w, h);
        }
    }

    for _ in 0..shot.blur_passes {
        photo = blur(&photo);
    }

    let mut rng = Rng::new(shot.seed);
    Ok(photo.map(|&value| quantize(value + shot.noise * rng.normal())))
}

/// The coverage of `page` at the point `at` (in page pixels), blended from
/// the four nearest pixels, or `None` if the point is off the page.
fn sample(page: &Plane, at: Point) -> Option<f64> {
    let (width, height) = (f64::from(page.width()), f64::from(page.height()));
    // Written as "is it on the page" so that a NaN is off the page.
    let on_page = at.x >= 0.0 && at.y >= 0.0 && at.x <= width && at.y <= height;
    if !on_page {
        return None;
    }
    // Pixel centres sit at half-integers; clamp so the outermost half pixel
    // repeats its edge.
    let fx = (at.x - 0.5).clamp(0.0, width - 1.0);
    let fy = (at.y - 0.5).clamp(0.0, height - 1.0);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let (x0, y0) = (x0 as u32, y0 as u32);
    let x1 = (x0 + 1).min(page.width() - 1);
    let y1 = (y0 + 1).min(page.height() - 1);
    let top = page[(x0, y0)] * (1.0 - tx) + page[(x1, y0)] * tx;
    let bottom = page[(x0, y1)] * (1.0 - tx) + page[(x1, y1)] * tx;
    Some(top * (1.0 - ty) + bottom * ty)
}

/// One pass of a small soft-focus blur: each pixel becomes the 1-2-1 weighted
/// mean of itself and its neighbours, along rows and then columns. Edges
/// repeat.
fn blur(plane: &Plane) -> Plane {
    let (width, height) = (plane.width(), plane.height());
    let across = Plane::from_fn(width, height, |x, y| {
        let left = plane[(x.saturating_sub(1), y)];
        let right = plane[((x + 1).min(width - 1), y)];
        (left + 2.0 * plane[(x, y)] + right) / 4.0
    })
    .expect("a blurred plane has the size of the plane it came from");
    Plane::from_fn(width, height, |x, y| {
        let above = across[(x, y.saturating_sub(1))];
        let below = across[(x, (y + 1).min(height - 1))];
        (above + 2.0 * across[(x, y)] + below) / 4.0
    })
    .expect("a blurred plane has the size of the plane it came from")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    const QUAD: [Point; 4] = [
        Point::new(40.0, 30.0),
        Point::new(280.0, 10.0),
        Point::new(300.0, 220.0),
        Point::new(20.0, 200.0),
    ];

    fn plain_shot(width: u32, height: u32) -> Shot {
        Shot {
            width,
            height,
            paper: 0.9,
            ink: 0.1,
            desk: 0.2,
            lighting: Lighting::EVEN,
            blur_passes: 0,
            noise: 0.0,
            corners: None,
            seed: 1,
        }
    }

    /// A page with a filled square of ink in the middle.
    fn page(width: u32, height: u32) -> Plane {
        Plane::from_fn(width, height, |x, y| {
            let inside = (width / 4..width * 3 / 4).contains(&x)
                && (height / 4..height * 3 / 4).contains(&y);
            if inside { 1.0 } else { 0.0 }
        })
        .unwrap()
    }

    #[test]
    fn homography_sends_the_corners_to_the_quad() {
        let map = Homography::rectangle_to_quad(200.0, 100.0, QUAD).unwrap();
        let corners = [
            pt(0.0, 0.0),
            pt(200.0, 0.0),
            pt(200.0, 100.0),
            pt(0.0, 100.0),
        ];
        for (corner, target) in corners.into_iter().zip(QUAD) {
            assert!(map.apply(corner).distance(target) < 1e-9, "{corner:?}");
        }
    }

    #[test]
    fn homography_inverse_undoes_it() {
        let map = Homography::rectangle_to_quad(200.0, 100.0, QUAD).unwrap();
        let back = map.inverse();
        for (x, y) in [(0.0, 0.0), (37.5, 81.0), (100.0, 50.0), (199.0, 3.0)] {
            let point = pt(x, y);
            assert!(
                back.apply(map.apply(point)).distance(point) < 1e-9,
                "{point:?}"
            );
        }
    }

    #[test]
    fn homography_of_a_parallelogram_keeps_midpoints() {
        // A sheared, moved rectangle is an affine map, which keeps the middle
        // in the middle; a true perspective does not.
        let parallelogram = [
            pt(10.0, 10.0),
            pt(110.0, 20.0),
            pt(130.0, 80.0),
            pt(30.0, 70.0),
        ];
        let map = Homography::rectangle_to_quad(50.0, 25.0, parallelogram).unwrap();
        assert!(map.apply(pt(25.0, 12.5)).distance(pt(70.0, 45.0)) < 1e-9);

        let perspective = Homography::rectangle_to_quad(200.0, 100.0, QUAD).unwrap();
        let centre_of_corners = pt(160.0, 115.0);
        assert!(
            perspective
                .apply(pt(100.0, 50.0))
                .distance(centre_of_corners)
                > 1.0
        );
    }

    #[test]
    fn homography_refuses_a_collapsed_quad() {
        let line = [pt(0.0, 0.0), pt(10.0, 0.0), pt(20.0, 0.0), pt(30.0, 0.0)];
        assert!(Homography::rectangle_to_quad(10.0, 10.0, line).is_err());
        assert!(Homography::rectangle_to_quad(0.0, 10.0, QUAD).is_err());
        let mut broken = QUAD;
        broken[2] = pt(f64::NAN, 1.0);
        assert!(Homography::rectangle_to_quad(10.0, 10.0, broken).is_err());
    }

    #[test]
    fn a_plain_shot_is_paper_and_ink() {
        let photo = photograph(&page(40, 20), &plain_shot(40, 20)).unwrap();
        assert_eq!(photo[(0, 0)], quantize(0.9));
        assert_eq!(photo[(20, 10)], quantize(0.1));
        assert_eq!((photo.width(), photo.height()), (40, 20));
    }

    #[test]
    fn a_page_of_the_wrong_size_needs_corners() {
        let error = photograph(&page(40, 20), &plain_shot(30, 20)).unwrap_err();
        assert!(
            error.to_string().contains("unless its corners are given"),
            "{error}"
        );
    }

    #[test]
    fn lighting_darkens_along_its_direction() {
        let lighting = Lighting {
            near: 1.0,
            far: 0.5,
            direction: pt(1.0, 0.0),
            vignette: 0.0,
        };
        assert_eq!(lighting.at(0.0, 5.0, 100.0, 10.0), 1.0);
        assert_eq!(lighting.at(100.0, 5.0, 100.0, 10.0), 0.5);
        assert_eq!(lighting.at(50.0, 5.0, 100.0, 10.0), 0.75);
        // The other way round, the right-hand side is the bright one.
        let reversed = Lighting {
            direction: pt(-1.0, 0.0),
            ..lighting
        };
        assert_eq!(reversed.at(100.0, 5.0, 100.0, 10.0), 1.0);
        assert_eq!(reversed.at(0.0, 5.0, 100.0, 10.0), 0.5);
        // Diagonal: darkest in the bottom-right corner.
        let diagonal = Lighting {
            direction: pt(1.0, 1.0),
            ..lighting
        };
        assert_eq!(diagonal.at(0.0, 0.0, 100.0, 10.0), 1.0);
        assert_eq!(diagonal.at(100.0, 10.0, 100.0, 10.0), 0.5);
        assert_eq!(Lighting::EVEN.at(33.0, 7.0, 100.0, 10.0), 1.0);
    }

    #[test]
    fn a_vignette_darkens_the_corners_only() {
        let lighting = Lighting {
            vignette: 0.3,
            ..Lighting::EVEN
        };
        assert_eq!(lighting.at(50.0, 5.0, 100.0, 10.0), 1.0);
        assert!((lighting.at(0.0, 0.0, 100.0, 10.0) - 0.7).abs() < 1e-12);
        assert!((lighting.at(100.0, 10.0, 100.0, 10.0) - 0.7).abs() < 1e-12);
    }

    #[test]
    fn a_shadow_shows_in_the_photo() {
        let mut shot = plain_shot(40, 20);
        shot.lighting = Lighting {
            near: 1.0,
            far: 0.5,
            direction: pt(1.0, 0.0),
            vignette: 0.0,
        };
        let photo = photograph(&page(40, 20), &shot).unwrap();
        // Bare paper on the left is much brighter than bare paper on the right.
        assert!(photo[(1, 1)] > photo[(38, 1)] + 80);
    }

    #[test]
    fn blur_softens_an_edge_and_keeps_the_mean() {
        let sharp = page(40, 20);
        let soft = blur(&sharp);
        let total = |plane: &Plane| plane.as_slice().iter().sum::<f64>();
        assert!((total(&sharp) - total(&soft)).abs() < 1e-9);
        // The pixel just inside the edge is no longer fully inked.
        assert_eq!(sharp[(10, 10)], 1.0);
        assert_eq!(soft[(10, 10)], 0.75);
        assert_eq!(soft[(9, 10)], 0.25);
        assert_eq!(soft[(20, 10)], 1.0);
    }

    #[test]
    fn noise_is_repeatable_and_of_the_asked_strength() {
        let mut shot = plain_shot(200, 100);
        shot.noise = 0.04;
        let blank = Plane::new(200, 100, 0.0).unwrap();
        // Mid-grey paper, so the noise is not clipped.
        shot.paper = 0.5;
        let photo = photograph(&blank, &shot).unwrap();
        assert_eq!(photo, photograph(&blank, &shot).unwrap());
        shot.seed = 2;
        assert_ne!(photo, photograph(&blank, &shot).unwrap());

        let count = photo.as_slice().len() as f64;
        let mean = photo.as_slice().iter().map(|&v| f64::from(v)).sum::<f64>() / count;
        let variance = photo
            .as_slice()
            .iter()
            .map(|&v| (f64::from(v) - mean) * (f64::from(v) - mean))
            .sum::<f64>()
            / count;
        assert!((mean - 127.5).abs() < 0.5, "mean {mean}");
        // 0.04 of the scale is 10.2 levels.
        assert!(
            (variance.sqrt() - 10.2).abs() < 0.4,
            "deviation {}",
            variance.sqrt()
        );
    }

    #[test]
    fn a_slanted_page_sits_on_the_desk() {
        let mut shot = plain_shot(320, 240);
        shot.corners = Some(QUAD);
        let photo = photograph(&page(200, 100), &shot).unwrap();
        // Outside the quad is desk; just inside its corners is paper.
        assert_eq!(photo[(2, 2)], quantize(0.2));
        assert_eq!(photo[(318, 238)], quantize(0.2));
        assert_eq!(photo[(50, 38)], quantize(0.9));
        // The middle of the page, where the ink square is, lands near the
        // middle of the quad.
        let centre = Homography::rectangle_to_quad(200.0, 100.0, QUAD)
            .unwrap()
            .apply(pt(100.0, 50.0));
        assert_eq!(photo[(centre.x as u32, centre.y as u32)], quantize(0.1));
    }

    #[test]
    fn sampling_blends_neighbours_and_stops_at_the_edge() {
        let plane = Plane::from_vec(2, 1, vec![0.0, 1.0]).unwrap();
        assert_eq!(sample(&plane, pt(0.5, 0.5)), Some(0.0));
        assert_eq!(sample(&plane, pt(1.5, 0.5)), Some(1.0));
        assert_eq!(sample(&plane, pt(1.0, 0.5)), Some(0.5));
        assert_eq!(sample(&plane, pt(0.0, 0.0)), Some(0.0));
        assert_eq!(sample(&plane, pt(2.0, 1.0)), Some(1.0));
        assert_eq!(sample(&plane, pt(-0.01, 0.5)), None);
        assert_eq!(sample(&plane, pt(2.01, 0.5)), None);
        assert_eq!(sample(&plane, pt(f64::NAN, 0.5)), None);
    }

    #[test]
    fn a_busy_desk_is_the_same_for_the_same_seed_and_has_dark_and_light_things_on_it() {
        let desk = busy_desk(400, 300, 7).unwrap();
        assert_eq!(desk, busy_desk(400, 300, 7).unwrap());
        assert_ne!(desk, busy_desk(400, 300, 8).unwrap());
        let values = desk.as_slice();
        // The grain is two tones between; the things are darker and lighter.
        assert!(values.iter().any(|&value| value < 0.2));
        assert!(values.iter().any(|&value| value > 0.6));
        assert!(values.iter().any(|&value| (value - 0.42).abs() < 1e-9));
        assert!(values.iter().any(|&value| (value - 0.55).abs() < 1e-9));
    }

    #[test]
    fn a_page_photographed_over_a_desk_shows_the_desk_round_it() {
        let shot = Shot {
            corners: Some(QUAD),
            ..plain_shot(320, 240)
        };
        let desk = Plane::from_fn(320, 240, |x, _| if x < 10 { 0.0 } else { 1.0 }).unwrap();
        let photo = photograph_over(&page(100, 80), &shot, &desk).unwrap();
        // Off the page: the desk as it lies there; on it, the paper.
        assert_eq!(photo[(2, 120)], quantize(0.0));
        assert_eq!(photo[(310, 230)], quantize(1.0));
        assert_eq!(photo[(160, 40)], quantize(0.9));
        // The same as a plain photograph where the desk is even.
        let even = Plane::from_fn(320, 240, |_, _| 0.2).unwrap();
        assert_eq!(
            photograph_over(&page(100, 80), &shot, &even).unwrap(),
            photograph(&page(100, 80), &shot).unwrap()
        );
        assert!(photograph_over(&page(100, 80), &shot, &busy_desk(32, 24, 1).unwrap()).is_err());
    }
}
