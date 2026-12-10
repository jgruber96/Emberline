//! Straight text: one line, or several one under another.
//!
//! ```
//! use ember_core::units::Mm;
//! use ember_text::bundled;
//! use ember_text::lettering::{Page, Sizing, TextSize};
//! use ember_text::straight::Straight;
//!
//! # fn main() -> ember_core::Result<()> {
//! let font = bundled::default().font()?;
//! // Capitals 8 mm tall, and the whole no wider than 60 mm.
//! let sizing = Sizing::of(TextSize::CapHeight(Mm::new(8.0))).within_width(Mm::new(60.0));
//! let lettering = Straight::new("The Smiths\nEst. 2015", sizing).set(&font)?;
//! let art = lettering.to_art(&Page::default())?;
//! assert!(art.size_mm.width.get() <= 60.0 + 1e-9);
//! # Ok(())
//! # }
//! ```

use ember_core::error::{Error, Problems, Result};
use ember_core::vector::{Bounds, Path, Point};

use crate::font::Font;
use crate::lettering::{Lettering, Sizing, nothing_to_engrave};
use crate::shape::{Line, Outlines, Replaced, Spacing, WHAT, shape_with};

/// How the lines of a text of several lines are lined up with each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    /// Every line begins at the left.
    Left,
    /// Every line is centred on the widest.
    #[default]
    Center,
    /// Every line ends at the right.
    Right,
}

/// The most lines one text may have.
pub const MAX_LINES: usize = 100;

/// The largest line spacing accepted, as a multiple of the font's own.
const MAX_LINE_SPACING: f64 = 10.0;

/// Straight text, to be set.
#[derive(Debug, Clone, PartialEq)]
pub struct Straight {
    /// The lines, top first. A line may be empty, which leaves a gap.
    pub lines: Vec<String>,
    /// How the lines are lined up with each other. Lines are measured by
    /// their width as text (from where the first letter begins to where
    /// the pen ends), not by their ink, as type is always aligned.
    pub align: Align,
    /// The distance between baselines, as a multiple of the font's own
    /// line height: 1 is single spacing.
    pub line_spacing: f64,
    /// The spacing of letters and words.
    pub spacing: Spacing,
    /// How large the lettering is to be.
    pub sizing: Sizing,
}

impl Straight {
    /// `text`, with a line for each line of it, centred, at the font's own
    /// spacing.
    pub fn new(text: &str, sizing: Sizing) -> Straight {
        Straight {
            lines: text.lines().map(str::to_owned).collect(),
            align: Align::default(),
            line_spacing: 1.0,
            spacing: Spacing::default(),
            sizing,
        }
    }

    /// Sets the text in `font`.
    ///
    /// The lettering's origin is on the first line's baseline, at the left
    /// end of the widest line.
    ///
    /// Fails with [`Error::Invalid`], listing every problem, for sizes and
    /// spacings that are not sensible numbers, for text the font cannot set
    /// (see [`crate::shape`]), and for text with nothing visible in it.
    pub fn set(&self, font: &Font) -> Result<Lettering> {
        let mut problems = Problems::new();
        problems.scope("sizing", |p| self.sizing.collect(p));
        problems.scope("spacing", |p| self.spacing.collect(p));
        problems.require(
            self.line_spacing.is_finite()
                && self.line_spacing > 0.0
                && self.line_spacing <= MAX_LINE_SPACING,
            "line_spacing",
            format!(
                "must be greater than zero and at most {MAX_LINE_SPACING}, not {}",
                self.line_spacing
            ),
        );
        problems.require(
            self.lines.len() <= MAX_LINES,
            "lines",
            format!(
                "{} lines are more than the {MAX_LINES} one text may have",
                self.lines.len()
            ),
        );
        problems.finish(WHAT)?;

        let reader = font.reader();
        let metrics = font.metrics();
        let several = self.lines.len() > 1;
        let lines: Vec<Line> = self
            .lines
            .iter()
            .enumerate()
            .map(|(index, text)| {
                shape_with(&reader, font, text, &self.spacing).map_err(|error| {
                    if several {
                        in_line(error, index)
                    } else {
                        error
                    }
                })
            })
            .collect::<Result<_>>()?;

        // Everything is laid out in font units first; the size comes last,
        // because a limit on the ink can only be met once the ink is known.
        let widest = lines.iter().map(|line| line.advance).fold(0.0, f64::max);
        let line_height = match metrics.line_height() {
            height if height > 0.0 => height,
            // A font that states no heights at all.
            _ => 1.2 * metrics.units_per_em,
        } * self.line_spacing;
        let mut outlines = Outlines::new(&reader);
        let mut draft: Vec<Path> = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            let start = match self.align {
                Align::Left => 0.0,
                Align::Center => (widest - line.advance) / 2.0,
                Align::Right => widest - line.advance,
            };
            let baseline = index as f64 * line_height;
            for glyph in &line.glyphs {
                let contours = outlines.of(glyph.id);
                if contours.is_empty() {
                    continue;
                }
                let at = Point::new(start + glyph.x, baseline);
                draft.push(Path::new(
                    contours
                        .iter()
                        .map(|contour| contour.map_points(|point| point + at))
                        .collect(),
                ));
            }
        }
        let ink = draft
            .iter()
            .filter_map(Path::bounds)
            .reduce(Bounds::union)
            .ok_or_else(nothing_to_engrave)?;

        let scale = self.sizing.scale(&metrics, ink.width(), ink.height());
        let mut replaced: Vec<Replaced> = Vec::new();
        for entry in lines.iter().flat_map(|line| &line.replaced) {
            if !replaced.contains(entry) {
                replaced.push(*entry);
            }
        }
        Ok(Lettering {
            paths: draft
                .iter()
                .map(|path| path.map_points(|point| point * scale))
                .collect(),
            font: font.label(),
            em_mm: scale * metrics.units_per_em,
            cap_height_mm: scale * metrics.cap_height,
            replaced,
        })
    }
}

/// `error`, with its problems said to be in line `index` of the text.
fn in_line(error: Error, index: usize) -> Error {
    match error {
        Error::Invalid { what, problems } => Error::Invalid {
            what,
            problems: problems
                .into_iter()
                .map(|mut problem| {
                    problem.field = if problem.field.is_empty() {
                        format!("lines[{index}]")
                    } else {
                        format!("lines[{index}].{}", problem.field)
                    };
                    problem
                })
                .collect(),
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lettering::{Page, TextSize};
    use crate::testfont::blocks_font;
    use ember_core::error::ErrorKind;
    use ember_core::units::Mm;

    /// Capitals 7 mm tall in the test font, whose capitals are 0.7 em: a
    /// 10 mm em, so a font unit is a hundredth of a millimetre.
    fn seven() -> Sizing {
        Sizing::of(TextSize::CapHeight(Mm::new(7.0)))
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn near(a: Point, b: Point) -> bool {
        a.distance(b) < 1e-9
    }

    fn set(text: &str, sizing: Sizing) -> Lettering {
        Straight::new(text, sizing).set(&blocks_font()).unwrap()
    }

    fn box_of(path: &Path) -> (Point, Point) {
        let bounds = path.bounds().unwrap();
        (bounds.min, bounds.max)
    }

    fn assert_box(path: &Path, min: (f64, f64), max: (f64, f64)) {
        let (got_min, got_max) = box_of(path);
        assert!(
            near(got_min, Point::new(min.0, min.1)) && near(got_max, Point::new(max.0, max.1)),
            "expected {min:?} to {max:?}, got {got_min:?} to {got_max:?}"
        );
    }

    #[test]
    fn letters_come_out_at_their_size_on_the_baseline() {
        let lettering = set("HI", seven());
        assert_eq!(lettering.font, "Blocks Regular");
        assert!(close(lettering.em_mm, 10.0));
        assert!(close(lettering.cap_height_mm, 7.0));
        // One path a letter. H is a block from 50 to 650 units and 700
        // tall; I a bar from 100 to 200, set 700 units on.
        assert_eq!(lettering.paths.len(), 2);
        assert_box(&lettering.paths[0], (0.5, -7.0), (6.5, 0.0));
        assert_box(&lettering.paths[1], (8.0, -7.0), (9.0, 0.0));
        // The ink is from the left of the H to the right of the I, and the
        // height of a capital.
        let ink = lettering.ink().unwrap();
        assert!(close(ink.width(), 8.5) && close(ink.height(), 7.0));
    }

    #[test]
    fn a_descender_hangs_below_the_baseline_and_a_space_draws_nothing() {
        let lettering = set("H p", seven());
        assert_eq!(lettering.paths.len(), 2);
        // H is 700 wide and the space 250: p's bar starts 100 into it.
        assert_box(&lettering.paths[1], (10.5, -5.0), (11.5, 2.0));
        let ink = lettering.ink().unwrap();
        assert!(close(ink.min.y, -7.0) && close(ink.max.y, 2.0));
    }

    #[test]
    fn the_font_size_can_be_given_instead_of_the_capital_height() {
        let by_em = set("H", Sizing::of(TextSize::Em(Mm::new(20.0))));
        assert!(close(by_em.em_mm, 20.0));
        assert!(close(by_em.cap_height_mm, 14.0));
        assert_box(&by_em.paths[0], (1.0, -14.0), (13.0, 0.0));
    }

    #[test]
    fn a_width_alone_makes_the_ink_exactly_that_wide() {
        // "HI" has ink 850 units wide.
        let lettering = set("HI", Sizing::width(Mm::new(60.0)));
        let ink = lettering.ink().unwrap();
        assert!(close(ink.width(), 60.0), "{}", ink.width());
        assert!(close(lettering.em_mm, 60.0 / 0.85));
        // A height alone likewise.
        let tall = set("Hp", Sizing::default().within_height(Mm::new(18.0)));
        let ink = tall.ink().unwrap();
        // 700 above the line and 200 below.
        assert!(close(ink.height(), 18.0));
        assert!(close(tall.em_mm, 20.0));
    }

    #[test]
    fn a_size_is_kept_unless_the_text_would_be_too_wide() {
        // At 7 mm capitals "HI" is 8.5 mm wide: it fits in 60.
        let roomy = set("HI", seven().within_width(Mm::new(60.0)));
        assert!(close(roomy.cap_height_mm, 7.0));
        // It does not fit in 4.25, and is made half the size.
        let tight = set("HI", seven().within_width(Mm::new(4.25)));
        assert!(close(tight.cap_height_mm, 3.5));
        assert!(close(tight.ink().unwrap().width(), 4.25));
    }

    #[test]
    fn spacing_and_kerning_reach_the_outlines() {
        // AV kerned by -100 units: V starts at 600.
        let kerned = set("AV", seven());
        assert_box(&kerned.paths[1], (6.0, -7.0), (13.0, 0.0));
        let mut spaced = Straight::new("AV", seven());
        spaced.spacing.kerning = false;
        spaced.spacing.letter = 0.1;
        let spaced = spaced.set(&blocks_font()).unwrap();
        assert_box(&spaced.paths[1], (8.0, -7.0), (15.0, 0.0));
    }

    #[test]
    fn lines_go_one_under_another_at_the_fonts_line_height() {
        // The font's line height is its ascent and descent: 1000 units.
        let lettering = set("H\nI", seven());
        assert_eq!(lettering.paths.len(), 2);
        assert_box(&lettering.paths[0], (0.5, -7.0), (6.5, 0.0));
        // Centred: I is 300 wide under an H of 700.
        assert_box(&lettering.paths[1], (3.0, 3.0), (4.0, 10.0));

        let mut wide = Straight::new("H\nI", seven());
        wide.line_spacing = 1.5;
        let wide = wide.set(&blocks_font()).unwrap();
        assert_box(&wide.paths[1], (3.0, 8.0), (4.0, 15.0));

        // An empty line leaves a line's gap.
        let gap = set("H\n\nI", seven());
        assert_box(&gap.paths[1], (3.0, 13.0), (4.0, 20.0));
    }

    #[test]
    fn lines_are_aligned_left_centre_or_right() {
        let place = |align: Align| {
            let mut text = Straight::new("HH\nI", seven());
            text.align = align;
            let lettering = text.set(&blocks_font()).unwrap();
            box_of(&lettering.paths[2]).0.x
        };
        // The first line is 1400 units wide and the second 300; the bar of
        // the I is 100 units into its glyph.
        assert!(close(place(Align::Left), 1.0));
        assert!(close(place(Align::Center), 6.5));
        assert!(close(place(Align::Right), 12.0));
    }

    #[test]
    fn a_ring_keeps_its_hole_and_a_curve_stays_a_curve() {
        let lettering = set("oc", seven());
        let ring = &lettering.paths[0];
        assert_eq!(ring.contours.len(), 2);
        assert!(close(ring.contours[0].signed_area(), 25.0));
        assert!(close(ring.contours[1].signed_area(), -9.0));
        let round = &lettering.paths[1];
        assert!(matches!(
            round.contours[0].segments[0],
            ember_core::vector::Segment::Cubic { .. }
        ));
    }

    #[test]
    fn the_same_text_at_twice_the_size_is_twice_as_large_everywhere() {
        let small = set("AVo p.", seven());
        let large = set("AVo p.", Sizing::of(TextSize::CapHeight(Mm::new(14.0))));
        assert_eq!(small.paths.len(), large.paths.len());
        for (small, large) in small.paths.iter().zip(&large.paths) {
            let doubled = small.map_points(|point| point * 2.0);
            for (a, b) in doubled
                .contours
                .iter()
                .flat_map(|c| c.points())
                .zip(large.contours.iter().flat_map(|c| c.points()))
            {
                assert!(near(a, b), "{a:?} against {b:?}");
            }
        }
    }

    #[test]
    fn setting_the_same_text_twice_gives_the_same_lettering() {
        assert_eq!(set("AVo p.\nHI", seven()), set("AVo p.\nHI", seven()));
    }

    #[test]
    fn text_with_nothing_visible_is_refused() {
        for text in ["", " ", "  \n ", "\u{200b}"] {
            let error = Straight::new(text, seven())
                .set(&blocks_font())
                .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Invalid);
            assert!(
                error.to_string().contains("nothing to engrave"),
                "{text:?}: {error}"
            );
        }
    }

    #[test]
    fn a_problem_in_one_line_of_several_names_the_line() {
        let error = Straight::new("H\nHZ", seven())
            .set(&blocks_font())
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid text: lines[1]: Blocks has no glyph for \u{2018}Z\u{2019} (U+005A)"
        );
        // One line alone needs no number.
        let error = Straight::new("HZ", seven())
            .set(&blocks_font())
            .unwrap_err();
        assert!(!error.to_string().contains("lines["), "{error}");
    }

    #[test]
    fn every_bad_setting_is_reported_at_once() {
        let mut text = Straight::new("H", Sizing::default());
        text.line_spacing = 0.0;
        text.spacing.letter = f64::NAN;
        let error = text.set(&blocks_font()).unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["sizing", "spacing.letter", "line_spacing"]);

        let mut many = Straight::new("H", seven());
        many.lines = vec!["H".to_owned(); MAX_LINES + 1];
        let error = many.set(&blocks_font()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("101 lines are more than the 100"),
            "{error}"
        );
    }

    #[test]
    fn replaced_characters_are_reported_once_for_the_whole_text() {
        let lettering = set("H\u{2019}\nI\u{2019}", seven());
        assert_eq!(lettering.replaced.len(), 1);
        assert_eq!(lettering.replaced[0].to, '\'');
    }

    #[test]
    fn the_lettering_becomes_valid_artwork_the_size_of_its_ink() {
        let art = set("Ho p", seven()).to_art(&Page::default()).unwrap();
        art.validate().unwrap();
        // From the left of the H at 50 units to the right of the p's bar,
        // 700 + 600 + 250 + 200 units on; from the cap line to the
        // descender.
        assert!(close(art.size_mm.width.get(), 17.0));
        assert!(close(art.size_mm.height.get(), 9.0));
        assert_eq!(art.layers[0].paths.len(), 3);
    }
}
