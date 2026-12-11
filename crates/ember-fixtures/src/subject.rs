//! Photographs with a subject whose outline is known exactly, for testing
//! subject isolation (brief section 4.2).
//!
//! Each scene is drawn at any size: a background, and over it a subject made
//! of shapes whose coverage of every pixel is kept as the truth. Three
//! scenes cover what makes a subject hard to separate:
//!
//! - [`figure`]: a standing figure in several colours in front of crowded
//!   shelves, with things of every colour on them;
//! - [`portrait`]: a head and shoulders that run off the bottom of the
//!   picture, with strands of hair a pixel or two wide standing out from
//!   the head;
//! - [`pale_dog`]: a tan animal on a carpet of nearly its own colour, under
//!   uneven light.
//!
//! The same size and seed always draw the same scene.

use ember_core::error::{Error, Result};
use ember_core::raster::{GrayImage, RgbImage};
use ember_core::vector::Point;

use crate::math::sin_cos_degrees;
use crate::render::{Plane, fill_polygons, stroke_polylines};
use crate::rng::Rng;

/// Red, green and blue, 0 to 255.
type Colour = [f64; 3];

/// A photograph and what is known of it.
#[derive(Debug, Clone)]
pub struct Scene {
    /// The photograph.
    pub picture: RgbImage,
    /// How much of each pixel is subject, from 0 to 1.
    pub subject: Plane,
    /// How much of each pixel is a fine strand of the subject, such as a
    /// hair, standing clear of the rest of it. All zero in a scene with
    /// none.
    pub strands: Plane,
    /// A box round the subject as a person would draw one, a little
    /// generous: left, top, width and height, in fractions of the picture.
    pub region: [f64; 4],
}

/// How well a mask matches a scene's subject.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Score {
    /// The pixels both call subject over the pixels either does, each
    /// taken as subject from half coverage up: 1 is a perfect match.
    pub overlap: f64,
    /// The average difference in coverage over the whole picture: 0 is a
    /// perfect match.
    pub error: f64,
    /// How much of the subject the mask keeps, by coverage.
    pub kept: f64,
    /// How much of the background the mask lets through, by coverage.
    pub spilled: f64,
    /// How much of the fine strands the mask keeps, by coverage; 1 where
    /// the scene has none.
    pub strands_kept: f64,
}

impl Scene {
    /// Scores `mask`, in which 255 is subject and 0 is background. A mask
    /// of another size than the picture is laid over it, and the scene is
    /// read at the centre of each of the mask's pixels.
    pub fn score(&self, mask: &GrayImage) -> Score {
        let (width, height) = (self.subject.width(), self.subject.height());
        let (mut both, mut either) = (0.0, 0.0);
        let (mut error, mut kept, mut subject) = (0.0, 0.0, 0.0);
        let (mut spilled, mut background) = (0.0, 0.0);
        let (mut strands_kept, mut strands) = (0.0, 0.0);
        for y in 0..mask.height() {
            let from_y = ((2 * u64::from(y) + 1) * u64::from(height)
                / (2 * u64::from(mask.height()))) as u32;
            for x in 0..mask.width() {
                let from_x = ((2 * u64::from(x) + 1) * u64::from(width)
                    / (2 * u64::from(mask.width()))) as u32;
                let truth = self.subject[(from_x, from_y)];
                let strand = self.strands[(from_x, from_y)];
                let found = f64::from(mask[(x, y)]) / 255.0;
                let (is, said) = (truth >= 0.5, found >= 0.5);
                both += f64::from(u8::from(is && said));
                either += f64::from(u8::from(is || said));
                error += (found - truth).abs();
                kept += found.min(truth);
                subject += truth;
                spilled += (found - truth).max(0.0);
                background += 1.0 - truth;
                strands_kept += found.min(strand);
                strands += strand;
            }
        }
        let over = |part: f64, whole: f64| if whole > 0.0 { part / whole } else { 1.0 };
        Score {
            overlap: over(both, either),
            error: error / f64::from(mask.width().max(1)) / f64::from(mask.height().max(1)),
            kept: over(kept, subject),
            spilled: if background > 0.0 {
                spilled / background
            } else {
                0.0
            },
            strands_kept: over(strands_kept, strands),
        }
    }

    /// The subject as a mask would have it if it were found exactly: 255
    /// subject, 0 background.
    pub fn truth(&self) -> GrayImage {
        self.subject.map(|&value| crate::render::quantize(value))
    }
}

/// A scene being drawn.
struct Canvas {
    width: u32,
    height: u32,
    colours: Vec<Colour>,
    subject: Plane,
    /// The subject less its strands.
    solid: Plane,
    strands: Plane,
}

impl Canvas {
    /// A canvas with a background of `colour` at every pixel, given the
    /// pixel's place in fractions of the picture.
    fn new(width: u32, height: u32, colour: impl Fn(f64, f64) -> Colour) -> Result<Self> {
        if width < 16 || height < 16 {
            return Err(Error::invalid(
                "scene",
                "size",
                "a scene is at least 16 pixels each way",
            ));
        }
        let mut colours = Vec::with_capacity(width as usize * height as usize);
        for y in 0..height {
            for x in 0..width {
                colours.push(colour(
                    (f64::from(x) + 0.5) / f64::from(width),
                    (f64::from(y) + 0.5) / f64::from(height),
                ));
            }
        }
        Ok(Self {
            width,
            height,
            colours,
            subject: Plane::new(width, height, 0.0)?,
            solid: Plane::new(width, height, 0.0)?,
            strands: Plane::new(width, height, 0.0)?,
        })
    }

    /// The shorter side, in pixels: the unit the scenes are drawn in.
    fn unit(&self) -> f64 {
        f64::from(self.width.min(self.height))
    }

    /// Lays `colour` on the canvas wherever `coverage` says, as part of the
    /// background.
    fn lay(&mut self, coverage: &Plane, colour: impl Fn(f64, f64) -> Colour) {
        let (width, height) = (f64::from(self.width), f64::from(self.height));
        for (index, (&cover, pixel)) in coverage
            .as_slice()
            .iter()
            .zip(&mut self.colours)
            .enumerate()
        {
            if cover > 0.0 {
                let x = (index as u32 % self.width) as f64 + 0.5;
                let y = (index as u32 / self.width) as f64 + 0.5;
                let over = colour(x / width, y / height);
                for c in 0..3 {
                    pixel[c] += cover * (over[c] - pixel[c]);
                }
            }
        }
    }

    /// Lays `colour` on the canvas wherever `coverage` says, as part of the
    /// subject.
    fn subject(&mut self, coverage: &Plane, colour: impl Fn(f64, f64) -> Colour) {
        self.lay(coverage, colour);
        crate::render::strongest(&mut self.subject, coverage);
        crate::render::strongest(&mut self.solid, coverage);
    }

    /// Lays fine strands of the subject.
    fn strands(&mut self, coverage: &Plane, colour: impl Fn(f64, f64) -> Colour) {
        self.lay(coverage, colour);
        crate::render::strongest(&mut self.subject, coverage);
        crate::render::strongest(&mut self.strands, coverage);
    }

    fn fill(&self, polygons: &[Vec<Point>]) -> Result<Plane> {
        fill_polygons(polygons, self.width, self.height)
    }

    fn stroke(&self, lines: &[Vec<Point>], pen: f64) -> Result<Plane> {
        stroke_polylines(lines, pen, self.width, self.height)
    }

    /// The finished scene: light that falls unevenly across it, grain in
    /// every pixel, and the box a person would draw.
    fn finish(mut self, seed: u64, grain: f64, light: impl Fn(f64, f64) -> f64) -> Result<Scene> {
        let mut rng = Rng::new(seed ^ 0x5EED_5CE4E);
        let (width, height) = (self.width, self.height);
        let mut pixels = Vec::with_capacity(self.colours.len());
        for (index, colour) in self.colours.iter().enumerate() {
            let x = (f64::from(index as u32 % width) + 0.5) / f64::from(width);
            let y = (f64::from(index as u32 / width) + 0.5) / f64::from(height);
            let lit = light(x, y);
            // Grain with a three-cornered spread: two numbers are enough,
            // and a scene of twelve million pixels is still quick to draw.
            let noise = grain * 2.449_489_742_783_178 * (rng.uniform() + rng.uniform() - 1.0);
            pixels.push(colour.map(|level| (level * lit + noise).round().clamp(0.0, 255.0) as u8));
        }
        // A strand counts as one only where it stands clear of the rest.
        for (strand, &solid) in self
            .strands
            .as_mut_slice()
            .iter_mut()
            .zip(self.solid.as_slice())
        {
            *strand *= 1.0 - solid;
        }
        let (mut left, mut top, mut right, mut bottom) = (width, height, 0u32, 0u32);
        for y in 0..height {
            for x in 0..width {
                if self.subject[(x, y)] >= 0.5 {
                    left = left.min(x);
                    right = right.max(x + 1);
                    top = top.min(y);
                    bottom = bottom.max(y + 1);
                }
            }
        }
        if right <= left || bottom <= top {
            return Err(Error::invalid(
                "scene",
                "subject",
                "the scene has no subject",
            ));
        }
        let (w, h) = (f64::from(width), f64::from(height));
        let room = 0.03;
        let x0 = (f64::from(left) / w - room).max(0.0);
        let y0 = (f64::from(top) / h - room).max(0.0);
        let x1 = (f64::from(right) / w + room).min(1.0);
        let y1 = (f64::from(bottom) / h + room).min(1.0);
        Ok(Scene {
            picture: RgbImage::from_vec(width, height, pixels)?,
            subject: self.subject,
            strands: self.strands,
            region: [x0, y0, x1 - x0, y1 - y0],
        })
    }
}

/// An ellipse as a polygon of 96 sides.
fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> Vec<Point> {
    (0..96)
        .map(|step| {
            let (sin, cos) = sin_cos_degrees(f64::from(step) * 3.75);
            Point::new(cx + rx * cos, cy + ry * sin)
        })
        .collect()
}

/// The colours of the things on the shelves behind the figure. Some are
/// near the figure's own: an orange near the red of its shirt, a blue near
/// its trousers, a pale blue near the white of its stripes.
const SHELF_COLOURS: [Colour; 10] = [
    [204.0, 96.0, 44.0],
    [62.0, 124.0, 72.0],
    [44.0, 94.0, 156.0],
    [150.0, 62.0, 132.0],
    [222.0, 202.0, 92.0],
    [92.0, 172.0, 182.0],
    [124.0, 92.0, 60.0],
    [190.0, 205.0, 222.0],
    [72.0, 72.0, 84.0],
    [178.0, 122.0, 152.0],
];

/// One of the shelves' colours, a little lighter or darker than the last
/// thing of that colour.
fn any_colour(rng: &mut Rng) -> Colour {
    let pick = (rng.uniform() * SHELF_COLOURS.len() as f64) as usize;
    let shade = rng.range(-12.0, 12.0);
    SHELF_COLOURS[pick.min(SHELF_COLOURS.len() - 1)].map(|level| level + shade)
}

/// A standing figure in front of crowded shelves: skin, dark hair, a
/// striped red shirt, blue trousers, and behind it books and things in ten
/// colours, three of them near the figure's own.
pub fn figure(width: u32, height: u32, seed: u64) -> Result<Scene> {
    let mut rng = Rng::new(seed);
    let (w, h) = (f64::from(width), f64::from(height));
    let wall: Colour = [150.0, 160.0, 172.0];
    let mut canvas = Canvas::new(width, height, |_, _| wall)?;
    let unit = canvas.unit();

    // Five shelves of books standing side by side.
    let shelves = 5;
    let shelf_h = h / f64::from(shelves);
    for shelf in 0..shelves {
        let floor = f64::from(shelf + 1) * shelf_h;
        let mut x = rng.range(-0.02, 0.0) * w;
        while x < w {
            let thick = rng.range(0.012, 0.045) * w;
            let tall = rng.range(0.55, 0.92) * shelf_h;
            let colour = any_colour(&mut rng);
            let book = canvas.fill(&[vec![
                Point::new(x, floor - tall),
                Point::new(x + thick, floor - tall),
                Point::new(x + thick, floor),
                Point::new(x, floor),
            ]])?;
            canvas.lay(&book, |_, _| colour);
            x += thick + rng.range(0.0, 0.004) * w;
        }
        let board = canvas.fill(&[vec![
            Point::new(0.0, floor - 0.035 * shelf_h),
            Point::new(w, floor - 0.035 * shelf_h),
            Point::new(w, floor + 0.035 * shelf_h),
            Point::new(0.0, floor + 0.035 * shelf_h),
        ]])?;
        canvas.lay(&board, |_, _| [100.0, 74.0, 50.0]);
    }
    // Things left on the shelves.
    for _ in 0..22 {
        let (cx, cy) = (rng.range(0.0, w), rng.range(0.0, h));
        let size = rng.range(0.03, 0.09) * unit;
        let colour = any_colour(&mut rng);
        let thing = if rng.uniform() < 0.5 {
            canvas.fill(&[ellipse(cx, cy, size, size * rng.range(0.6, 1.3))])?
        } else {
            let tall = size * rng.range(0.5, 1.6);
            canvas.fill(&[vec![
                Point::new(cx - size, cy - tall),
                Point::new(cx + size, cy - tall),
                Point::new(cx + size, cy + tall),
                Point::new(cx - size, cy + tall),
            ]])?
        };
        canvas.lay(&thing, |_, _| colour);
    }

    // The figure, in a box of its own: `at(u, v)` is a point of it.
    let tall = 0.84 * h;
    let wide = (0.42 * tall).min(0.8 * w);
    let left = (0.5 + rng.range(-0.12, 0.12)) * w - wide / 2.0;
    let top = 0.09 * h;
    let at = |u: f64, v: f64| Point::new(left + u * wide, top + v * tall);
    let skin: Colour = [222.0, 172.0, 140.0];
    let hair: Colour = [42.0, 30.0, 24.0];
    let trousers: Colour = [46.0, 62.0, 118.0];
    let shoes: Colour = [30.0, 28.0, 30.0];
    let shirt = move |_: f64, y: f64| -> Colour {
        // Stripes across the shirt.
        if (y * 46.0).floor() as i64 % 2 == 0 {
            [186.0, 44.0, 52.0]
        } else {
            [226.0, 214.0, 200.0]
        }
    };

    let legs = canvas.stroke(
        &[
            vec![at(0.39, 0.56), at(0.36, 0.95)],
            vec![at(0.61, 0.56), at(0.65, 0.95)],
        ],
        0.2 * wide,
    )?;
    canvas.subject(&legs, |_, _| trousers);
    let feet = canvas.fill(&[
        ellipse(
            at(0.33, 0.97).x,
            at(0.33, 0.97).y,
            0.15 * wide,
            0.022 * tall,
        ),
        ellipse(
            at(0.68, 0.97).x,
            at(0.68, 0.97).y,
            0.15 * wide,
            0.022 * tall,
        ),
    ])?;
    canvas.subject(&feet, |_, _| shoes);
    let arms = canvas.stroke(
        &[
            vec![at(0.24, 0.24), at(0.1, 0.4), at(0.06, 0.54)],
            vec![at(0.76, 0.24), at(0.92, 0.36), at(0.98, 0.2)],
        ],
        0.14 * wide,
    )?;
    canvas.subject(&arms, shirt);
    let hands = canvas.fill(&[
        ellipse(
            at(0.06, 0.56).x,
            at(0.06, 0.56).y,
            0.075 * wide,
            0.028 * tall,
        ),
        ellipse(
            at(0.98, 0.18).x,
            at(0.98, 0.18).y,
            0.075 * wide,
            0.028 * tall,
        ),
    ])?;
    canvas.subject(&hands, |_, _| skin);
    let torso = canvas.fill(&[vec![
        at(0.24, 0.2),
        at(0.76, 0.2),
        at(0.72, 0.6),
        at(0.28, 0.6),
    ]])?;
    canvas.subject(&torso, shirt);
    let neck = canvas.fill(&[vec![
        at(0.43, 0.14),
        at(0.57, 0.14),
        at(0.57, 0.21),
        at(0.43, 0.21),
    ]])?;
    canvas.subject(&neck, |_, _| skin);
    let cap = canvas.fill(&[ellipse(
        at(0.5, 0.07).x,
        at(0.5, 0.07).y,
        0.2 * wide,
        0.07 * tall,
    )])?;
    canvas.subject(&cap, |_, _| hair);
    let face = canvas.fill(&[ellipse(
        at(0.5, 0.095).x,
        at(0.5, 0.095).y,
        0.16 * wide,
        0.062 * tall,
    )])?;
    canvas.subject(&face, |_, _| skin);

    canvas.finish(seed, 5.0, |x, _| 0.88 + 0.2 * x)
}

/// A head and shoulders that run off the bottom of the picture, in front of
/// a background out of focus, with strands of hair standing out from the
/// head: the finest a pixel or two wide in a picture a thousand across.
pub fn portrait(width: u32, height: u32, seed: u64) -> Result<Scene> {
    let mut rng = Rng::new(seed);
    let (w, h) = (f64::from(width), f64::from(height));
    // A background out of focus: two soft lights on a ground that changes
    // slowly from one colour to another.
    let lights = [
        (
            rng.range(0.1, 0.3),
            rng.range(0.15, 0.4),
            rng.range(0.12, 0.2),
        ),
        (
            rng.range(0.7, 0.9),
            rng.range(0.1, 0.5),
            rng.range(0.1, 0.18),
        ),
    ];
    let mut canvas = Canvas::new(width, height, |x, y| {
        let blend = (0.6 * x + 0.4 * y).clamp(0.0, 1.0);
        let mut colour = [
            148.0 + 50.0 * blend,
            176.0 + 12.0 * blend,
            150.0 + 24.0 * blend,
        ];
        for (cx, cy, radius) in lights {
            let away = ((x - cx) * (x - cx) + (y - cy) * (y - cy)).sqrt() / radius;
            let glow = (1.0 - away).clamp(0.0, 1.0);
            for level in &mut colour {
                *level += 34.0 * glow * glow;
            }
        }
        colour
    })?;
    let unit = canvas.unit();
    let centre = (0.5 + rng.range(-0.05, 0.05)) * w;
    let head_y = 0.42 * h;
    let hair: Colour = [54.0, 36.0, 26.0];
    let skin: Colour = [226.0, 178.0, 148.0];
    let jacket: Colour = [44.0, 52.0, 74.0];

    let shoulders = canvas.fill(&[vec![
        Point::new(centre - 0.42 * unit, h),
        Point::new(centre - 0.36 * unit, head_y + 0.33 * unit),
        Point::new(centre - 0.12 * unit, head_y + 0.24 * unit),
        Point::new(centre + 0.12 * unit, head_y + 0.24 * unit),
        Point::new(centre + 0.36 * unit, head_y + 0.33 * unit),
        Point::new(centre + 0.42 * unit, h),
    ]])?;
    canvas.subject(&shoulders, |_, _| jacket);
    let neck = canvas.fill(&[vec![
        Point::new(centre - 0.06 * unit, head_y + 0.1 * unit),
        Point::new(centre + 0.06 * unit, head_y + 0.1 * unit),
        Point::new(centre + 0.07 * unit, head_y + 0.27 * unit),
        Point::new(centre - 0.07 * unit, head_y + 0.27 * unit),
    ]])?;
    canvas.subject(&neck, |_, _| skin);

    // The hair: a mass round the head, and strands standing out of it over
    // the top and both sides.
    let (hair_cy, hair_rx, hair_ry) = (head_y - 0.06 * unit, 0.19 * unit, 0.2 * unit);
    let mass = canvas.fill(&[ellipse(centre, hair_cy, hair_rx, hair_ry)])?;
    canvas.subject(&mass, |_, _| hair);
    for pen in [0.0016, 0.0026, 0.004] {
        let mut strands = Vec::new();
        for _ in 0..55 {
            let angle = rng.range(160.0, 380.0);
            let (sin, cos) = sin_cos_degrees(angle);
            let root = Point::new(
                centre + 0.97 * hair_rx * cos,
                hair_cy + 0.97 * hair_ry * sin,
            );
            let length = rng.range(0.03, 0.085) * unit;
            let curl = rng.range(-28.0, 28.0);
            let (sin_mid, cos_mid) = sin_cos_degrees(angle + curl * 0.5);
            let (sin_tip, cos_tip) = sin_cos_degrees(angle + curl);
            let middle = Point::new(
                root.x + 0.5 * length * cos_mid,
                root.y + 0.5 * length * sin_mid,
            );
            let tip = Point::new(
                middle.x + 0.5 * length * cos_tip,
                middle.y + 0.5 * length * sin_tip,
            );
            strands.push(vec![root, middle, tip]);
        }
        let drawn = canvas.stroke(&strands, pen * unit)?;
        canvas.strands(&drawn, |_, _| hair);
    }
    let face = canvas.fill(&[ellipse(centre, head_y, 0.135 * unit, 0.175 * unit)])?;
    canvas.subject(&face, |_, _| skin);

    canvas.finish(seed, 4.0, |_, y| 1.04 - 0.1 * y)
}

/// A tan dog lying on a carpet of nearly its own colour: the two differ by
/// about twenty levels in each of red, green and blue, the grain of each is
/// nearly half of that, and the light falls off across the picture by more.
pub fn pale_dog(width: u32, height: u32, seed: u64) -> Result<Scene> {
    let mut rng = Rng::new(seed);
    let (w, h) = (f64::from(width), f64::from(height));
    let carpet: Colour = [202.0, 184.0, 160.0];
    let fur: Colour = [189.0, 170.0, 145.0];
    let waves = (rng.range(0.0, 360.0), rng.range(0.0, 360.0));
    let mut canvas = Canvas::new(width, height, |x, y| {
        // The weave of the carpet: slow waves a few levels deep.
        let (across, _) = sin_cos_degrees(x * 4700.0 + waves.0);
        let (down, _) = sin_cos_degrees(y * 3900.0 + waves.1);
        carpet.map(|level| level + 2.5 * across + 2.5 * down)
    })?;
    let unit = canvas.unit();
    let cx = (0.48 + rng.range(-0.06, 0.06)) * w;
    let cy = (0.56 + rng.range(-0.04, 0.04)) * h;
    // Fur, lighter along the back and darker under the belly.
    let shaded = move |_: f64, y: f64| -> Colour {
        let under = ((y * h - cy) / (0.2 * unit)).clamp(-1.0, 1.0);
        fur.map(|level| level - 7.0 * under)
    };

    let legs = canvas.stroke(
        &[
            vec![
                Point::new(cx - 0.17 * unit, cy + 0.08 * unit),
                Point::new(cx - 0.2 * unit, cy + 0.26 * unit),
            ],
            vec![
                Point::new(cx - 0.07 * unit, cy + 0.1 * unit),
                Point::new(cx - 0.08 * unit, cy + 0.27 * unit),
            ],
            vec![
                Point::new(cx + 0.1 * unit, cy + 0.1 * unit),
                Point::new(cx + 0.12 * unit, cy + 0.27 * unit),
            ],
            vec![
                Point::new(cx + 0.19 * unit, cy + 0.07 * unit),
                Point::new(cx + 0.23 * unit, cy + 0.25 * unit),
            ],
        ],
        0.055 * unit,
    )?;
    canvas.subject(&legs, shaded);
    let tail = canvas.stroke(
        &[vec![
            Point::new(cx - 0.25 * unit, cy - 0.04 * unit),
            Point::new(cx - 0.33 * unit, cy - 0.13 * unit),
            Point::new(cx - 0.35 * unit, cy - 0.22 * unit),
        ]],
        0.035 * unit,
    )?;
    canvas.subject(&tail, shaded);
    let body = canvas.fill(&[ellipse(cx, cy, 0.27 * unit, 0.15 * unit)])?;
    canvas.subject(&body, shaded);
    let head = canvas.fill(&[ellipse(
        cx + 0.25 * unit,
        cy - 0.15 * unit,
        0.105 * unit,
        0.095 * unit,
    )])?;
    canvas.subject(&head, shaded);
    let ears = canvas.fill(&[
        ellipse(
            cx + 0.18 * unit,
            cy - 0.24 * unit,
            0.03 * unit,
            0.055 * unit,
        ),
        ellipse(
            cx + 0.31 * unit,
            cy - 0.25 * unit,
            0.03 * unit,
            0.055 * unit,
        ),
    ])?;
    canvas.subject(&ears, |_, _| fur.map(|level| level - 12.0));

    canvas.finish(seed, 8.0, |x, y| 0.93 + 0.1 * x + 0.04 * y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_is_the_same_every_time_and_differs_by_seed() {
        for scene in [figure, portrait, pale_dog] {
            let first = scene(160, 120, 3).unwrap();
            let again = scene(160, 120, 3).unwrap();
            assert_eq!(first.picture, again.picture);
            assert_eq!(first.subject, again.subject);
            assert_ne!(first.picture, scene(160, 120, 4).unwrap().picture);
        }
        assert!(figure(8, 8, 1).is_err());
    }

    #[test]
    fn the_subject_is_part_of_the_picture_and_inside_its_box() {
        for scene in [figure, portrait, pale_dog] {
            for (width, height) in [(320, 240), (240, 320)] {
                let scene = scene(width, height, 1).unwrap();
                let subject: f64 = scene.subject.as_slice().iter().sum();
                let share = subject / f64::from(width * height);
                assert!((0.05..0.6).contains(&share), "{share}");
                let [x, y, w, h] = scene.region;
                assert!(x >= 0.0 && y >= 0.0 && x + w <= 1.0 + 1e-9 && y + h <= 1.0 + 1e-9);
                for py in 0..height {
                    for px in 0..width {
                        if scene.subject[(px, py)] >= 0.5 {
                            let (fx, fy) = (
                                (f64::from(px) + 0.5) / f64::from(width),
                                (f64::from(py) + 0.5) / f64::from(height),
                            );
                            assert!(fx >= x && fx <= x + w && fy >= y && fy <= y + h);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_portrait_runs_off_the_bottom_and_has_strands_of_hair() {
        let scene = portrait(400, 300, 2).unwrap();
        assert!(scene.subject[(200, 299)] > 0.99);
        let strands: f64 = scene.strands.as_slice().iter().sum();
        assert!(strands > 100.0, "{strands}");
        // A strand is never more than the subject there.
        for (strand, subject) in scene
            .strands
            .as_slice()
            .iter()
            .zip(scene.subject.as_slice())
        {
            assert!(strand <= subject);
        }
        assert_eq!(
            figure(200, 200, 2)
                .unwrap()
                .strands
                .as_slice()
                .iter()
                .sum::<f64>(),
            0.0
        );
    }

    #[test]
    fn the_pale_dog_is_nearly_the_colour_of_its_carpet() {
        let scene = pale_dog(320, 240, 1).unwrap();
        let (mut dog, mut dogs, mut carpet, mut carpets) = ([0.0; 3], 0.0, [0.0; 3], 0.0);
        for (pixel, &subject) in scene
            .picture
            .as_slice()
            .iter()
            .zip(scene.subject.as_slice())
        {
            let (sum, count) = if subject > 0.99 {
                (&mut dog, &mut dogs)
            } else if subject < 0.01 {
                (&mut carpet, &mut carpets)
            } else {
                continue;
            };
            for c in 0..3 {
                sum[c] += f64::from(pixel[c]);
            }
            *count += 1.0;
        }
        for c in 0..3 {
            let apart = carpet[c] / carpets - dog[c] / dogs;
            assert!((10.0..40.0).contains(&apart), "channel {c}: {apart}");
        }
    }

    #[test]
    fn the_truth_scores_itself_perfectly_and_nothing_scores_nothing() {
        let scene = portrait(320, 240, 1).unwrap();
        let score = scene.score(&scene.truth());
        assert!(score.overlap > 0.999, "{score:?}");
        assert!(score.error < 0.003, "{score:?}");
        assert!(score.kept > 0.99 && score.strands_kept > 0.97, "{score:?}");
        assert!(score.spilled < 0.003, "{score:?}");
        let nothing = GrayImage::new(320, 240, 0).unwrap();
        let score = scene.score(&nothing);
        assert_eq!(
            (score.overlap, score.kept, score.strands_kept),
            (0.0, 0.0, 0.0)
        );
        let everything = GrayImage::new(320, 240, 255).unwrap();
        assert!(scene.score(&everything).spilled > 0.99);
        // A mask of another size is laid over the picture.
        let half = GrayImage::from_fn(160, 120, |x, y| scene.truth()[(x * 2, y * 2)]).unwrap();
        let score = scene.score(&half);
        assert!(score.overlap > 0.9, "{score:?}");
    }
}
