//! The grey ramp: a row of patches from nothing to everything, in dots or in
//! power, to be burned, photographed and read back into the material's tone
//! curve ([`crate::readback`]).
//!
//! The card is laid out for being read from a photo:
//!
//! - every patch has bare material to its left and right, at the same
//!   height, and a solid bar above and below, so that what "untouched" and
//!   "fully marked" look like is known right beside each patch, whatever the
//!   light does across the photo;
//! - a solid square in each corner marks the card's four corners, the top
//!   left one larger, so that the card's place and which way up it is can
//!   be told;
//! - the [`RampTicket`] that comes with the card says where each of those
//!   is, in millimetres, and exactly what share of dots or level of power
//!   each patch holds.

use serde::{Deserialize, Serialize};

use ember_core::error::{Error, Problems, Result};
use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::json::Document;
use ember_core::raster::{BitImage, BurnRaster};
use ember_core::units::LineInterval;

use super::{
    Area, Artwork, Board, Card, Rect, Sheet, checked_note, how_to_engrave, interval_label,
    interval_name, letter_px, letters, px,
};
use crate::screen;

/// The most patches in a row of the card.
const COLUMNS: u32 = 7;

/// What a grey ramp is made to.
#[derive(Debug, Clone, PartialEq)]
pub struct RampSpec {
    /// In dots ([`Operation::DitherEngrave`]) or in power
    /// ([`Operation::GrayscaleEngrave`]).
    pub operation: Operation,
    /// The line interval the card is engraved at.
    pub interval: LineInterval,
    /// How many patches, from nothing to everything in equal steps: 2 to 64.
    pub steps: u32,
    /// The side of a patch, in millimetres: 3 to 30.
    pub patch_mm: f64,
    /// A line engraved on the card, such as the material and the settings
    /// it is burned with, so that the card says what it is a year on.
    pub note: Option<String>,
}

impl RampSpec {
    /// A ramp of 21 patches of 6 mm: steps of 5%, on a card about 66 by
    /// 50 mm.
    pub fn new(operation: Operation, interval: LineInterval) -> Self {
        Self {
            operation,
            interval,
            steps: 21,
            patch_mm: 6.0,
            note: None,
        }
    }
}

/// What reading a burned ramp back needs to know of the card: where its
/// patches are and what each holds. It is written beside the card as a
/// document, and read with the photo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RampTicket {
    /// Dots or power.
    pub operation: Operation,
    /// The line interval the card was made for.
    pub line_interval_mm: LineInterval,
    /// The size of the card. Its four corners are the outer corners of its
    /// four corner squares.
    pub size_mm: Size,
    /// The side of the larger square in the top-left corner; the other
    /// three are `corner_mm`.
    pub first_corner_mm: f64,
    /// The side of the three smaller corner squares.
    pub corner_mm: f64,
    /// The patches, from nothing to everything.
    pub steps: Vec<RampStep>,
}

/// One patch of a ramp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RampStep {
    /// What is lettered under the patch: its share in per cent.
    pub label: String,
    /// What the patch asks of the laser, 0 to 1: exactly the share of its
    /// pixels that are on, or its level of power.
    pub burn: f64,
    /// The patch.
    pub patch_mm: Area,
    /// Bare material beside the patch.
    pub untouched_mm: Vec<Area>,
    /// Solid mark above and below the patch.
    pub full_mm: Vec<Area>,
}

impl Document for RampTicket {
    const FORMAT: &'static str = "emberline.ramp-card";
    const VERSION: u32 = 1;
}

impl RampTicket {
    /// Checks that the ticket describes a card that can be read: listing
    /// every problem found.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        problems.require(
            self.operation.is_raster(),
            "operation",
            "a ramp is engraved in dots or in power",
        );
        problems.require(
            self.size_mm.is_positive(),
            "size_mm",
            "must be greater than zero",
        );
        problems.require(
            self.steps.len() >= 2,
            "steps",
            "must have at least two patches",
        );
        let (width, height) = (self.size_mm.width.get(), self.size_mm.height.get());
        let on_card = |area: &Area| {
            let numbers = [area.x, area.y, area.width, area.height];
            numbers.iter().all(|value| value.is_finite())
                && area.width > 0.0
                && area.height > 0.0
                && area.x >= 0.0
                && area.y >= 0.0
                && area.x + area.width <= width + 1e-6
                && area.y + area.height <= height + 1e-6
        };
        for (index, step) in self.steps.iter().enumerate() {
            problems.scope(&format!("steps[{index}]"), |p| {
                p.require(
                    step.burn.is_finite() && (0.0..=1.0).contains(&step.burn),
                    "burn",
                    "must be between 0 and 1",
                );
                p.require(
                    index == 0 || step.burn > self.steps[index - 1].burn,
                    "burn",
                    "must be greater than the patch before",
                );
                p.require(on_card(&step.patch_mm), "patch_mm", "must lie on the card");
                p.require(
                    !step.untouched_mm.is_empty() && step.untouched_mm.iter().all(on_card),
                    "untouched_mm",
                    "must name bare material on the card",
                );
                p.require(
                    !step.full_mm.is_empty() && step.full_mm.iter().all(on_card),
                    "full_mm",
                    "must name solid mark on the card",
                );
            });
        }
        if let (Some(first), Some(last)) = (self.steps.first(), self.steps.last()) {
            problems.require(
                first.burn == 0.0,
                "steps",
                "must begin with a patch of nothing",
            );
            problems.require(
                last.burn == 1.0,
                "steps",
                "must end with a patch of everything",
            );
        }
        problems.finish("ramp card")
    }
}

/// A grey ramp: the card and its ticket.
#[derive(Debug, Clone, PartialEq)]
pub struct Ramp {
    /// The card: one raster to burn.
    pub card: Card,
    /// What reading it back needs.
    pub ticket: RampTicket,
}

/// Where everything on the card is, in pixels.
struct Layout {
    width: u32,
    height: u32,
    first_corner: u32,
    corner: u32,
    title: (u32, u32),
    note: (u32, u32),
    bars: Vec<Rect>,
    patches: Vec<Patch>,
}

struct Patch {
    rect: Rect,
    label: (u32, u32),
    untouched: Vec<Rect>,
    full: Vec<Rect>,
}

/// Makes a grey ramp.
pub fn ramp(spec: &RampSpec) -> Result<Ramp> {
    let pitch = spec.interval;
    let dots = match spec.operation {
        Operation::DitherEngrave => true,
        Operation::GrayscaleEngrave => false,
        other => {
            return Err(Error::invalid(
                "ramp card",
                "operation",
                format!("a ramp is engraved in dots or in power, not as {other}"),
            ));
        }
    };
    let mut problems = Problems::new();
    problems.require(
        (2..=64).contains(&spec.steps),
        "steps",
        "must be from 2 to 64",
    );
    problems.require(
        spec.patch_mm.is_finite() && (3.0..=30.0).contains(&spec.patch_mm),
        "patch_mm",
        "must be from 3 to 30 mm",
    );
    problems.finish("ramp card")?;
    // In dots a patch is a whole number of the screen's tiles across, so
    // that it holds exactly the share it is asked for.
    let asked = px(pitch, spec.patch_mm);
    if dots && asked < screen::TILE {
        return Err(Error::invalid(
            "ramp card",
            "patch_mm",
            format!(
                "a patch of {} mm is only {asked} lines across at {pitch}, too few to hold a \
                 share of dots; make the patches larger or the interval finer",
                spec.patch_mm
            ),
        ));
    }
    let patch = if dots {
        let tiles = (f64::from(asked) / f64::from(screen::TILE)).round();
        (tiles as u32) * screen::TILE
    } else {
        asked
    };
    let note = checked_note(spec.note.as_deref())?;

    // What the card says of itself.
    let title = format!(
        "RAMP {} {}",
        if dots { "DOTS" } else { "POWER" },
        interval_label(pitch)
    );
    let letter = letter_px(pitch, 2.0);
    let title_bits = letters(&title, letter_px(pitch, 2.5))?;
    let note_bits = note
        .as_deref()
        .map(|note| letters(note, letter))
        .transpose()?;

    // What each patch holds, and its label.
    let last = f64::from(spec.steps - 1);
    let shares: Vec<f64> = (0..spec.steps).map(|step| f64::from(step) / last).collect();
    let labels: Vec<BitImage> = shares
        .iter()
        .map(|share| letters(&format!("{}", (share * 100.0).round()), letter))
        .collect::<Result<_>>()?;

    let layout = lay_out(
        pitch,
        spec.steps,
        patch,
        letter,
        (title_bits.width(), title_bits.height()),
        note_bits.as_ref().map(|bits| (bits.width(), bits.height())),
    );

    // Drawn the same way in dots and in power, but for the patches.
    let (pixels, burns) = if dots {
        let mut board = Board::new(layout.width, layout.height, false, true)?;
        let mut burns = Vec::new();
        for (patch, &share) in layout.patches.iter().zip(&shares) {
            let on = screen::dots_for(share);
            board.paint(patch.rect, |x, y| screen::is_on(x, y, on));
            // The share the patch really holds, counted.
            let held = (0..patch.rect.height)
                .flat_map(|y| (0..patch.rect.width).map(move |x| (x, y)))
                .filter(|&(x, y)| screen::is_on(x, y, on))
                .count();
            burns.push(held as f64 / (f64::from(patch.rect.width) * f64::from(patch.rect.height)));
        }
        furnish(
            &mut board,
            &layout,
            &title_bits,
            note_bits.as_ref(),
            &labels,
        );
        (
            ember_core::raster::BurnPixels::Dithered(board.into_image()),
            burns,
        )
    } else {
        let mut board = Board::new(layout.width, layout.height, 0u8, 255u8)?;
        let mut burns = Vec::new();
        for (patch, &share) in layout.patches.iter().zip(&shares) {
            let level = (share * 255.0).round() as u8;
            board.paint(patch.rect, |_, _| level);
            burns.push(f64::from(level) / 255.0);
        }
        furnish(
            &mut board,
            &layout,
            &title_bits,
            note_bits.as_ref(),
            &labels,
        );
        (
            ember_core::raster::BurnPixels::Grayscale(board.into_image()),
            burns,
        )
    };
    let raster = BurnRaster { pixels, pitch };

    let areas = |rects: &[Rect]| rects.iter().map(|rect| rect.area(pitch)).collect();
    let ticket = RampTicket {
        operation: spec.operation,
        line_interval_mm: pitch,
        size_mm: raster.physical_size(),
        first_corner_mm: f64::from(layout.first_corner) * pitch.mm(),
        corner_mm: f64::from(layout.corner) * pitch.mm(),
        steps: layout
            .patches
            .iter()
            .zip(&shares)
            .zip(burns)
            .map(|((patch, share), burn)| RampStep {
                label: format!("{}", (share * 100.0).round()),
                burn,
                patch_mm: patch.rect.area(pitch),
                untouched_mm: areas(&patch.untouched),
                full_mm: areas(&patch.full),
            })
            .collect(),
    };
    ticket.validate()?;

    let kind = if dots { "dots" } else { "power" };
    let card = Card {
        title: format!("Grey ramp in {kind}, {} patches, for {pitch}", spec.steps),
        sheets: vec![Sheet {
            name: format!("ramp-{kind}-{}", interval_name(pitch)),
            how: how_to_engrave(&raster),
            artwork: Artwork::Burn(raster),
        }],
        steps: vec![
            "Find a power and a speed for this material first, with xTool Studio's own \
             Material Test Array."
                .to_owned(),
            "Engrave the card at that power and speed, on a flat piece of the material.".to_owned(),
            "Photograph it square on, in even light, without flash; the whole card in the \
             picture, corner squares included."
                .to_owned(),
            "Read the photo back with the card's ticket to get the material's tone curve; \
             or count along the patches to the first that shows and the last that can be \
             told from the next."
                .to_owned(),
        ],
    };
    Ok(Ramp { card, ticket })
}

/// Places everything on the card.
fn lay_out(
    pitch: LineInterval,
    steps: u32,
    patch: u32,
    letter: u32,
    title: (u32, u32),
    note: Option<(u32, u32)>,
) -> Layout {
    let gap = px(pitch, 3.0);
    let bar = px(pitch, 1.5);
    let space = px(pitch, 1.5);
    let under = px(pitch, 0.8);
    let corner = px(pitch, 2.5);
    let first_corner = px(pitch, 4.0);
    let columns = steps.min(COLUMNS);
    let rows = steps.div_ceil(columns);

    // Across: a gap of bare material, the patches with gaps between, a gap.
    let grid = columns * patch + (columns - 1) * gap;
    let head_width = first_corner + space + title.0 + space + corner;
    let foot_width = 2 * (corner + space) + note.map_or(0, |note| note.0);
    let width = (grid + 2 * gap).max(head_width).max(foot_width);
    let left = (width - grid) / 2;

    // Down: the head with the title, then for each row a bar, the patches
    // and their labels, then a last bar, then the foot with the note.
    let head = first_corner.max(title.1) + space;
    let row_pitch = bar + space + patch + under + letter + space;
    let last_bar = head + rows * row_pitch;
    let foot = corner.max(note.map_or(0, |note| note.1));
    let height = last_bar + bar + space + foot;

    let bars = (0..=rows)
        .map(|row| Rect::new(left, head + row * row_pitch, grid, bar))
        .collect();
    let patches = (0..steps)
        .map(|step| {
            let (row, column) = (step / columns, step % columns);
            let x = left + column * (patch + gap);
            let bar_y = head + row * row_pitch;
            let y = bar_y + bar + space;
            Patch {
                rect: Rect::new(x, y, patch, patch),
                label: (x, y + patch + under),
                untouched: vec![
                    Rect::new(x - gap, y, gap, patch),
                    Rect::new(x + patch, y, gap, patch),
                ],
                full: vec![
                    Rect::new(x, bar_y, patch, bar),
                    Rect::new(x, bar_y + row_pitch, patch, bar),
                ],
            }
        })
        .collect();
    Layout {
        width,
        height,
        first_corner,
        corner,
        title: (first_corner + space, 0),
        note: (corner + space, height - foot),
        bars,
        patches,
    }
}

/// Draws everything but the patches: corner squares, bars, title, note and
/// labels, all solid.
fn furnish<P: Copy>(
    board: &mut Board<P>,
    layout: &Layout,
    title: &BitImage,
    note: Option<&BitImage>,
    labels: &[BitImage],
) {
    let (width, height, corner) = (layout.width, layout.height, layout.corner);
    board.solid(Rect::new(0, 0, layout.first_corner, layout.first_corner));
    board.solid(Rect::new(width - corner, 0, corner, corner));
    board.solid(Rect::new(0, height - corner, corner, corner));
    board.solid(Rect::new(width - corner, height - corner, corner, corner));
    for &bar in &layout.bars {
        board.solid(bar);
    }
    board.stamp(title, layout.title.0, layout.title.1);
    if let Some(note) = note {
        board.stamp(note, layout.note.0, layout.note.1);
    }
    for (patch, label) in layout.patches.iter().zip(labels) {
        board.stamp(label, patch.label.0, patch.label.1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::error::ErrorKind;
    use ember_core::raster::BurnPixels;

    fn spec(operation: Operation, lines_per_cm: u32) -> RampSpec {
        RampSpec::new(operation, LineInterval::offered(lines_per_cm).unwrap())
    }

    fn raster(ramp: &Ramp) -> &BurnRaster {
        match &ramp.card.sheets[0].artwork {
            Artwork::Burn(raster) => raster,
            Artwork::Art(_) => panic!("a ramp is a raster"),
        }
    }

    /// The share of `area` that is on, read from the raster's own pixels.
    fn held(raster: &BurnRaster, area: &Area) -> f64 {
        let pitch = raster.pitch.mm();
        let (x0, y0) = (
            (area.x / pitch).round() as u32,
            (area.y / pitch).round() as u32,
        );
        let (w, h) = (
            (area.width / pitch).round() as u32,
            (area.height / pitch).round() as u32,
        );
        let mut sum = 0.0;
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                sum += raster.burn_at(x, y).unwrap();
            }
        }
        sum / f64::from(w * h)
    }

    #[test]
    fn the_ticket_says_exactly_what_the_raster_holds() {
        for operation in [Operation::DitherEngrave, Operation::GrayscaleEngrave] {
            for lines_per_cm in [80, 125, 200, 300] {
                let ramp = ramp(&spec(operation, lines_per_cm)).unwrap();
                let raster = raster(&ramp);
                let ticket = &ramp.ticket;
                assert_eq!(ticket.size_mm, raster.physical_size());
                assert_eq!(ticket.steps.len(), 21);
                assert_eq!(raster.operation(), operation);
                ticket.validate().unwrap();
                for (index, step) in ticket.steps.iter().enumerate() {
                    let nominal = index as f64 / 20.0;
                    assert_eq!(step.label, format!("{}", (nominal * 100.0).round()));
                    // What the patch holds is what the ticket says, and is
                    // within a dot in 256 of what it was asked for.
                    assert!((held(raster, &step.patch_mm) - step.burn).abs() < 1e-12);
                    assert!(
                        (step.burn - nominal).abs() <= 0.6 / 256.0,
                        "{index}: {}",
                        step.burn
                    );
                    // Bare material and solid mark where it says.
                    assert_eq!(step.untouched_mm.len(), 2);
                    assert_eq!(step.full_mm.len(), 2);
                    for area in &step.untouched_mm {
                        assert_eq!(held(raster, area), 0.0, "{lines_per_cm} step {index}");
                    }
                    for area in &step.full_mm {
                        assert_eq!(held(raster, area), 1.0, "{lines_per_cm} step {index}");
                    }
                }
                assert_eq!(ticket.steps[0].burn, 0.0);
                assert_eq!(ticket.steps[20].burn, 1.0);
            }
        }
    }

    #[test]
    fn the_card_is_small_and_marked_at_its_corners() {
        let ramp = ramp(&spec(Operation::DitherEngrave, 125)).unwrap();
        let raster = raster(&ramp);
        let size = raster.physical_size();
        assert!(
            (60.0..75.0).contains(&size.width.get()) && (45.0..60.0).contains(&size.height.get()),
            "{size}"
        );
        let (width, height) = (raster.size().width, raster.size().height);
        for (x, y) in [
            (0, 0),
            (width - 1, 0),
            (0, height - 1),
            (width - 1, height - 1),
        ] {
            assert_eq!(raster.burn_at(x, y), Some(1.0), "corner ({x}, {y})");
        }
        // The top-left square is the larger: 4 mm against 2.5.
        assert!((ramp.ticket.first_corner_mm - 4.0).abs() < 0.05);
        assert!((ramp.ticket.corner_mm - 2.5).abs() < 0.05);
        let inside_first = (ramp.ticket.first_corner_mm / 0.08) as u32 - 2;
        assert_eq!(raster.burn_at(inside_first, inside_first), Some(1.0));
        assert_eq!(
            raster.burn_at(width - 1 - inside_first, inside_first),
            Some(0.0)
        );
        assert_eq!(ramp.card.sheets[0].name, "ramp-dots-125");
        assert!(
            ramp.card.sheets[0]
                .how
                .contains("Passthrough, 125 lines per cm")
        );
        assert_eq!(ramp.card.steps.len(), 4);
        let power = super::ramp(&spec(Operation::GrayscaleEngrave, 160)).unwrap();
        assert_eq!(power.card.sheets[0].name, "ramp-power-160");
        assert!(
            power.card.sheets[0]
                .how
                .contains("Grayscale, 160 lines per cm")
        );
        assert!(
            matches!(&power.card.sheets[0].artwork, Artwork::Burn(burn) if matches!(burn.pixels, BurnPixels::Grayscale(_)))
        );
    }

    #[test]
    fn the_same_spec_makes_the_same_card() {
        let spec = RampSpec {
            steps: 11,
            patch_mm: 8.0,
            note: Some("oak p60 s150".to_owned()),
            ..spec(Operation::DitherEngrave, 140)
        };
        let first = ramp(&spec).unwrap();
        assert_eq!(first, ramp(&spec).unwrap());
        assert_eq!(first.ticket.steps.len(), 11);
        assert!((first.ticket.steps[5].burn - 0.5).abs() < 1e-12);
        // The note takes room of its own at the foot of the card.
        let without = ramp(&RampSpec {
            note: None,
            ..spec.clone()
        })
        .unwrap();
        assert_ne!(raster(&first), raster(&without));
        // Two steps is the least: nothing and everything.
        let two = ramp(&RampSpec { steps: 2, ..spec }).unwrap();
        assert_eq!(
            two.ticket
                .steps
                .iter()
                .map(|step| step.burn)
                .collect::<Vec<_>>(),
            [0.0, 1.0]
        );
    }

    #[test]
    fn what_cannot_be_made_is_refused_by_field() {
        let good = spec(Operation::DitherEngrave, 125);
        for (bad, field, says) in [
            (
                RampSpec {
                    steps: 1,
                    ..good.clone()
                },
                "steps",
                "from 2 to 64",
            ),
            (
                RampSpec {
                    steps: 65,
                    ..good.clone()
                },
                "steps",
                "from 2 to 64",
            ),
            (
                RampSpec {
                    patch_mm: 2.0,
                    ..good.clone()
                },
                "patch_mm",
                "from 3 to 30",
            ),
            (
                RampSpec {
                    patch_mm: f64::NAN,
                    ..good.clone()
                },
                "patch_mm",
                "from 3 to 30",
            ),
            (
                RampSpec {
                    operation: Operation::Score,
                    ..good.clone()
                },
                "operation",
                "in dots or in power",
            ),
            (
                RampSpec {
                    note: Some("caf\u{e9}".to_owned()),
                    ..good.clone()
                },
                "note",
                "there is no letter for",
            ),
            (
                RampSpec {
                    note: Some("X".repeat(41)),
                    ..good.clone()
                },
                "note",
                "does not fit",
            ),
            // Six millimetres at 20 lines per cm is twelve lines.
            (
                spec(Operation::DitherEngrave, 20),
                "patch_mm",
                "only 12 lines across",
            ),
        ] {
            let error = ramp(&bad).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Invalid);
            assert_eq!(error.problems()[0].field, field, "{error}");
            assert!(error.to_string().contains(says), "{error}");
        }
        // In power, a coarse interval is no obstacle.
        ramp(&spec(Operation::GrayscaleEngrave, 20)).unwrap();
    }

    #[test]
    fn the_ticket_is_a_document_and_is_checked() {
        let ticket = ramp(&spec(Operation::DitherEngrave, 125)).unwrap().ticket;
        let text = ember_core::json::to_json(&ticket).unwrap();
        assert!(text.contains("\"format\": \"emberline.ramp-card\""));
        assert!(text.contains("\"line_interval_mm\": 0.08"));
        let back: RampTicket = ember_core::json::from_json(&text).unwrap();
        assert_eq!(back, ticket);

        let mut wrong = ticket.clone();
        wrong.steps[3].burn = 0.9;
        wrong.steps[5].patch_mm.x = 500.0;
        wrong.steps[6].full_mm.clear();
        wrong.steps[20].burn = 0.97;
        let error = wrong.validate().unwrap_err();
        let fields: Vec<&str> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(
            fields,
            [
                "steps[4].burn",
                "steps[5].patch_mm",
                "steps[6].full_mm",
                "steps"
            ]
        );
    }
}
