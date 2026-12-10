//! The text and line-width card: how small the material lets text, lines
//! and gaps go.
//!
//! It is vector artwork, because names and logos are engraved as vectors:
//! filled, or scored along a single line. One layer, so one set of settings.
//!
//! Filled, the card holds a line of text at each of several heights, each
//! with its height lettered beside it; a row of upright bars and a block
//! with upright slots of the same widths; and bars and slots lying down,
//! since a beam that scans across treats the two differently.
//!
//! Scored, the text is single pen lines, and the bars are pairs of lines
//! set as far apart as the width they are labelled with: the test there is
//! when two scored lines run into one.

use ember_core::error::{Error, Problems, Result};
use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::vector::{Contour, Path, Point, VectorArt, VectorLayer};

use super::{Artwork, Card, Sheet, checked_note};
use crate::lettering::{self, Style};

/// The text set at every height.
const SAMPLE: &str = "ENGRAVING 0123";

/// The height of the card's own labels, in millimetres.
const LABEL_MM: f64 = 2.0;

/// The length of a test bar, in millimetres.
const BAR_MM: f64 = 8.0;

/// The space left round the card, in millimetres.
const MARGIN_MM: f64 = 2.0;

/// What a text and line-width card is made to.
#[derive(Debug, Clone, PartialEq)]
pub struct LegibilitySpec {
    /// Filled ([`Operation::FillEngrave`]) or scored ([`Operation::Score`]).
    pub operation: Operation,
    /// The heights of text to try, in millimetres.
    pub text_heights_mm: Vec<f64>,
    /// The widths of line and gap to try, in millimetres.
    pub widths_mm: Vec<f64>,
    /// A line lettered at the foot of the card.
    pub note: Option<String>,
}

impl LegibilitySpec {
    /// Text from 1 to 5 mm and lines from 0.05 to 1 mm.
    pub fn new(operation: Operation) -> Self {
        Self {
            operation,
            text_heights_mm: vec![1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0],
            widths_mm: vec![0.05, 0.1, 0.15, 0.2, 0.3, 0.4, 0.5, 0.75, 1.0],
            note: None,
        }
    }
}

/// A number as a label letters it: `2.5`, `0.05`, `3`.
fn number(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Contour {
    Contour::new(Point::new(x, y))
        .line_to(Point::new(x + width, y))
        .line_to(Point::new(x + width, y + height))
        .line_to(Point::new(x, y + height))
        .close()
}

/// Draws the card's artwork in one of its two forms.
struct Pen {
    filled: bool,
    paths: Vec<Path>,
    right: f64,
}

impl Pen {
    /// Letters `text` with the top-left of its ink at `(x, y)`.
    fn text(&mut self, text: &str, x: f64, y: f64, height: f64) -> Result<f64> {
        let style = Style::of_height(height);
        let origin = Point::new(x, y);
        if self.filled {
            self.paths.extend(lettering::outlines(text, origin, style)?);
        } else {
            for line in lettering::centre_lines(text, origin, style)? {
                self.line(&line);
            }
        }
        let width = lettering::width(text, style)?;
        self.right = self.right.max(x + width);
        Ok(width)
    }

    /// An open pen line through `points`.
    fn line(&mut self, points: &[Point]) {
        let Some((&start, rest)) = points.split_first() else {
            return;
        };
        let mut contour = Contour::new(start);
        for &point in rest {
            contour = contour.line_to(point);
        }
        if !rest.is_empty() {
            self.paths.push(Path::from(contour));
        }
    }

    /// A bar `width` by `height` with its top-left corner at `(x, y)`:
    /// filled, or as the two long sides of it scored.
    fn bar(&mut self, x: f64, y: f64, width: f64, height: f64) {
        if self.filled {
            self.paths.push(Path::from(rectangle(x, y, width, height)));
        } else if width >= height {
            self.line(&[Point::new(x, y), Point::new(x + width, y)]);
            self.line(&[Point::new(x, y + height), Point::new(x + width, y + height)]);
        } else {
            self.line(&[Point::new(x, y), Point::new(x, y + height)]);
            self.line(&[Point::new(x + width, y), Point::new(x + width, y + height)]);
        }
        self.right = self.right.max(x + width);
    }

    /// A solid block with `slots` cut out of it. Filled only.
    fn block(&mut self, x: f64, y: f64, width: f64, height: f64, slots: &[(f64, f64, f64, f64)]) {
        let mut contours = vec![rectangle(x, y, width, height)];
        for &(slot_x, slot_y, slot_width, slot_height) in slots {
            // A hole runs the other way round.
            contours.push(rectangle(slot_x, slot_y, slot_width, slot_height).reversed());
        }
        self.paths.push(Path::new(contours));
        self.right = self.right.max(x + width);
    }
}

/// Makes a text and line-width card.
pub fn legibility(spec: &LegibilitySpec) -> Result<Card> {
    let filled = match spec.operation {
        Operation::FillEngrave => true,
        Operation::Score => false,
        other => {
            return Err(Error::invalid(
                "legibility card",
                "operation",
                format!("the card is filled or scored, not engraved as {other}"),
            ));
        }
    };
    let mut problems = Problems::new();
    let listed = |problems: &mut Problems, name: &str, values: &[f64], low: f64, high: f64| {
        problems.require(
            (1..=12).contains(&values.len()),
            name,
            "must list from 1 to 12 values",
        );
        for (index, value) in values.iter().enumerate() {
            problems.require(
                value.is_finite() && (low..=high).contains(value),
                &format!("{name}[{index}]"),
                format!("must be from {low} to {high} mm"),
            );
        }
    };
    listed(
        &mut problems,
        "text_heights_mm",
        &spec.text_heights_mm,
        0.5,
        20.0,
    );
    listed(&mut problems, "widths_mm", &spec.widths_mm, 0.01, 3.0);
    problems.finish("legibility card")?;
    let note = checked_note(spec.note.as_deref())?;

    let mut pen = Pen {
        filled,
        paths: Vec::new(),
        right: 0.0,
    };
    let left = MARGIN_MM;
    let mut y = MARGIN_MM;

    pen.text(
        if filled {
            "TEXT AND LINES  FILLED"
        } else {
            "TEXT AND LINES  SCORED"
        },
        left,
        y,
        2.5,
    )?;
    y += 2.5 + 2.0;

    // Text at each height, its height lettered before it on the same line.
    for &height in &spec.text_heights_mm {
        let row = height.max(LABEL_MM);
        pen.text(&number(height), left, y + row - LABEL_MM, LABEL_MM)?;
        pen.text(SAMPLE, left + 9.0, y + row - height, height)?;
        y += row + 1.5;
    }
    y += 1.5;

    // Upright bars, and under them a block with upright slots; each width
    // lettered under its column.
    let column = 6.5;
    let centre = |index: usize| left + column / 2.0 + index as f64 * column;
    for (index, &width) in spec.widths_mm.iter().enumerate() {
        pen.bar(centre(index) - width / 2.0, y, width, BAR_MM);
    }
    y += BAR_MM + 1.5;
    if filled {
        let slots: Vec<_> = spec
            .widths_mm
            .iter()
            .enumerate()
            .map(|(index, &width)| (centre(index) - width / 2.0, y + 1.0, width, BAR_MM - 2.0))
            .collect();
        pen.block(
            left,
            y,
            column * spec.widths_mm.len() as f64,
            BAR_MM,
            &slots,
        );
        y += BAR_MM + 1.0;
    }
    for (index, &width) in spec.widths_mm.iter().enumerate() {
        let label = number(width);
        let wide = lettering::width(&label, Style::of_height(1.6))?;
        pen.text(&label, centre(index) - wide / 2.0, y, 1.6)?;
    }
    y += 1.6 + 3.0;

    // The same lying down: bars at the left, a block with slots beside
    // them, each width lettered at the end of its row.
    let pitch = 3.2;
    let rows = spec.widths_mm.len() as f64;
    let block_left = left + BAR_MM + 2.0;
    let label_left = if filled {
        block_left + BAR_MM + 2.0 + 2.0
    } else {
        block_left
    };
    let middle = |index: usize| y + pitch / 2.0 + index as f64 * pitch;
    for (index, &width) in spec.widths_mm.iter().enumerate() {
        pen.bar(left, middle(index) - width / 2.0, BAR_MM, width);
        pen.text(&number(width), label_left, middle(index) - 0.8, 1.6)?;
    }
    if filled {
        let slots: Vec<_> = spec
            .widths_mm
            .iter()
            .enumerate()
            .map(|(index, &width)| (block_left + 1.0, middle(index) - width / 2.0, BAR_MM, width))
            .collect();
        pen.block(block_left, y, BAR_MM + 2.0, rows * pitch, &slots);
    }
    y += rows * pitch + 1.5;

    if let Some(note) = &note {
        pen.text(note, left, y, LABEL_MM)?;
        y += LABEL_MM + 1.5;
    }

    let art = VectorArt {
        size_mm: Size::new(pen.right + MARGIN_MM, y - 1.5 + MARGIN_MM),
        layers: vec![VectorLayer {
            name: if filled {
                "Legibility, filled"
            } else {
                "Legibility, scored"
            }
            .to_owned(),
            operation: spec.operation,
            paths: pen.paths,
        }],
    };
    art.validate()?;
    let kind = if filled { "filled" } else { "scored" };
    Ok(Card {
        title: format!("Text and line widths, {kind}"),
        sheets: vec![Sheet {
            name: format!("legibility-{kind}"),
            how: if filled {
                "one layer, engraved as a fill at the power, speed and lines per cm found for \
                 this material"
                    .to_owned()
            } else {
                "one layer, scored at the power and speed found for this material".to_owned()
            },
            artwork: Artwork::Art(art),
        }],
        steps: vec![
            "Engrave the card on the material.".to_owned(),
            if filled {
                "Read off the smallest text that is still clean, the thinnest bar that holds \
                 and the narrowest slot that stays open, upright and lying down."
                    .to_owned()
            } else {
                "Read off the smallest text that is still clean, and the closest pair of \
                 lines that still shows as two."
                    .to_owned()
            },
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn art(card: &Card) -> &VectorArt {
        match &card.sheets[0].artwork {
            Artwork::Art(art) => art,
            Artwork::Burn(_) => panic!("the legibility card is vector artwork"),
        }
    }

    #[test]
    fn the_filled_card_is_valid_artwork_of_a_small_size() {
        let card = legibility(&LegibilitySpec::new(Operation::FillEngrave)).unwrap();
        let art = art(&card);
        art.validate().unwrap();
        assert_eq!(art.layers.len(), 1);
        assert_eq!(art.layers[0].operation, Operation::FillEngrave);
        let (width, height) = (art.size_mm.width.get(), art.size_mm.height.get());
        assert!(
            (60.0..95.0).contains(&width) && (80.0..110.0).contains(&height),
            "{}",
            art.size_mm
        );
        // Everything drawn keeps the margin.
        let bounds = art.bounds().unwrap();
        assert!(bounds.min.x >= MARGIN_MM - 1e-9 && bounds.min.y >= MARGIN_MM - 1e-9);
        // Lettering is drawn a hair inside its nominal width.
        assert!((width - bounds.max.x - MARGIN_MM).abs() < 0.05);
        // Every contour is closed, as a fill needs.
        assert!(
            art.layers[0]
                .paths
                .iter()
                .flat_map(|path| &path.contours)
                .all(|contour| contour.closed)
        );
        assert_eq!(card.sheets[0].name, "legibility-filled");
        assert_eq!(
            card,
            legibility(&LegibilitySpec::new(Operation::FillEngrave)).unwrap()
        );
    }

    #[test]
    fn every_bar_and_slot_is_the_width_it_is_labelled() {
        let spec = LegibilitySpec::new(Operation::FillEngrave);
        let card = legibility(&spec).unwrap();
        let paths = &art(&card).layers[0].paths;
        // Bars are plain rectangles: four straight sides, one contour.
        let bars: Vec<(f64, f64)> = paths
            .iter()
            .filter(|path| path.contours.len() == 1 && path.contours[0].segments.len() == 3)
            .map(|path| {
                let bounds = path.bounds().unwrap();
                (bounds.width(), bounds.height())
            })
            .collect();
        for &width in &spec.widths_mm {
            let upright = bars
                .iter()
                .any(|&(w, h)| (w - width).abs() < 1e-9 && (h - BAR_MM).abs() < 1e-9);
            let lying = bars
                .iter()
                .any(|&(w, h)| (h - width).abs() < 1e-9 && (w - BAR_MM).abs() < 1e-9);
            assert!(upright && lying, "bars {width} mm wide");
        }
        // The two blocks have a slot for each width, running the other
        // way round from the block itself.
        let blocks: Vec<&Path> = paths
            .iter()
            .filter(|path| path.contours.len() == 1 + spec.widths_mm.len())
            .collect();
        assert_eq!(blocks.len(), 2);
        for block in blocks {
            assert!(block.contours[0].signed_area() > 0.0);
            for (slot, &width) in block.contours[1..].iter().zip(&spec.widths_mm) {
                assert!(slot.signed_area() < 0.0);
                let bounds = slot.bounds();
                let narrow = bounds.width().min(bounds.height());
                assert!((narrow - width).abs() < 1e-9, "slot of {width}");
            }
        }
    }

    #[test]
    fn the_scored_card_is_open_lines() {
        let card = legibility(&LegibilitySpec::new(Operation::Score)).unwrap();
        let art = art(&card);
        art.validate().unwrap();
        assert_eq!(art.layers[0].operation, Operation::Score);
        assert!(
            art.layers[0]
                .paths
                .iter()
                .flat_map(|path| &path.contours)
                .all(|contour| !contour.closed)
        );
        assert_eq!(card.sheets[0].name, "legibility-scored");
        assert!(card.steps[1].contains("still shows as two"));
    }

    #[test]
    fn the_sizes_can_be_chosen_and_are_checked() {
        let spec = LegibilitySpec {
            text_heights_mm: vec![3.0],
            widths_mm: vec![0.2, 0.4],
            note: Some("slate".to_owned()),
            ..LegibilitySpec::new(Operation::FillEngrave)
        };
        let small = legibility(&spec).unwrap();
        assert!(art(&small).size_mm.height.get() < 60.0);
        for (bad, field) in [
            (
                LegibilitySpec {
                    text_heights_mm: vec![],
                    ..spec.clone()
                },
                "text_heights_mm",
            ),
            (
                LegibilitySpec {
                    text_heights_mm: vec![0.1],
                    ..spec.clone()
                },
                "text_heights_mm[0]",
            ),
            (
                LegibilitySpec {
                    widths_mm: vec![0.2, 9.0],
                    ..spec.clone()
                },
                "widths_mm[1]",
            ),
            (
                LegibilitySpec {
                    widths_mm: vec![f64::NAN],
                    ..spec.clone()
                },
                "widths_mm[0]",
            ),
            (
                LegibilitySpec {
                    operation: Operation::DitherEngrave,
                    ..spec.clone()
                },
                "operation",
            ),
            (
                LegibilitySpec {
                    note: Some("\u{e9}".to_owned()),
                    ..spec.clone()
                },
                "note",
            ),
        ] {
            let error = legibility(&bad).unwrap_err();
            assert_eq!(error.problems()[0].field, field, "{error}");
        }
        assert_eq!(number(2.5), "2.5");
        assert_eq!(number(0.05), "0.05");
        assert_eq!(number(3.0), "3");
    }
}
