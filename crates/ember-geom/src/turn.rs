//! Quarter turns of a page: how a design for the rotary is laid on the
//! canvas of the control software.
//!
//! On a flat job the file is the design, the right way up. On the rotary it
//! is not. The object lies on its side with its axis along one axis of the
//! canvas, and the other axis of the canvas is the turning of the object
//! (`docs/geometry.md`, "The canvas and the object"). The design therefore
//! goes onto the canvas turned by a quarter, one way or the other depending
//! on which end of the rotary the object's top is at.
//!
//! A turn never mirrors. xTool states that with the rotary placed as it
//! documents, an engraving comes out neither mirrored nor flipped
//! (`docs/xtool-facts.md`), so what is on the canvas is what is seen on the
//! object from in front of the machine, and a turn is all that is needed.

use serde::{Deserialize, Serialize};

use ember_core::geometry::Size;
use ember_core::vector::Point;

/// A turn of a page by a whole number of quarters, as seen on the page with
/// `x` to the right and `y` down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Turn {
    /// Not turned: the top of the design is at the top of the output.
    None,
    /// A quarter turn clockwise: the top of the design is at the right of
    /// the output.
    Clockwise,
    /// A half turn: the top of the design is at the bottom of the output.
    Half,
    /// A quarter turn anticlockwise: the top of the design is at the left of
    /// the output.
    Counterclockwise,
}

/// An end of the rotary, as seen from the front of the machine, which is
/// also how the canvas of the control software shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// The left-hand end.
    Left,
    /// The right-hand end. On the xTool S1 the rotary's motor, and so its
    /// chuck, is at this end (`docs/xtool-facts.md`).
    Right,
}

impl Side {
    /// A short name for messages and lists.
    pub const fn label(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

/// Where the top of the design points on the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Heading {
    /// Towards the top edge.
    Up,
    /// Towards the right edge.
    Right,
    /// Towards the bottom edge.
    Down,
    /// Towards the left edge.
    Left,
}

impl Heading {
    /// A short name for messages and lists.
    pub const fn label(self) -> &'static str {
        match self {
            Heading::Up => "up",
            Heading::Right => "right",
            Heading::Down => "down",
            Heading::Left => "left",
        }
    }
}

impl Turn {
    /// Every turn, in steps of a quarter clockwise.
    pub const ALL: [Turn; 4] = [
        Turn::None,
        Turn::Clockwise,
        Turn::Half,
        Turn::Counterclockwise,
    ];

    /// The turn that lays a design along a rotary whose axis runs along the
    /// canvas's `x`, with the top of the design towards `side`.
    ///
    /// This is the arrangement xTool documents for the S1; see
    /// `docs/geometry.md`, "The canvas and the object", for how sure that is.
    pub const fn for_top_toward(side: Side) -> Turn {
        match side {
            Side::Right => Turn::Clockwise,
            Side::Left => Turn::Counterclockwise,
        }
    }

    /// Where the top of the design points once it is turned.
    pub const fn top_points(self) -> Heading {
        match self {
            Turn::None => Heading::Up,
            Turn::Clockwise => Heading::Right,
            Turn::Half => Heading::Down,
            Turn::Counterclockwise => Heading::Left,
        }
    }

    /// Whether the turn is a quarter one way or the other, so that the
    /// page's width and height change places.
    pub const fn is_quarter(self) -> bool {
        matches!(self, Turn::Clockwise | Turn::Counterclockwise)
    }

    /// A short name for messages and lists.
    pub const fn label(self) -> &'static str {
        match self {
            Turn::None => "not turned",
            Turn::Clockwise => "a quarter turn clockwise",
            Turn::Half => "a half turn",
            Turn::Counterclockwise => "a quarter turn anticlockwise",
        }
    }

    /// The size of a page of `upright` size once it is turned.
    pub fn turned(self, upright: Size) -> Size {
        if self.is_quarter() {
            Size {
                width: upright.height,
                height: upright.width,
            }
        } else {
            upright
        }
    }

    /// Where `point` of a page of `upright` size lies on the turned page.
    /// Both pages have their origin at the top-left corner.
    pub fn apply(self, point: Point, upright: Size) -> Point {
        let (width, height) = (upright.width.get(), upright.height.get());
        match self {
            Turn::None => point,
            Turn::Clockwise => Point::new(height - point.y, point.x),
            Turn::Half => Point::new(width - point.x, height - point.y),
            Turn::Counterclockwise => Point::new(point.y, width - point.x),
        }
    }

    /// The point of the page of `upright` size that lies at `point` of the
    /// turned page: the inverse of [`Turn::apply`].
    pub fn undo(self, point: Point, upright: Size) -> Point {
        let (width, height) = (upright.width.get(), upright.height.get());
        match self {
            Turn::None => point,
            Turn::Clockwise => Point::new(point.y, height - point.x),
            Turn::Half => Point::new(width - point.x, height - point.y),
            Turn::Counterclockwise => Point::new(width - point.y, point.x),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: Size = Size::new(80.0, 50.0);

    fn corners(size: Size) -> [Point; 4] {
        let (w, h) = (size.width.get(), size.height.get());
        // Top-left, top-right, bottom-right, bottom-left.
        [
            Point::new(0.0, 0.0),
            Point::new(w, 0.0),
            Point::new(w, h),
            Point::new(0.0, h),
        ]
    }

    #[test]
    fn a_turn_moves_the_corners_round() {
        let upright = corners(PAGE);
        for (index, turn) in Turn::ALL.into_iter().enumerate() {
            let turned = corners(turn.turned(PAGE));
            for (corner, &point) in upright.iter().enumerate() {
                // A clockwise quarter takes each corner to the next one
                // round: top-left to top-right, and so on.
                assert_eq!(
                    turn.apply(point, PAGE),
                    turned[(corner + index) % 4],
                    "{turn:?}, corner {corner}"
                );
            }
        }
    }

    #[test]
    fn a_quarter_turn_swaps_width_and_height() {
        assert_eq!(Turn::None.turned(PAGE), PAGE);
        assert_eq!(Turn::Half.turned(PAGE), PAGE);
        assert_eq!(Turn::Clockwise.turned(PAGE), Size::new(50.0, 80.0));
        assert_eq!(Turn::Counterclockwise.turned(PAGE), Size::new(50.0, 80.0));
        assert!(Turn::Clockwise.is_quarter() && Turn::Counterclockwise.is_quarter());
        assert!(!Turn::None.is_quarter() && !Turn::Half.is_quarter());
    }

    #[test]
    fn undo_is_the_inverse() {
        for turn in Turn::ALL {
            for point in [
                Point::new(0.0, 0.0),
                Point::new(80.0, 50.0),
                Point::new(12.5, 40.0),
                Point::new(33.3, 0.01),
                // Off the page is answered too.
                Point::new(-5.0, 70.0),
            ] {
                let back = turn.undo(turn.apply(point, PAGE), PAGE);
                assert!(point.distance(back) < 1e-12, "{turn:?}: {point:?} {back:?}");
                let forth = turn.apply(turn.undo(point, PAGE), PAGE);
                assert!(
                    point.distance(forth) < 1e-12,
                    "{turn:?}: {point:?} {forth:?}"
                );
            }
        }
    }

    /// A turn is a rotation: what ran clockwise still runs clockwise, so a
    /// hole stays a hole and nothing reads as in a mirror.
    #[test]
    fn a_turn_never_mirrors() {
        let (a, b, c) = (
            Point::new(10.0, 10.0),
            Point::new(30.0, 10.0),
            Point::new(30.0, 25.0),
        );
        let handedness = (b - a).cross(c - a);
        assert!(handedness > 0.0);
        for turn in Turn::ALL {
            let (ta, tb, tc) = (
                turn.apply(a, PAGE),
                turn.apply(b, PAGE),
                turn.apply(c, PAGE),
            );
            assert_eq!((tb - ta).cross(tc - ta), handedness, "{turn:?}");
            // And lengths are kept.
            assert_eq!(ta.distance(tb), 20.0, "{turn:?}");
            assert_eq!(tb.distance(tc), 15.0, "{turn:?}");
        }
    }

    #[test]
    fn two_quarters_make_a_half() {
        let point = Point::new(12.5, 40.0);
        let once = Turn::Clockwise.apply(point, PAGE);
        let twice = Turn::Clockwise.apply(once, Turn::Clockwise.turned(PAGE));
        assert_eq!(twice, Turn::Half.apply(point, PAGE));
        // A quarter each way cancels.
        let back = Turn::Counterclockwise.apply(once, Turn::Clockwise.turned(PAGE));
        assert_eq!(back, point);
    }

    #[test]
    fn the_top_of_the_design_points_where_the_turn_says() {
        // The middle of the top edge of the design, and the middle of the
        // page: the first lies in the stated direction from the second.
        let top = Point::new(40.0, 0.0);
        let middle = Point::new(40.0, 25.0);
        for turn in Turn::ALL {
            let toward = turn.apply(top, PAGE) - turn.apply(middle, PAGE);
            let expected = match turn.top_points() {
                Heading::Up => Point::new(0.0, -25.0),
                Heading::Right => Point::new(25.0, 0.0),
                Heading::Down => Point::new(0.0, 25.0),
                Heading::Left => Point::new(-25.0, 0.0),
            };
            assert_eq!(toward, expected, "{turn:?}");
        }
        assert_eq!(Turn::for_top_toward(Side::Right), Turn::Clockwise);
        assert_eq!(Turn::for_top_toward(Side::Left), Turn::Counterclockwise);
        assert_eq!(
            Turn::for_top_toward(Side::Right).top_points(),
            Heading::Right
        );
        assert_eq!(Turn::for_top_toward(Side::Left).top_points(), Heading::Left);
    }

    #[test]
    fn names_in_json_and_in_words() {
        let names: Vec<String> = Turn::ALL
            .iter()
            .map(|turn| {
                serde_json::to_value(turn)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        assert_eq!(names, ["none", "clockwise", "half", "counterclockwise"]);
        assert_eq!(
            serde_json::from_str::<Turn>("\"counterclockwise\"").unwrap(),
            Turn::Counterclockwise
        );
        assert!(serde_json::from_str::<Turn>("\"sideways\"").is_err());
        assert_eq!(serde_json::to_value(Side::Left).unwrap(), "left");
        assert_eq!(serde_json::to_value(Heading::Down).unwrap(), "down");
        assert_eq!(Turn::Clockwise.label(), "a quarter turn clockwise");
        assert_eq!(Side::Right.label(), "right");
        assert_eq!(Heading::Up.label(), "up");
    }
}
