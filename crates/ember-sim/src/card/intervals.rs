//! The line-interval card: the same small strip of patches made afresh for
//! each of several line intervals, one file each.
//!
//! A raster that is engraved pixel for pixel is only right at the interval
//! it was made for, so one image cannot be tried at several: xTool Studio's
//! own test array repeats one image (`docs/xtool-facts.md`). Each file here
//! is labelled with its lines per cm, and is engraved at that setting with
//! the same power and speed as the others.
//!
//! A strip holds, left to right: its lines per cm; a solid block, which
//! shows whether the passes of the beam meet at this interval or leave
//! stripes; blocks at three quarters, a half and a quarter, which show how
//! far mid-tones darken; and two combs of single lines, across and down,
//! which show whether one line can still be told from the next.

use ember_core::error::{Error, Problems, Result};
use ember_core::job::Operation;
use ember_core::raster::{BitImage, BurnPixels, BurnRaster};
use ember_core::units::LineInterval;

use super::{
    Artwork, Board, Card, Rect, Sheet, checked_note, how_to_engrave, interval_name, letter_px,
    letters, px,
};
use crate::screen;

/// The side of a block, in millimetres.
const BLOCK_MM: f64 = 6.0;

/// The most intervals one card may hold.
const MOST: usize = 16;

/// What a line-interval card is made to.
#[derive(Debug, Clone, PartialEq)]
pub struct IntervalSpec {
    /// In dots or in power.
    pub operation: Operation,
    /// The intervals to compare, each one that Emberline offers.
    pub intervals: Vec<LineInterval>,
    /// A line engraved under each strip, such as the material.
    pub note: Option<String>,
}

/// Intervals worth comparing for a spot `spot_height_mm` high: the offered
/// interval at which passes of the beam just meet, two coarser and three
/// finer, in steps of about a quarter, as far as the offered range goes.
pub fn around_the_spot(spot_height_mm: f64) -> Result<Vec<LineInterval>> {
    let matched = LineInterval::from_mm(spot_height_mm)?
        .nearest_offered()
        .lines_per_cm();
    let mut lines: Vec<u32> = [0.64, 0.8, 1.0, 1.28, 1.6, 2.0]
        .iter()
        .map(|factor| {
            // To the nearest five, which is how such a number is typed.
            let rounded = (matched * factor / 5.0).round() * 5.0;
            rounded.clamp(
                f64::from(*LineInterval::OFFERED_LINES_PER_CM.start()),
                f64::from(*LineInterval::OFFERED_LINES_PER_CM.end()),
            ) as u32
        })
        .collect();
    lines.dedup();
    lines.into_iter().map(LineInterval::offered).collect()
}

/// Makes a line-interval card: one sheet for each interval, coarsest first,
/// all the same size but for the rounding of each to its own lines.
pub fn intervals(spec: &IntervalSpec) -> Result<Card> {
    let dots = match spec.operation {
        Operation::DitherEngrave => true,
        Operation::GrayscaleEngrave => false,
        other => {
            return Err(Error::invalid(
                "line-interval card",
                "operation",
                format!("a raster is engraved in dots or in power, not as {other}"),
            ));
        }
    };
    let mut problems = Problems::new();
    problems.require(
        (1..=MOST).contains(&spec.intervals.len()),
        "intervals",
        format!("must name from 1 to {MOST} intervals"),
    );
    for (index, interval) in spec.intervals.iter().enumerate() {
        if let Err(error) = interval.check_offered() {
            for problem in error.problems() {
                problems.add(&format!("intervals[{index}]"), problem.message.clone());
            }
        }
        problems.require(
            !spec.intervals[..index].contains(interval),
            &format!("intervals[{index}]"),
            format!("{interval} is named more than once"),
        );
        problems.require(
            !dots || px(*interval, BLOCK_MM) >= screen::TILE,
            &format!("intervals[{index}]"),
            format!(
                "{interval} is too coarse for a block of {BLOCK_MM} mm to hold a share of dots"
            ),
        );
    }
    problems.finish("line-interval card")?;
    let note = checked_note(spec.note.as_deref())?;

    let mut sorted = spec.intervals.clone();
    sorted.sort_by(|a, b| b.mm().total_cmp(&a.mm()));
    let sheets = sorted
        .into_iter()
        .map(|pitch| {
            let raster = strip(pitch, dots, note.as_deref())?;
            Ok(Sheet {
                name: format!(
                    "interval-{}-{}",
                    if dots { "dots" } else { "power" },
                    interval_name(pitch)
                ),
                how: how_to_engrave(&raster),
                artwork: Artwork::Burn(raster),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Card {
        title: format!(
            "Line intervals in {}, {} to compare",
            if dots { "dots" } else { "power" },
            sheets.len()
        ),
        sheets,
        steps: vec![
            "Import every file into xTool Studio and set them one under another.".to_owned(),
            "Give each the lines per cm lettered on it, and all of them the same power and \
             speed."
                .to_owned(),
            "Engrave, and compare: the solid block shows whether the lines meet, the three \
             tones how far they darken, the combs whether single lines still part."
                .to_owned(),
        ],
    })
}

/// One strip at one interval.
fn strip(pitch: LineInterval, dots: bool, note: Option<&str>) -> Result<BurnRaster> {
    let block = px(pitch, BLOCK_MM);
    let gap = px(pitch, 1.5);
    let label = letters(
        &pitch
            .offered_lines_per_cm()
            .map_or_else(|| interval_name(pitch), |lines| lines.to_string()),
        letter_px(pitch, 3.0).min(block),
    )?;
    let note_bits: Option<BitImage> = note
        .map(|note| letters(note, letter_px(pitch, 1.8)))
        .transpose()?;
    // Room for three digits, so that every strip is the same width.
    let label_room = letters("000", letter_px(pitch, 3.0).min(block))?
        .width()
        .max(label.width());
    let blocks_left = label_room + gap;
    let blocks = 6 * block + 5 * gap;
    let width = (blocks_left + blocks).max(note_bits.as_ref().map_or(0, BitImage::width));
    let height = block + note_bits.as_ref().map_or(0, |bits| gap + bits.height());
    let place = |index: u32| Rect::new(blocks_left + index * (block + gap), 0, block, block);
    let label_top = (block - label.height().min(block)) / 2;

    let pixels = if dots {
        let mut board = Board::new(width, height, false, true)?;
        board.stamp(&label, 0, label_top);
        board.solid(place(0));
        for (index, share) in [(1, 0.75), (2, 0.5), (3, 0.25)] {
            let on = screen::dots_for(share);
            board.paint(place(index), |x, y| screen::is_on(x, y, on));
        }
        board.paint(place(4), |_, y| y % 2 == 0);
        board.paint(place(5), |x, _| x % 2 == 0);
        if let Some(note) = &note_bits {
            board.stamp(note, 0, block + gap);
        }
        BurnPixels::Dithered(board.into_image())
    } else {
        let mut board = Board::new(width, height, 0u8, 255u8)?;
        board.stamp(&label, 0, label_top);
        board.solid(place(0));
        for (index, level) in [(1, 191u8), (2, 128), (3, 64)] {
            board.paint(place(index), |_, _| level);
        }
        board.paint(place(4), |_, y| if y % 2 == 0 { 255 } else { 0 });
        board.paint(place(5), |x, _| if x % 2 == 0 { 255 } else { 0 });
        if let Some(note) = &note_bits {
            board.stamp(note, 0, block + gap);
        }
        BurnPixels::Grayscale(board.into_image())
    };
    Ok(BurnRaster { pixels, pitch })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(lines: &[u32]) -> Vec<LineInterval> {
        lines
            .iter()
            .map(|&lines| LineInterval::offered(lines).unwrap())
            .collect()
    }

    fn rasters(card: &Card) -> Vec<&BurnRaster> {
        card.sheets
            .iter()
            .map(|sheet| match &sheet.artwork {
                Artwork::Burn(raster) => raster,
                Artwork::Art(_) => panic!("an interval sheet is a raster"),
            })
            .collect()
    }

    #[test]
    fn the_intervals_around_a_spot_are_offered_ones_either_side_of_it() {
        let lines = |spot: f64| -> Vec<u32> {
            around_the_spot(spot)
                .unwrap()
                .iter()
                .map(|interval| interval.offered_lines_per_cm().unwrap())
                .collect()
        };
        assert_eq!(lines(0.08), [80, 100, 125, 160, 200, 250]);
        // The infrared module's spot is finer than anything offered: the
        // list stops at the finest there is.
        assert_eq!(lines(0.03), [190, 240, 300]);
        assert_eq!(lines(0.06), [105, 135, 165, 215, 265, 300]);
        assert!(around_the_spot(0.0).is_err());
    }

    #[test]
    fn there_is_a_strip_for_each_interval_all_the_same_size() {
        let spec = IntervalSpec {
            operation: Operation::DitherEngrave,
            intervals: offered(&[200, 100, 125, 160]),
            note: None,
        };
        let card = intervals(&spec).unwrap();
        let names: Vec<&str> = card
            .sheets
            .iter()
            .map(|sheet| sheet.name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "interval-dots-100",
                "interval-dots-125",
                "interval-dots-160",
                "interval-dots-200"
            ]
        );
        for (raster, lines) in rasters(&card).into_iter().zip([100, 125, 160, 200]) {
            assert_eq!(raster.pitch.offered_lines_per_cm(), Some(lines));
            let size = raster.physical_size();
            // The same strip, to within a line or two of each grid.
            assert!((size.height.get() - 6.0).abs() < 0.1, "{size}");
            assert!((size.width.get() - 52.0).abs() < 3.0, "{size}");
            // The solid block is solid, and the half block holds half.
            let block = px(raster.pitch, BLOCK_MM);
            let width = raster.size().width;
            let from = width - (6 * block + 5 * px(raster.pitch, 1.5));
            let share = |index: u32| {
                let left = from + index * (block + px(raster.pitch, 1.5));
                let mut on = 0.0;
                for y in 0..block {
                    for x in left..left + block {
                        on += raster.burn_at(x, y).unwrap();
                    }
                }
                on / f64::from(block * block)
            };
            assert_eq!(share(0), 1.0);
            assert!((share(1) - 0.75).abs() < 0.01);
            assert!((share(2) - 0.5).abs() < 0.01);
            assert!((share(3) - 0.25).abs() < 0.01);
            assert!((share(4) - 0.5).abs() < 0.02);
            assert!((share(5) - 0.5).abs() < 0.02);
        }
        assert!(card.sheets[1].how.contains("125 lines per cm"));
    }

    #[test]
    fn in_power_the_blocks_are_levels() {
        let spec = IntervalSpec {
            operation: Operation::GrayscaleEngrave,
            intervals: offered(&[125]),
            note: Some("slate".to_owned()),
        };
        let card = intervals(&spec).unwrap();
        let raster = rasters(&card)[0];
        assert!(matches!(raster.pixels, BurnPixels::Grayscale(_)));
        assert_eq!(card.sheets[0].name, "interval-power-125");
        // The note makes the strip taller.
        assert!(raster.physical_size().height.get() > 8.0);
        let block = px(raster.pitch, BLOCK_MM);
        let left = raster.size().width - (6 * block + 5 * px(raster.pitch, 1.5));
        let middle = block / 2;
        let step = block + px(raster.pitch, 1.5);
        assert_eq!(raster.burn_at(left + middle, middle), Some(1.0));
        assert_eq!(
            raster.burn_at(left + step + middle, middle),
            Some(191.0 / 255.0)
        );
        assert_eq!(
            raster.burn_at(left + 2 * step + middle, middle),
            Some(128.0 / 255.0)
        );
    }

    #[test]
    fn what_cannot_be_made_is_refused() {
        let spec = |operation, lines: &[u32]| IntervalSpec {
            operation,
            intervals: offered(lines),
            note: None,
        };
        let dots = Operation::DitherEngrave;
        for (bad, says) in [
            (spec(dots, &[]), "from 1 to 16"),
            (spec(dots, &[125, 125]), "more than once"),
            (spec(dots, &[20]), "too coarse"),
            (spec(Operation::FillEngrave, &[125]), "in dots or in power"),
        ] {
            let error = intervals(&bad).unwrap_err();
            assert!(error.to_string().contains(says), "{error}");
        }
        let odd = IntervalSpec {
            operation: dots,
            intervals: vec![LineInterval::from_mm(0.06).unwrap()],
            note: None,
        };
        let error = intervals(&odd).unwrap_err();
        assert!(
            error.to_string().contains("offers only whole numbers"),
            "{error}"
        );
        // In power a coarse interval is fine.
        intervals(&spec(Operation::GrayscaleEngrave, &[20])).unwrap();
    }
}
