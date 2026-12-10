//! Monograms: one to a few initials set as a mark.
//!
//! Two arrangements cover what is engraved on gifts:
//!
//! - **Traditional**: three initials given in the order of the name (first,
//!   middle, last) and shown as first, **last**, middle, with the last
//!   name's initial in the middle and larger than the two beside it. For a
//!   couple, the shared surname goes in the middle the same way.
//! - **Block**: the initials as they are typed, all one size.
//!
//! Either can have a ring drawn round it ([`Frame`]).
//!
//! A monogram is sized like any lettering ([`Sizing`]): a size is the
//! height of its largest capital, and a width or height is of the whole
//! mark, ring included.

use ember_core::error::{Error, Problems, Result};
use ember_core::vector::{Bounds, Contour, Path, Point};

use crate::font::Font;
use crate::lettering::{Lettering, Sizing, nothing_to_engrave};
use crate::shape::{Outlines, Replaced, Spacing, WHAT, shape_with};

/// How the initials of a monogram are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Arrangement {
    /// Three initials given as first, middle, last and shown as first,
    /// last, middle, the middle one larger. With any other number of
    /// initials this is the same as [`Arrangement::Block`], apart from the
    /// middle one of an odd number being larger.
    #[default]
    Traditional,
    /// The initials in the order given.
    Block,
}

/// How smaller initials stand beside a larger one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Level {
    /// The middles of their capitals level: the usual way.
    #[default]
    Middle,
    /// All standing on one baseline.
    Baseline,
}

/// A ring round a monogram. Both measures are in heights of the largest
/// capital, so that the ring keeps its proportion at any size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// The width of the ring's band.
    pub thickness: f64,
    /// The clear space between the letters and the inside of the ring.
    pub gap: f64,
}

impl Default for Frame {
    /// A band a twelfth of a capital wide, a quarter of a capital clear of
    /// the letters.
    fn default() -> Self {
        Self {
            thickness: 1.0 / 12.0,
            gap: 0.25,
        }
    }
}

/// The most initials a monogram may have.
pub const MAX_LETTERS: usize = 6;

/// How many times larger than the others the middle initial of a
/// traditional monogram is, unless another figure is given.
pub const TRADITIONAL_EMPHASIS: f64 = 1.5;

/// A monogram, to be set.
#[derive(Debug, Clone, PartialEq)]
pub struct Monogram {
    /// The initials. Spaces and full stops between them are passed over,
    /// so `J R G` and `J.R.G.` are `JRG`.
    pub letters: String,
    /// How they are arranged.
    pub arrangement: Arrangement,
    /// How many times larger than the others the middle initial of an odd
    /// number is: 1 for all one size.
    pub emphasis: f64,
    /// How smaller initials stand beside a larger one.
    pub level: Level,
    /// Extra space between initials, in ems of the largest; negative
    /// draws them together, as far as overlapping.
    pub spacing: f64,
    /// A ring round the monogram, if one is wanted.
    pub frame: Option<Frame>,
    /// How large the monogram is to be. A size is the height of its
    /// largest capital; a width or height is of the whole mark.
    pub sizing: Sizing,
}

impl Monogram {
    /// A traditional monogram of `letters`, which are given in the order of
    /// the name: first, middle, last.
    pub fn traditional(letters: &str, sizing: Sizing) -> Monogram {
        Monogram {
            letters: letters.to_owned(),
            arrangement: Arrangement::Traditional,
            emphasis: TRADITIONAL_EMPHASIS,
            level: Level::Middle,
            spacing: 0.0,
            frame: None,
            sizing,
        }
    }

    /// `letters` as they are typed, all one size.
    pub fn block(letters: &str, sizing: Sizing) -> Monogram {
        Monogram {
            arrangement: Arrangement::Block,
            emphasis: 1.0,
            ..Monogram::traditional(letters, sizing)
        }
    }

    /// The initials in the order they are shown.
    pub fn shown(&self) -> Vec<char> {
        let mut letters: Vec<char> = self
            .letters
            .chars()
            .filter(|character| !character.is_whitespace() && *character != '.')
            .collect();
        if self.arrangement == Arrangement::Traditional && letters.len() == 3 {
            // First, middle, last becomes first, last, middle.
            letters.swap(1, 2);
        }
        letters
    }

    /// Sets the monogram in `font`. The lettering's origin is on the
    /// baseline of the largest initial, where the first initial begins.
    ///
    /// Fails with [`Error::Invalid`], listing every problem, for numbers
    /// that are not sensible, too many initials or none, and an initial the
    /// font has no glyph for.
    pub fn set(&self, font: &Font) -> Result<Lettering> {
        let letters = self.shown();
        let mut problems = Problems::new();
        problems.scope("sizing", |p| self.sizing.collect(p));
        problems.require(
            self.emphasis.is_finite() && (1.0..=4.0).contains(&self.emphasis),
            "emphasis",
            format!("must be from 1 to 4, not {}", self.emphasis),
        );
        problems.require(
            self.spacing.is_finite() && self.spacing.abs() <= 2.0,
            "spacing",
            format!("must be between -2 and 2 ems, not {}", self.spacing),
        );
        if let Some(frame) = self.frame {
            problems.scope("frame", |p| {
                p.require(
                    frame.thickness.is_finite() && frame.thickness > 0.0 && frame.thickness <= 2.0,
                    "thickness",
                    format!(
                        "must be more than 0 and at most 2 capital heights, not {}",
                        frame.thickness
                    ),
                );
                p.require(
                    frame.gap.is_finite() && (0.0..=5.0).contains(&frame.gap),
                    "gap",
                    format!("must be from 0 to 5 capital heights, not {}", frame.gap),
                );
            });
        }
        problems.require(
            letters.len() <= MAX_LETTERS,
            "letters",
            format!(
                "{} initials are more than the {MAX_LETTERS} a monogram may have",
                letters.len()
            ),
        );
        problems.finish(WHAT)?;
        if letters.is_empty() {
            return Err(nothing_to_engrave());
        }

        let reader = font.reader();
        let metrics = font.metrics();
        let mut outlines = Outlines::new(&reader);
        // The middle initial of an odd number is the large one. Everything
        // is laid out in font units at the size of the largest.
        let middle = (letters.len() % 2 == 1 && self.emphasis > 1.0).then_some(letters.len() / 2);
        let gap = self.spacing * metrics.units_per_em;
        let mut draft: Vec<Path> = Vec::new();
        let mut replaced: Vec<Replaced> = Vec::new();

        match middle {
            // All one size: a line of text like any other, kerning and all.
            None => {
                let text: String = letters.iter().collect();
                let spacing = Spacing {
                    letter: self.spacing,
                    ..Spacing::default()
                };
                let line = shape_with(&reader, font, &text, &spacing)?;
                for glyph in &line.glyphs {
                    let at = Point::new(glyph.x, 0.0);
                    push_glyph(&mut draft, outlines.of(glyph.id), at, 1.0);
                }
                replaced = line.replaced;
            }
            // A large one in the middle: each initial placed at its own
            // size. Kerning is between letters of one size, and there are
            // no two of those side by side.
            Some(middle) => {
                let small = 1.0 / self.emphasis;
                let mut pen = 0.0;
                for (index, &letter) in letters.iter().enumerate() {
                    let line = shape_with(&reader, font, &letter.to_string(), &Spacing::default())?;
                    let scale = if index == middle { 1.0 } else { small };
                    let lift = match self.level {
                        Level::Baseline => 0.0,
                        // A smaller capital is raised by half of what it
                        // falls short.
                        Level::Middle => metrics.cap_height * (1.0 - scale) / 2.0,
                    };
                    for glyph in &line.glyphs {
                        // In units of this initial's own size, so that
                        // scaling it puts it at `pen`, raised by `lift`.
                        let at = Point::new(pen / scale + glyph.x, -lift / scale);
                        push_glyph(&mut draft, outlines.of(glyph.id), at, scale);
                    }
                    pen += line.advance * scale + gap;
                    for entry in line.replaced {
                        if !replaced.contains(&entry) {
                            replaced.push(entry);
                        }
                    }
                }
            }
        }

        let mut ink = bounds_of(&draft).ok_or_else(nothing_to_engrave)?;
        if let Some(frame) = self.frame {
            let ring = ring_round(&draft, &ink, &frame, metrics.cap_height);
            draft.push(ring);
            ink = bounds_of(&draft).unwrap_or(ink);
        }
        let scale = self.sizing.scale(&metrics, ink.width(), ink.height());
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

/// Adds a glyph's outline to `draft`: each point `p` becomes
/// `(p + at) * scale`. A glyph that draws nothing adds nothing.
fn push_glyph(draft: &mut Vec<Path>, contours: &[Contour], at: Point, scale: f64) {
    if contours.is_empty() {
        return;
    }
    draft.push(Path::new(
        contours
            .iter()
            .map(|contour| contour.map_points(|point| (point + at) * scale))
            .collect(),
    ));
}

fn bounds_of(paths: &[Path]) -> Option<Bounds> {
    paths.iter().filter_map(Path::bounds).reduce(Bounds::union)
}

/// The offset of a cubic's control points that makes four of them the
/// closest fit to a circle of radius 1: four thirds of the tangent of an
/// eighth of a turn.
const KAPPA: f64 = 0.552_284_749_830_793_4;

/// A circle of `radius` about `centre` as four cubics, running clockwise as
/// drawn.
pub(crate) fn circle(centre: Point, radius: f64) -> Contour {
    let k = KAPPA * radius;
    let at = |dx: f64, dy: f64| Point::new(centre.x + dx, centre.y + dy);
    Contour::new(at(radius, 0.0))
        .cubic_to(at(radius, k), at(k, radius), at(0.0, radius))
        .cubic_to(at(-k, radius), at(-radius, k), at(-radius, 0.0))
        .cubic_to(at(-radius, -k), at(-k, -radius), at(0.0, -radius))
        .cubic_to(at(k, -radius), at(radius, -k), at(radius, 0.0))
        .close()
}

/// A ring round the ink of `paths`: centred on the middle of the ink's box,
/// its inside clear of the furthest point of the ink by the frame's gap.
fn ring_round(paths: &[Path], ink: &Bounds, frame: &Frame, cap_height: f64) -> Path {
    let centre = ink.min.lerp(ink.max, 0.5);
    // The furthest the ink reaches from the centre, measured on the
    // outlines themselves; a hundredth of a capital is close enough for a
    // clearance.
    let reach = paths
        .iter()
        .flat_map(|path| &path.contours)
        .flat_map(|contour| contour.flatten(cap_height / 100.0))
        .map(|point| point.distance(centre))
        .fold(0.0, f64::max);
    let inner = reach + frame.gap * cap_height;
    let outer = inner + frame.thickness * cap_height;
    Path::new(vec![
        circle(centre, outer),
        circle(centre, inner).reversed(),
    ])
}

/// The initials of a name: the first letter of each word, in capitals.
/// `Jeffrey Robert Gruber` gives `JRG`; a word that does not begin with a
/// letter gives nothing.
pub fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|word| word.chars().next())
        .filter(|first| first.is_alphabetic())
        .filter_map(|first| first.to_uppercase().next())
        .collect()
}

/// The error for a monogram asked for from a name with no letters in it.
pub fn no_initials(name: &str) -> Error {
    Error::invalid(
        WHAT,
        "",
        format!("{name:?} has no initials: none of its words begins with a letter"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lettering::TextSize;
    use crate::testfont::blocks_font;
    use ember_core::units::Mm;

    /// Capitals 7 mm tall in the test font: a hundredth of a millimetre to
    /// the font unit.
    fn seven() -> Sizing {
        Sizing::of(TextSize::CapHeight(Mm::new(7.0)))
    }

    fn near(a: Point, b: Point) -> bool {
        a.distance(b) < 1e-9
    }

    fn assert_box(path: &Path, min: (f64, f64), max: (f64, f64)) {
        let bounds = path.bounds().unwrap();
        assert!(
            near(bounds.min, Point::new(min.0, min.1))
                && near(bounds.max, Point::new(max.0, max.1)),
            "expected {min:?} to {max:?}, got {:?} to {:?}",
            bounds.min,
            bounds.max
        );
    }

    #[test]
    fn a_traditional_monogram_puts_the_last_initial_in_the_middle_and_larger() {
        // First H, middle I, last o: shown H o I.
        let monogram = Monogram::traditional("HIo", seven());
        assert_eq!(monogram.shown(), ['H', 'o', 'I']);
        let lettering = monogram.set(&blocks_font()).unwrap();
        assert_eq!(lettering.paths.len(), 3);
        assert!((lettering.cap_height_mm - 7.0).abs() < 1e-12);

        // The side letters are two thirds of the size. H: a block from 50
        // to 650 units of a 700 advance, 700 tall, at two thirds; raised
        // so that its middle is level with the middle of a full capital.
        let third = 7.0 / 3.0;
        assert_box(
            &lettering.paths[0],
            (0.5 * 2.0 / 3.0, -3.5 - third),
            (6.5 * 2.0 / 3.0, -3.5 + third),
        );
        // The ring o at full size, after the H's advance of 7 * 2/3 mm:
        // from 50 to 550 units of it and 500 tall.
        let start = 7.0 * 2.0 / 3.0;
        assert_box(&lettering.paths[1], (start + 0.5, -5.0), (start + 5.5, 0.0));
        assert_eq!(lettering.paths[1].contours.len(), 2);
        // The I after the o's advance of 6 mm, at two thirds.
        let start = start + 6.0;
        assert_box(
            &lettering.paths[2],
            (start + 1.0 * 2.0 / 3.0, -3.5 - third),
            (start + 2.0 * 2.0 / 3.0, -3.5 + third),
        );
    }

    #[test]
    fn smaller_initials_can_stand_on_the_baseline_instead() {
        let mut monogram = Monogram::traditional("HIo", seven());
        monogram.level = Level::Baseline;
        let lettering = monogram.set(&blocks_font()).unwrap();
        let h = lettering.paths[0].bounds().unwrap();
        assert!((h.max.y - 0.0).abs() < 1e-9 && (h.min.y + 14.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn a_block_monogram_is_the_letters_as_typed_all_one_size() {
        let lettering = Monogram::block("H.I. o", seven())
            .set(&blocks_font())
            .unwrap();
        assert_eq!(lettering.paths.len(), 3);
        assert_box(&lettering.paths[0], (0.5, -7.0), (6.5, 0.0));
        assert_box(&lettering.paths[1], (8.0, -7.0), (9.0, 0.0));
        assert_box(&lettering.paths[2], (10.5, -5.0), (15.5, 0.0));
        // It is kerned like any text: AV is drawn together by 100 units.
        let kerned = Monogram::block("AV", seven()).set(&blocks_font()).unwrap();
        assert_box(&kerned.paths[1], (6.0, -7.0), (13.0, 0.0));
    }

    #[test]
    fn one_or_two_initials_are_set_at_full_size() {
        let one = Monogram::traditional("H", seven())
            .set(&blocks_font())
            .unwrap();
        assert_box(&one.paths[0], (0.5, -7.0), (6.5, 0.0));
        // Two have no middle one: both full size, in the order given.
        let two = Monogram::traditional("HI", seven())
            .set(&blocks_font())
            .unwrap();
        assert_box(&two.paths[0], (0.5, -7.0), (6.5, 0.0));
        assert_box(&two.paths[1], (8.0, -7.0), (9.0, 0.0));
        // Five have a middle one, and are not reordered.
        let five = Monogram::traditional("HIoIH", seven());
        assert_eq!(five.shown(), ['H', 'I', 'o', 'I', 'H']);
        assert_eq!(five.set(&blocks_font()).unwrap().paths.len(), 5);
    }

    #[test]
    fn spacing_draws_the_initials_together_or_apart() {
        let mut monogram = Monogram::traditional("HIo", seven());
        let width =
            |monogram: &Monogram| monogram.set(&blocks_font()).unwrap().ink().unwrap().width();
        let plain = width(&monogram);
        monogram.spacing = 0.1;
        // A tenth of the 10 mm em at each of the two joins.
        assert!((width(&monogram) - plain - 2.0).abs() < 1e-9);
        // Drawn together by a twentieth of an em at each join.
        monogram.spacing = -0.05;
        assert!((width(&monogram) - plain + 1.0).abs() < 1e-9);
        // Drawn together until they overlap, the mark is as wide as its
        // widest reach, which is no longer the last initial's.
        monogram.spacing = -0.3;
        assert!(width(&monogram) > plain - 6.0);
    }

    #[test]
    fn a_ring_goes_round_the_monogram_clear_of_its_furthest_point() {
        let mut monogram = Monogram::block("H", seven());
        monogram.frame = Some(Frame {
            thickness: 0.1,
            gap: 0.5,
        });
        let lettering = monogram.set(&blocks_font()).unwrap();
        assert_eq!(lettering.paths.len(), 2);
        let ring = &lettering.paths[1];
        assert_eq!(ring.contours.len(), 2);
        // The H is a block of 6 by 7 mm, so its corners are half its
        // diagonal from its middle; the ring's inside is half a capital
        // (3.5 mm) further out, and its band a tenth of one (0.7 mm).
        let reach = (3.0f64 * 3.0 + 3.5 * 3.5).sqrt();
        let (inner, outer) = (reach + 3.5, reach + 3.5 + 0.7);
        let centre = Point::new(3.5, -3.5);
        let bounds = ring.bounds().unwrap();
        assert!(near(
            bounds.min,
            Point::new(centre.x - outer, centre.y - outer)
        ));
        assert!(near(
            bounds.max,
            Point::new(centre.x + outer, centre.y + outer)
        ));
        // The outside runs clockwise and the inside the other way, and the
        // band between them has the area of a ring (four cubics enclose a
        // shade more than a true circle).
        assert!(ring.contours[0].signed_area() > 0.0 && ring.contours[1].signed_area() < 0.0);
        let area = ring.contours[0].signed_area() + ring.contours[1].signed_area();
        let ring_area = std::f64::consts::PI * (outer * outer - inner * inner);
        assert!(
            (area - ring_area).abs() < ring_area * 1e-3,
            "{area} against {ring_area}"
        );

        // A width is of the whole mark, ring and all.
        monogram.sizing = Sizing::width(Mm::new(40.0));
        let fitted = monogram.set(&blocks_font()).unwrap();
        assert!((fitted.ink().unwrap().width() - 40.0).abs() < 1e-9);
        assert!((fitted.ink().unwrap().height() - 40.0).abs() < 1e-9);
    }

    #[test]
    fn a_monogram_with_nothing_in_it_or_too_much_is_refused() {
        for letters in ["", " . "] {
            let error = Monogram::traditional(letters, seven())
                .set(&blocks_font())
                .unwrap_err();
            assert!(error.to_string().contains("nothing to engrave"), "{error}");
        }
        let error = Monogram::block("HIHIHIH", seven())
            .set(&blocks_font())
            .unwrap_err();
        assert!(
            error.to_string().contains("7 initials are more than the 6"),
            "{error}"
        );
        let error = Monogram::block("HZ", seven())
            .set(&blocks_font())
            .unwrap_err();
        assert!(error.to_string().contains("no glyph for"), "{error}");

        let bad = Monogram {
            emphasis: 0.5,
            spacing: f64::NAN,
            frame: Some(Frame {
                thickness: 0.0,
                gap: -1.0,
            }),
            sizing: Sizing::default(),
            ..Monogram::traditional("H", seven())
        };
        let error = bad.set(&blocks_font()).unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(
            fields,
            [
                "sizing",
                "emphasis",
                "spacing",
                "frame.thickness",
                "frame.gap"
            ]
        );
    }

    #[test]
    fn initials_are_the_first_letters_of_a_names_words() {
        assert_eq!(initials("Jeffrey Robert Gruber"), "JRG");
        assert_eq!(initials("  ada   lovelace "), "AL");
        assert_eq!(initials("Zoë O\u{2019}Brien-Smith"), "ZO");
        assert_eq!(initials("éric 2nd (the) Łukasz"), "ÉŁ");
        assert_eq!(initials("123 !!!"), "");
        assert!(no_initials("123").to_string().contains("has no initials"));
    }

    #[test]
    fn a_circle_of_four_cubics_is_round_to_a_fraction_of_a_thousandth() {
        let ring = circle(Point::new(10.0, -5.0), 20.0);
        for point in ring.flatten(1e-4) {
            let distance = point.distance(Point::new(10.0, -5.0));
            assert!((distance - 20.0).abs() < 20.0 * 3e-4, "{distance}");
        }
        assert!(ring.signed_area() > 0.0);
    }
}
