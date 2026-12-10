//! Halftone screens: lines that thicken, or dots that grow, with tone.
//!
//! A screen is laid over the piece at an angle, a chosen number of lines or
//! rows of dots to the centimetre. Each pixel is given a threshold by where
//! its centre falls in the screen, and is burned where the burn asked for is
//! above it. Because every pixel is decided on its own, the edge of a line
//! or a dot follows the detail of the picture inside the screen's own cell.
//!
//! The screen is measured on the piece, in millimetres, so the same screen
//! looks the same whatever the line interval of the laser.
//!
//! # Tone is kept
//!
//! The thresholds are made so that a share of the screen equal to the burn
//! asked for lies below it:
//!
//! - **Lines.** The threshold rises evenly from the middle of a line to
//!   half-way to the next, so a line is as wide, as a share of the screen's
//!   spacing, as the burn asked for.
//! - **Dots.** A dot starts at the middle of its cell as a disc and grows.
//!   At half tone the discs have met and become a chequerboard of squares
//!   standing on their corners; past it, what is left unburned is a disc in
//!   turn, shrinking, centred on the corners of the cell. This is the
//!   print trade's round ("Euclidean") dot. The threshold of a point is the
//!   share of the cell that the dot covers when it has grown just far
//!   enough to reach the point, which is worked out exactly from the area
//!   of a disc and of the part of a disc inside a square.

use std::f64::consts::{FRAC_1_SQRT_2, PI};

use ember_core::error::{Error, Result};

use crate::frame::sin_cos;

/// What a screen is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shape {
    /// Parallel lines.
    Line,
    /// Round dots in rows both ways.
    Dot,
}

/// The fewest lines of the laser a screen may have to each of its own:
/// below two, a cell of the screen is narrower than the pixels that would
/// have to draw it.
const LEAST_LINES_PER_CELL: f64 = 2.0;

/// A halftone screen laid over a grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    shape: Shape,
    sin: f64,
    cos: f64,
    /// Cells of the screen per pixel of the grid.
    per_pixel: f64,
}

impl Screen {
    /// A screen of `shape` at `angle_deg` degrees anticlockwise from the
    /// scan lines, with `per_cm` lines or rows of dots to the centimetre,
    /// over a grid of `pitch_mm` millimetres.
    ///
    /// Fails if the screen has fewer than two lines of the grid to each of
    /// its own, and says how fine a screen the grid can draw.
    pub fn new(shape: Shape, angle_deg: f64, per_cm: f64, pitch_mm: f64) -> Result<Self> {
        let finite = angle_deg.is_finite() && per_cm.is_finite() && pitch_mm.is_finite();
        if !(finite && per_cm > 0.0 && pitch_mm > 0.0) {
            return Err(Error::invalid(
                "halftone screen",
                "",
                "the angle must be a number, and the fineness and the pitch greater than zero",
            ));
        }
        let per_pixel = per_cm / 10.0 * pitch_mm;
        if per_pixel * LEAST_LINES_PER_CELL > 1.0 {
            let lines_per_cm = 10.0 / pitch_mm;
            return Err(Error::invalid(
                "halftone screen",
                "halftone_per_cm",
                format!(
                    "{per_cm} per cm is too fine for a grid of {lines_per_cm:.0} lines per cm: a \
                     screen needs at least {LEAST_LINES_PER_CELL} lines of the laser to each of \
                     its own, so the finest here is {:.1} per cm",
                    lines_per_cm / LEAST_LINES_PER_CELL
                ),
            ));
        }
        let (sin, cos) = sin_cos(angle_deg);
        Ok(Self {
            shape,
            sin,
            cos,
            per_pixel,
        })
    }

    /// The threshold of the pixel at `(x, y)`, from 0 to 1.
    pub fn threshold(&self, x: usize, y: usize) -> f32 {
        // The centre of the pixel, turned into the screen and counted in
        // cells: `along` runs along the lines, `across` from line to line.
        // The angle is anticlockwise as seen, and `y` runs down.
        let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
        let across = (px * self.sin + py * self.cos) * self.per_pixel;
        // How far the point is from the middle of its line, from 0 on it to
        // 1 half-way to the next.
        let from_line = from_middle(across);
        let threshold = match self.shape {
            Shape::Line => from_line,
            Shape::Dot => {
                let along = (px * self.cos - py * self.sin) * self.per_pixel;
                dot_threshold(from_middle(along), from_line)
            }
        };
        threshold as f32
    }

    /// The thresholds of row `y`, written to `thresholds`.
    pub(crate) fn row(&self, y: usize, thresholds: &mut [f32]) {
        for (x, threshold) in thresholds.iter_mut().enumerate() {
            *threshold = self.threshold(x, y);
        }
    }
}

/// How far a position, counted in cells, lies from the middle of its cell:
/// 0 at the middle, 1 at either edge.
fn from_middle(position: f64) -> f64 {
    let within = position - position.floor();
    (within - 0.5).abs() * 2.0
}

/// The threshold of a point of a dot screen that lies `a` and `b` from the
/// middle of its cell along the two directions of the screen, each from 0
/// at the middle to 1 at the edge.
fn dot_threshold(a: f64, b: f64) -> f64 {
    if a + b <= 1.0 {
        // Inside the square standing on its corner: reached by the growing
        // dot.
        dot_share((a * a + b * b).sqrt())
    } else {
        // Outside it: left by the shrinking gap, which is centred on the
        // corner of the cell.
        let (a, b) = (1.0 - a, 1.0 - b);
        1.0 - dot_share((a * a + b * b).sqrt())
    }
}

/// The share of a cell that a dot covers when it has grown to `radius`,
/// measured in half cells: a disc while it fits inside the square standing
/// on its corner, and after that the part of the disc inside the square.
/// At a radius of 1 the dot is the whole square: half the cell.
fn dot_share(radius: f64) -> f64 {
    // The square's sides lie this far from its centre.
    const SIDE: f64 = FRAC_1_SQRT_2;
    let squared = radius * radius;
    let disc = PI * squared;
    let covered = if radius <= SIDE {
        disc
    } else {
        // Less the four caps that lie beyond the sides: each is a sector
        // less a triangle.
        let cap =
            squared * libm::acos(SIDE / radius) - SIDE * (squared - SIDE * SIDE).max(0.0).sqrt();
        disc - 4.0 * cap
    };
    // The cell is two half cells each way.
    covered / 4.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The share of the pixels of a `side` by `side` field whose threshold
    /// is below `burn`.
    fn share_below(screen: &Screen, side: usize, burn: f32) -> f64 {
        let mut below = 0usize;
        for y in 0..side {
            for x in 0..side {
                below += usize::from(screen.threshold(x, y) < burn);
            }
        }
        below as f64 / (side * side) as f64
    }

    #[test]
    fn a_dot_grows_from_nothing_to_half_the_cell() {
        assert_eq!(dot_share(0.0), 0.0);
        assert!((dot_share(1.0) - 0.5).abs() < 1e-15);
        // A disc while it fits: a quarter of pi times the radius squared.
        assert!((dot_share(0.5) - PI / 16.0).abs() < 1e-15);
        assert!((dot_share(FRAC_1_SQRT_2) - PI / 8.0).abs() < 1e-15);
        // It only ever grows, and smoothly through the point where the
        // disc meets the sides of the square.
        let mut previous = 0.0;
        for step in 1..=1000 {
            let share = dot_share(f64::from(step) / 1000.0);
            assert!(share > previous, "at step {step}");
            assert!(share - previous < 0.002);
            previous = share;
        }
    }

    #[test]
    fn the_dot_threshold_is_the_same_all_round() {
        // The middle of the cell burns first and its corners last.
        assert_eq!(dot_threshold(0.0, 0.0), 0.0);
        assert_eq!(dot_threshold(1.0, 1.0), 1.0);
        // The corners of the square, half-way along each edge of the cell,
        // are reached at half tone from either side.
        assert!((dot_threshold(1.0, 0.0) - 0.5).abs() < 1e-15);
        assert!((dot_threshold(0.0, 1.0) - 0.5).abs() < 1e-15);
        for step in 0..=20 {
            let a = f64::from(step) / 20.0;
            for other in 0..=20 {
                let b = f64::from(other) / 20.0;
                let threshold = dot_threshold(a, b);
                assert!((0.0..=1.0).contains(&threshold));
                // The same whichever way round the two directions are.
                assert_eq!(threshold, dot_threshold(b, a));
                // And a dark tone is a light one turned inside out.
                let mirrored = dot_threshold(1.0 - a, 1.0 - b);
                // (But on the side of the square itself, where the two meet
                // and the threshold steps.)
                if (a + b - 1.0).abs() > 1e-9 {
                    assert!((threshold + mirrored - 1.0).abs() < 1e-12, "({a}, {b})");
                }
            }
        }
    }

    #[test]
    fn as_much_of_the_screen_lies_below_a_burn_as_the_burn_asks_for() {
        // Angles and finenesses at which the screen does not fall into step
        // with the grid, so that a large field sees every part of a cell.
        for shape in [Shape::Line, Shape::Dot] {
            for (angle, per_cm) in [
                (45.0, 20.0),
                (15.0, 13.7),
                (0.0, 17.3),
                (73.0, 31.0),
                (-30.0, 8.9),
            ] {
                let screen = Screen::new(shape, angle, per_cm, 0.08).unwrap();
                for burn in [0.03, 0.1, 0.25, 0.5, 0.75, 0.9, 0.97] {
                    let share = share_below(&screen, 600, burn);
                    assert!(
                        (share - f64::from(burn)).abs() < 0.012,
                        "{shape:?} at {angle} degrees, {per_cm} per cm, burn {burn}: {share}"
                    );
                }
            }
        }
    }

    #[test]
    fn lines_run_along_the_scan_lines_at_no_angle_and_across_them_at_a_right_angle() {
        let along = Screen::new(Shape::Line, 0.0, 10.0, 0.1).unwrap();
        for y in 0..40 {
            for x in 1..40 {
                assert_eq!(along.threshold(x, y), along.threshold(0, y));
            }
        }
        // Ten lines per cm on a grid of a hundred: every ten rows.
        for y in 0..30 {
            assert!((along.threshold(0, y) - along.threshold(0, y + 10)).abs() < 1e-6);
        }
        // The middle of a line is where the threshold is lowest: between
        // rows 4 and 5, half a cell down.
        assert!((along.threshold(0, 4) - 0.1).abs() < 1e-6);
        assert!((along.threshold(0, 5) - 0.1).abs() < 1e-6);
        assert!((along.threshold(0, 0) - 0.9).abs() < 1e-6);

        let across = Screen::new(Shape::Line, 90.0, 10.0, 0.1).unwrap();
        for x in 0..40 {
            for y in 1..40 {
                assert_eq!(across.threshold(x, y), across.threshold(x, 0));
            }
        }
    }

    #[test]
    fn lines_at_an_angle_rise_to_the_right() {
        // At 45 degrees anticlockwise a line runs from bottom left to top
        // right: one pixel right and one up is the same place in the
        // screen.
        let screen = Screen::new(Shape::Line, 45.0, 10.0, 0.1).unwrap();
        for step in 0..30 {
            let (x, y) = (5 + step, 60 - step);
            assert!(
                (screen.threshold(x, y) - screen.threshold(5, 60)).abs() < 1e-5,
                "step {step}"
            );
        }
        // One right and one down crosses the lines.
        assert!((screen.threshold(6, 61) - screen.threshold(5, 60)).abs() > 0.05);
    }

    #[test]
    fn dots_stand_in_rows_both_ways() {
        // Ten rows of dots per cm on a grid of a hundred lines, square to
        // the grid: a dot every ten pixels each way.
        let screen = Screen::new(Shape::Dot, 0.0, 10.0, 0.1).unwrap();
        for (x, y) in [(3, 4), (0, 0), (7, 9)] {
            let here = screen.threshold(x, y);
            assert!((here - screen.threshold(x + 10, y)).abs() < 1e-6);
            assert!((here - screen.threshold(x, y + 20)).abs() < 1e-6);
        }
        // The four pixels round the middle of a cell burn first, the four
        // round its corner last.
        assert!(screen.threshold(4, 4) < 0.02 && screen.threshold(5, 5) < 0.02);
        assert!(screen.threshold(0, 0) > 0.98 && screen.threshold(9, 9) > 0.98);
        // At half tone the dots are squares standing on their corners:
        // the middle of the cell is burned and its corners are not, and
        // the middles of its sides, where the squares touch, are on the
        // turn.
        assert!(screen.threshold(4, 5) < 0.5 && screen.threshold(2, 4) < 0.5);
        assert!(screen.threshold(0, 9) > 0.5 && screen.threshold(1, 1) > 0.5);
        assert!((screen.threshold(0, 4) - 0.5).abs() < 0.03);
    }

    #[test]
    fn the_screen_is_measured_on_the_piece() {
        // The same screen on a grid twice as fine: the pixel at twice the
        // distance, in pixels, is at the same place on the piece.
        let coarse = Screen::new(Shape::Line, 30.0, 12.0, 0.1).unwrap();
        let fine = Screen::new(Shape::Line, 30.0, 12.0, 0.05).unwrap();
        assert_eq!(fine.per_pixel * 2.0, coarse.per_pixel);
        // The centre of coarse pixel (x, y) is the corner shared by four
        // fine pixels, and the screen there is what it is at the middle of
        // those four: their mean, but for the little that the turn of the
        // threshold at the middle of a line, or half-way between two, takes
        // off it.
        for (x, y) in [(37, 81), (0, 0), (12, 5), (90, 44), (63, 63)] {
            let at = coarse.threshold(x, y);
            let round: f32 = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .iter()
                .map(|&(dx, dy)| fine.threshold(2 * x + dx, 2 * y + dy))
                .sum::<f32>()
                / 4.0;
            assert!(
                (at - round).abs() < 0.09,
                "({x}, {y}): {at} against {round}"
            );
        }
        // And as much of it lies below a burn on either grid.
        let dots = |pitch| Screen::new(Shape::Dot, 30.0, 12.0, pitch).unwrap();
        let (coarse, fine) = (
            share_below(&dots(0.1), 300, 0.3),
            share_below(&dots(0.05), 600, 0.3),
        );
        assert!((coarse - fine).abs() < 0.01, "{coarse} against {fine}");
    }

    #[test]
    fn a_screen_too_fine_for_the_grid_is_refused_and_says_what_is_possible() {
        // 125 lines per cm can draw a screen of up to 62.5 per cm.
        assert!(Screen::new(Shape::Dot, 45.0, 62.5, 0.08).is_ok());
        let error = Screen::new(Shape::Dot, 45.0, 80.0, 0.08).unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains("80 per cm is too fine for a grid of 125 lines per cm"),
            "{message}"
        );
        assert!(
            message.contains("the finest here is 62.5 per cm"),
            "{message}"
        );
        assert_eq!(error.problems()[0].field, "halftone_per_cm");
        for (angle, per_cm, pitch) in [
            (f64::NAN, 20.0, 0.08),
            (45.0, 0.0, 0.08),
            (45.0, -3.0, 0.08),
            (45.0, 20.0, 0.0),
            (45.0, f64::INFINITY, 0.08),
        ] {
            assert!(Screen::new(Shape::Line, angle, per_cm, pitch).is_err());
        }
    }

    #[test]
    fn a_position_is_measured_from_the_middle_of_its_cell() {
        assert_eq!(from_middle(0.5), 0.0);
        assert_eq!(from_middle(0.0), 1.0);
        assert_eq!(from_middle(0.25), 0.5);
        assert_eq!(from_middle(7.75), 0.5);
        // Below nothing the cells go on the same way.
        assert_eq!(from_middle(-0.25), 0.5);
        assert_eq!(from_middle(-3.5), 0.0);
    }
}
