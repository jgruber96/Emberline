//! A tiny single-stroke font, drawn for these fixtures.
//!
//! Test images need text, and the repository holds no third-party artwork, so
//! the letters are defined here: capitals, digits and a few marks, each a
//! handful of pen strokes on a grid four units wide and six high. The strokes
//! are the ground truth for centreline tracing: draw them with a pen, trace
//! the picture, and the trace should come back to these lines.
//!
//! Bundled fonts for real text are `ember-text`'s business, not this one's.

use ember_core::error::{Error, Result};
use ember_core::vector::Point;

/// Height of a capital letter, in grid units.
pub const CAP_HEIGHT: f64 = 6.0;
/// Width of the widest glyph, in grid units.
pub const GLYPH_WIDTH: f64 = 4.0;
/// Distance from the start of one glyph to the start of the next, in grid
/// units.
pub const ADVANCE: f64 = 5.5;

type Stroke = &'static [(f64, f64)];

/// The round bowl shared by `O`, `Q` and `0`.
const BOWL: Stroke = &[
    (1.0, 0.0),
    (3.0, 0.0),
    (4.0, 1.0),
    (4.0, 5.0),
    (3.0, 6.0),
    (1.0, 6.0),
    (0.0, 5.0),
    (0.0, 1.0),
    (1.0, 0.0),
];
/// The stem and upper bowl shared by `P` and `R`.
const STEM_AND_LOOP: Stroke = &[
    (0.0, 6.0),
    (0.0, 0.0),
    (3.0, 0.0),
    (4.0, 1.0),
    (4.0, 2.0),
    (3.0, 3.0),
    (0.0, 3.0),
];

/// The strokes of `character` on the glyph grid, `x` from 0 to 4 and `y` from
/// 0 at the top of a capital to 6 at the baseline. `None` for a character the
/// font does not have. A space has no strokes.
pub fn glyph(character: char) -> Option<&'static [Stroke]> {
    let strokes: &'static [Stroke] = match character {
        ' ' => &[],
        'A' => &[
            &[(0.0, 6.0), (0.0, 2.0), (2.0, 0.0), (4.0, 2.0), (4.0, 6.0)],
            &[(0.0, 4.0), (4.0, 4.0)],
        ],
        'B' => &[
            &[
                (0.0, 6.0),
                (0.0, 0.0),
                (3.0, 0.0),
                (4.0, 1.0),
                (4.0, 2.0),
                (3.0, 3.0),
                (0.0, 3.0),
            ],
            &[(3.0, 3.0), (4.0, 4.0), (4.0, 5.0), (3.0, 6.0), (0.0, 6.0)],
        ],
        'C' => &[&[
            (4.0, 1.0),
            (3.0, 0.0),
            (1.0, 0.0),
            (0.0, 1.0),
            (0.0, 5.0),
            (1.0, 6.0),
            (3.0, 6.0),
            (4.0, 5.0),
        ]],
        'D' => &[&[
            (0.0, 6.0),
            (0.0, 0.0),
            (2.5, 0.0),
            (4.0, 1.5),
            (4.0, 4.5),
            (2.5, 6.0),
            (0.0, 6.0),
        ]],
        'E' => &[
            &[(4.0, 0.0), (0.0, 0.0), (0.0, 6.0), (4.0, 6.0)],
            &[(0.0, 3.0), (3.0, 3.0)],
        ],
        'F' => &[
            &[(4.0, 0.0), (0.0, 0.0), (0.0, 6.0)],
            &[(0.0, 3.0), (3.0, 3.0)],
        ],
        'G' => &[&[
            (4.0, 1.0),
            (3.0, 0.0),
            (1.0, 0.0),
            (0.0, 1.0),
            (0.0, 5.0),
            (1.0, 6.0),
            (3.0, 6.0),
            (4.0, 5.0),
            (4.0, 3.0),
            (2.0, 3.0),
        ]],
        'H' => &[
            &[(0.0, 0.0), (0.0, 6.0)],
            &[(4.0, 0.0), (4.0, 6.0)],
            &[(0.0, 3.0), (4.0, 3.0)],
        ],
        'I' => &[
            &[(1.0, 0.0), (3.0, 0.0)],
            &[(2.0, 0.0), (2.0, 6.0)],
            &[(1.0, 6.0), (3.0, 6.0)],
        ],
        'J' => &[&[(4.0, 0.0), (4.0, 5.0), (3.0, 6.0), (1.0, 6.0), (0.0, 5.0)]],
        'K' => &[
            &[(0.0, 0.0), (0.0, 6.0)],
            &[(4.0, 0.0), (0.0, 3.0), (4.0, 6.0)],
        ],
        'L' => &[&[(0.0, 0.0), (0.0, 6.0), (4.0, 6.0)]],
        'M' => &[&[(0.0, 6.0), (0.0, 0.0), (2.0, 3.0), (4.0, 0.0), (4.0, 6.0)]],
        'N' => &[&[(0.0, 6.0), (0.0, 0.0), (4.0, 6.0), (4.0, 0.0)]],
        'O' => &[BOWL],
        'P' => &[STEM_AND_LOOP],
        'Q' => &[BOWL, &[(2.5, 4.5), (4.0, 6.0)]],
        'R' => &[STEM_AND_LOOP, &[(2.0, 3.0), (4.0, 6.0)]],
        'S' => &[&[
            (4.0, 1.0),
            (3.0, 0.0),
            (1.0, 0.0),
            (0.0, 1.0),
            (0.0, 2.0),
            (1.0, 3.0),
            (3.0, 3.0),
            (4.0, 4.0),
            (4.0, 5.0),
            (3.0, 6.0),
            (1.0, 6.0),
            (0.0, 5.0),
        ]],
        'T' => &[&[(0.0, 0.0), (4.0, 0.0)], &[(2.0, 0.0), (2.0, 6.0)]],
        'U' => &[&[
            (0.0, 0.0),
            (0.0, 5.0),
            (1.0, 6.0),
            (3.0, 6.0),
            (4.0, 5.0),
            (4.0, 0.0),
        ]],
        'V' => &[&[(0.0, 0.0), (2.0, 6.0), (4.0, 0.0)]],
        'W' => &[&[(0.0, 0.0), (1.0, 6.0), (2.0, 2.0), (3.0, 6.0), (4.0, 0.0)]],
        'X' => &[&[(0.0, 0.0), (4.0, 6.0)], &[(4.0, 0.0), (0.0, 6.0)]],
        'Y' => &[
            &[(0.0, 0.0), (2.0, 3.0), (4.0, 0.0)],
            &[(2.0, 3.0), (2.0, 6.0)],
        ],
        'Z' => &[&[(0.0, 0.0), (4.0, 0.0), (0.0, 6.0), (4.0, 6.0)]],
        '0' => &[BOWL, &[(1.0, 5.0), (3.0, 1.0)]],
        '1' => &[
            &[(1.0, 1.0), (2.0, 0.0), (2.0, 6.0)],
            &[(1.0, 6.0), (3.0, 6.0)],
        ],
        '2' => &[&[
            (0.0, 1.0),
            (1.0, 0.0),
            (3.0, 0.0),
            (4.0, 1.0),
            (4.0, 2.0),
            (0.0, 6.0),
            (4.0, 6.0),
        ]],
        '3' => &[
            &[
                (0.0, 1.0),
                (1.0, 0.0),
                (3.0, 0.0),
                (4.0, 1.0),
                (4.0, 2.0),
                (3.0, 3.0),
                (1.5, 3.0),
            ],
            &[
                (3.0, 3.0),
                (4.0, 4.0),
                (4.0, 5.0),
                (3.0, 6.0),
                (1.0, 6.0),
                (0.0, 5.0),
            ],
        ],
        '4' => &[&[(3.0, 6.0), (3.0, 0.0), (0.0, 4.0), (4.0, 4.0)]],
        '5' => &[&[
            (4.0, 0.0),
            (0.0, 0.0),
            (0.0, 2.5),
            (3.0, 2.5),
            (4.0, 3.5),
            (4.0, 5.0),
            (3.0, 6.0),
            (1.0, 6.0),
            (0.0, 5.0),
        ]],
        '6' => &[&[
            (4.0, 1.0),
            (3.0, 0.0),
            (1.0, 0.0),
            (0.0, 1.0),
            (0.0, 5.0),
            (1.0, 6.0),
            (3.0, 6.0),
            (4.0, 5.0),
            (4.0, 4.0),
            (3.0, 3.0),
            (0.0, 3.0),
        ]],
        '7' => &[&[(0.0, 0.0), (4.0, 0.0), (1.5, 6.0)]],
        '8' => &[
            &[
                (1.0, 0.0),
                (3.0, 0.0),
                (4.0, 1.0),
                (4.0, 2.0),
                (3.0, 3.0),
                (1.0, 3.0),
                (0.0, 2.0),
                (0.0, 1.0),
                (1.0, 0.0),
            ],
            &[
                (1.0, 3.0),
                (0.0, 4.0),
                (0.0, 5.0),
                (1.0, 6.0),
                (3.0, 6.0),
                (4.0, 5.0),
                (4.0, 4.0),
                (3.0, 3.0),
            ],
        ],
        '9' => &[&[
            (0.0, 5.0),
            (1.0, 6.0),
            (3.0, 6.0),
            (4.0, 5.0),
            (4.0, 1.0),
            (3.0, 0.0),
            (1.0, 0.0),
            (0.0, 1.0),
            (0.0, 2.0),
            (1.0, 3.0),
            (4.0, 3.0),
        ]],
        '-' => &[&[(1.0, 3.0), (3.0, 3.0)]],
        '.' => &[&[(2.0, 5.6), (2.0, 6.0)]],
        _ => return None,
    };
    Some(strokes)
}

/// Every character the font can draw.
pub const CHARACTERS: &str = " ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-.";

/// The width of `text` set with capitals `cap_height` high: from the left
/// edge of the first glyph to the right edge of the last.
pub fn text_width(text: &str, cap_height: f64) -> f64 {
    let count = text.chars().count();
    if count == 0 {
        return 0.0;
    }
    (ADVANCE * (count - 1) as f64 + GLYPH_WIDTH) * cap_height / CAP_HEIGHT
}

/// The pen strokes of `text` set on one line, as polylines.
///
/// `origin` is the top-left corner of the first glyph: the top of its
/// capitals, not the baseline. Capitals are `cap_height` high. Fails if
/// `text` has a character the font does not have.
pub fn text_strokes(text: &str, origin: Point, cap_height: f64) -> Result<Vec<Vec<Point>>> {
    let scale = cap_height / CAP_HEIGHT;
    let mut strokes = Vec::new();
    for (index, character) in text.chars().enumerate() {
        let glyph = glyph(character).ok_or_else(|| {
            Error::invalid(
                "fixture text",
                "",
                format!("the fixture font has no glyph for {character:?}"),
            )
        })?;
        let left = origin.x + ADVANCE * index as f64 * scale;
        for stroke in glyph {
            strokes.push(
                stroke
                    .iter()
                    .map(|&(x, y)| Point::new(left + x * scale, origin.y + y * scale))
                    .collect(),
            );
        }
    }
    Ok(strokes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_character_has_a_glyph_on_the_grid() {
        for character in CHARACTERS.chars() {
            let glyph = glyph(character).unwrap_or_else(|| panic!("no glyph for {character:?}"));
            assert_eq!(glyph.is_empty(), character == ' ', "{character:?}");
            for stroke in glyph {
                assert!(stroke.len() >= 2, "{character:?} has a stroke of one point");
                for &(x, y) in *stroke {
                    assert!((0.0..=GLYPH_WIDTH).contains(&x), "{character:?} x = {x}");
                    assert!((0.0..=CAP_HEIGHT).contains(&y), "{character:?} y = {y}");
                }
                for pair in stroke.windows(2) {
                    assert_ne!(pair[0], pair[1], "{character:?} repeats a point");
                }
            }
        }
        assert_eq!(CHARACTERS.chars().count(), 39);
    }

    #[test]
    fn no_two_characters_share_a_glyph() {
        let characters: Vec<char> = CHARACTERS.chars().collect();
        for (index, &a) in characters.iter().enumerate() {
            for &b in &characters[..index] {
                assert_ne!(glyph(a), glyph(b), "{a:?} and {b:?} look the same");
            }
        }
    }

    #[test]
    fn letters_that_stand_on_the_baseline_reach_it() {
        // Every letter and digit touches both the cap line and the baseline.
        for character in CHARACTERS.chars().filter(char::is_ascii_alphanumeric) {
            let points = || {
                glyph(character)
                    .unwrap()
                    .iter()
                    .flat_map(|stroke| stroke.iter())
            };
            assert!(
                points().any(|&(_, y)| y == 0.0),
                "{character:?} misses the cap line"
            );
            assert!(
                points().any(|&(_, y)| y == CAP_HEIGHT),
                "{character:?} misses the baseline"
            );
        }
    }

    #[test]
    fn unknown_characters_are_refused() {
        assert!(glyph('a').is_none());
        assert!(glyph('é').is_none());
        let error = text_strokes("Hi", Point::ZERO, 6.0).unwrap_err();
        assert!(error.to_string().contains("'i'"), "{error}");
    }

    #[test]
    fn text_is_scaled_and_placed() {
        // "L" at twice the grid size, moved to (10, 20).
        let strokes = text_strokes("L", Point::new(10.0, 20.0), 12.0).unwrap();
        assert_eq!(
            strokes,
            [vec![
                Point::new(10.0, 20.0),
                Point::new(10.0, 32.0),
                Point::new(18.0, 32.0)
            ]]
        );
    }

    #[test]
    fn glyphs_advance_along_the_line() {
        let strokes = text_strokes("LL", Point::ZERO, CAP_HEIGHT).unwrap();
        assert_eq!(strokes.len(), 2);
        assert_eq!(strokes[1][0], Point::new(ADVANCE, 0.0));
        // A space takes room but draws nothing.
        let spaced = text_strokes("L L", Point::ZERO, CAP_HEIGHT).unwrap();
        assert_eq!(spaced.len(), 2);
        assert_eq!(spaced[1][0], Point::new(2.0 * ADVANCE, 0.0));
    }

    #[test]
    fn width_matches_the_strokes() {
        assert_eq!(text_width("", 6.0), 0.0);
        assert_eq!(text_width("H", 6.0), 4.0);
        assert_eq!(text_width("HH", 6.0), 9.5);
        assert_eq!(text_width("HH", 12.0), 19.0);
        for text in ["EMBERLINE", "H", "HELLO 2026"] {
            let strokes = text_strokes(text, Point::ZERO, 9.0).unwrap();
            let right = strokes
                .iter()
                .flatten()
                .map(|p| p.x)
                .fold(f64::MIN, f64::max);
            assert!(right <= text_width(text, 9.0) + 1e-12, "{text}");
        }
    }
}
