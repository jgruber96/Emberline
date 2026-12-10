//! The dither-method card: one picture, dithered each way, side by side.
//!
//! The dithers are `ember-photo`'s, and a card that compared anything else
//! would compare the wrong thing. So this module makes the two ends and
//! leaves the middle to the photo pipeline:
//!
//! 1. [`target`] is the picture: a small tone target, the size of one panel
//!    at the card's line interval, so that it goes through the pipeline
//!    without being resampled;
//! 2. the photo pipeline dithers it, once with each method;
//! 3. [`card`] sets the results side by side, each with its name lettered
//!    under it, as one raster to burn.

use ember_core::color;
use ember_core::error::{Error, Problems, Result};
use ember_core::geometry::Size;
use ember_core::raster::{BitImage, BurnPixels, BurnRaster, GrayImage, Picture};
use ember_core::units::LineInterval;

use super::{
    Artwork, Board, Card, Sheet, checked_note, how_to_engrave, interval_label, interval_name,
    letter_px, letters, px,
};

/// The most panels one card may hold.
const MOST: usize = 12;

/// The picture every panel of the card is dithered from: `size_mm` on the
/// grid of `interval`, as an 8-bit grey picture.
///
/// It holds what a dither is judged on: a ramp from black to white along
/// the top, a ball shaded smoothly from a highlight into shadow, five flat
/// tones, and along the bottom bars that narrow from a millimetre to a
/// single line. It is a picture, bright where it should look bright; the
/// photo pipeline inverts it for a material that burns light.
pub fn target(interval: LineInterval, size_mm: Size) -> Result<Picture> {
    let grid = interval.grid_size(size_mm)?;
    if grid.width < 64 || grid.height < 64 {
        return Err(Error::invalid(
            "dither target",
            "size",
            format!("{size_mm} is only {grid} at {interval}; the target needs 64 lines each way"),
        ));
    }
    let (width, height) = (f64::from(grid.width), f64::from(grid.height));
    let bars = bar_edges(grid.width, px(interval, 1.0));
    let image = GrayImage::from_fn(grid.width, grid.height, |x, y| {
        let (u, v) = ((f64::from(x) + 0.5) / width, (f64::from(y) + 0.5) / height);
        let luminance = if v < 0.18 {
            u
        } else if v >= 0.82 {
            // Bars alternately dark and light.
            let bar = bars.partition_point(|&edge| edge <= x);
            if bar % 2 == 0 { 0.04 } else { 0.96 }
        } else if u < 0.58 {
            // A ball lit from the upper left, on a ground that darkens
            // downwards.
            let (dx, dy) = (
                (f64::from(x) + 0.5 - 0.29 * width) / (0.26 * width.min(height * 1.2)),
                (f64::from(y) + 0.5 - 0.5 * height) / (0.26 * width.min(height * 1.2)),
            );
            let from_centre = dx * dx + dy * dy;
            if from_centre < 1.0 {
                let (lx, ly) = (dx + 0.35, dy + 0.35);
                (0.95 - 0.8 * (lx * lx + ly * ly)).clamp(0.05, 0.95)
            } else {
                0.62 - 0.3 * (v - 0.18) / 0.64
            }
        } else {
            // Five flat tones, light at the top.
            let band = (((v - 0.18) / 0.64) * 5.0).floor().min(4.0);
            0.9 - 0.2 * band
        };
        color::linear_to_srgb(luminance)
    })?;
    Ok(Picture::Gray8(image))
}

/// Where each bar of the target's bottom strip ends, in pixels: bars
/// `widest` pixels wide at the left, narrowing by a third every four bars
/// down to single pixels, then single pixels to the right edge.
fn bar_edges(width: u32, widest: u32) -> Vec<u32> {
    let mut edges = Vec::new();
    let mut at = 0;
    let mut bar = widest.max(1);
    let mut count = 0;
    while at < width {
        at += bar;
        edges.push(at);
        count += 1;
        if count % 4 == 0 && bar > 1 {
            bar = (bar * 2 / 3).max(1);
        }
    }
    edges
}

/// One panel of the card: a raster the photo pipeline dithered, and the
/// name to letter under it.
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    /// The method's name, as it should read on the card.
    pub label: String,
    /// The dithered raster.
    pub raster: BurnRaster,
}

/// Sets dithered panels side by side on one card, each with its name under
/// it, three to a row.
///
/// The panels must all be dithered and all at one line interval, since the
/// card is one raster engraved at one setting.
pub fn card(panels: &[Panel], note: Option<&str>) -> Result<Card> {
    let mut problems = Problems::new();
    problems.require(
        (1..=MOST).contains(&panels.len()),
        "panels",
        format!("must be from 1 to {MOST} panels"),
    );
    for (index, panel) in panels.iter().enumerate() {
        problems.scope(&format!("panels[{index}]"), |p| {
            p.require(
                matches!(panel.raster.pixels, BurnPixels::Dithered(_)),
                "raster",
                "is not dithered; the card is engraved as dots",
            );
            p.require(
                panel.raster.pitch == panels[0].raster.pitch,
                "raster",
                format!(
                    "is at {}, and the first panel at {}; one card is engraved at one interval",
                    panel.raster.pitch, panels[0].raster.pitch
                ),
            );
            p.require_text("label", &panel.label);
        });
    }
    problems.finish("dither card")?;
    let note = checked_note(note)?;
    let pitch = panels[0].raster.pitch;

    let letter = letter_px(pitch, 2.2);
    let labels: Vec<BitImage> = panels
        .iter()
        .enumerate()
        .map(|(index, panel)| {
            letters(panel.label.trim(), letter).map_err(|error| match error {
                Error::Invalid { problems, .. } => Error::Invalid {
                    what: "dither card".to_owned(),
                    problems: problems
                        .into_iter()
                        .map(|mut problem| {
                            problem.field = format!("panels[{index}].label");
                            problem
                        })
                        .collect(),
                },
                other => other,
            })
        })
        .collect::<Result<_>>()?;
    let title = letters(
        &format!("DITHER {}", interval_label(pitch)),
        letter_px(pitch, 2.5),
    )?;
    let note_bits = note
        .as_deref()
        .map(|note| letters(note, letter))
        .transpose()?;

    let gap = px(pitch, 3.0);
    let under = px(pitch, 1.0);
    let columns = (panels.len() as u32).min(3);
    let rows = (panels.len() as u32).div_ceil(columns);
    // Every cell is as large as the largest panel and the widest label.
    let cell_width = panels
        .iter()
        .map(|panel| panel.raster.size().width)
        .chain(labels.iter().map(BitImage::width))
        .max()
        .unwrap_or(1);
    let cell_height = panels
        .iter()
        .map(|panel| panel.raster.size().height)
        .max()
        .unwrap_or(1);
    let row_pitch = cell_height + under + letter + gap;
    let head = title.height() + gap;
    let width = (columns * cell_width + (columns - 1) * gap)
        .max(title.width())
        .max(note_bits.as_ref().map_or(0, BitImage::width));
    let foot = note_bits.as_ref().map_or(0, |bits| bits.height());
    let height = head + rows * row_pitch - gap + if foot > 0 { gap + foot } else { 0 };

    let mut board = Board::new(width, height, false, true)?;
    board.stamp(&title, 0, 0);
    for (index, (panel, label)) in panels.iter().zip(&labels).enumerate() {
        let index = index as u32;
        let x = (index % columns) * (cell_width + gap);
        let y = head + (index / columns) * row_pitch;
        if let BurnPixels::Dithered(bits) = &panel.raster.pixels {
            board.stamp(bits, x, y);
        }
        board.stamp(label, x, y + cell_height + under);
    }
    if let Some(note) = &note_bits {
        board.stamp(note, 0, height - foot);
    }
    let raster = BurnRaster::dithered(board.into_image(), pitch);
    Ok(Card {
        title: format!("Dither methods, {} side by side, for {pitch}", panels.len()),
        sheets: vec![Sheet {
            name: format!("dither-{}", interval_name(pitch)),
            how: how_to_engrave(&raster),
            artwork: Artwork::Burn(raster),
        }],
        steps: vec![
            "Engrave the card at the power and speed found for this material.".to_owned(),
            "Compare the panels: the ramp for evenness, the ball for smooth shading, the \
             flat tones for texture, the bars for what detail is kept."
                .to_owned(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::geometry::PixelSize;

    fn interval(lines: u32) -> LineInterval {
        LineInterval::offered(lines).unwrap()
    }

    /// A stand-in for the photo pipeline: the target thresholded at a
    /// level.
    fn dithered(picture: &Picture, pitch: LineInterval, level: f32) -> BurnRaster {
        let luminance = picture.luminance();
        BurnRaster::dithered(luminance.map(|&value| value < level), pitch)
    }

    #[test]
    fn the_target_is_the_size_of_a_panel_on_the_grid() {
        let picture = target(interval(125), Size::new(30.0, 22.0)).unwrap();
        assert_eq!(picture.size(), PixelSize::new(375, 275));
        let luminance = picture.luminance();
        // A ramp along the top, dark to light.
        assert!(luminance[(2, 10)] < 0.02 && luminance[(372, 10)] > 0.98);
        let middle = luminance[(187, 10)];
        assert!((middle - 0.5).abs() < 0.01, "{middle}");
        // Five flat tones down the right, light at the top.
        let tones: Vec<f32> = (0..5)
            .map(|band| luminance[(330, 60 + band * 35)])
            .collect();
        for (tone, expected) in tones.iter().zip([0.9, 0.7, 0.5, 0.3, 0.1]) {
            assert!((tone - expected).abs() < 0.01, "{tones:?}");
        }
        // The ball has a highlight and a shadow.
        let ball: Vec<f32> = (40..180).map(|x| luminance[(x, 137)]).collect();
        let (low, high) = ball.iter().fold((1.0f32, 0.0f32), |(low, high), &value| {
            (low.min(value), high.max(value))
        });
        assert!(high > 0.85 && low < 0.3, "{low} to {high}");
        // Bars along the bottom, a millimetre wide at the left and single
        // lines at the right.
        let row = 260;
        assert!(luminance[(5, row)] < 0.1 && luminance[(18, row)] > 0.9);
        let right: Vec<bool> = (365..375).map(|x| luminance[(x, row)] > 0.5).collect();
        assert!(right.windows(2).all(|pair| pair[0] != pair[1]), "{right:?}");
        // The same every time, and refused when too small to hold it.
        assert_eq!(
            picture,
            target(interval(125), Size::new(30.0, 22.0)).unwrap()
        );
        let error = target(interval(20), Size::new(30.0, 22.0)).unwrap_err();
        assert!(
            error.to_string().contains("needs 64 lines each way"),
            "{error}"
        );
    }

    #[test]
    fn the_bars_narrow_to_single_lines() {
        let edges = bar_edges(400, 12);
        let widths: Vec<u32> = std::iter::once(edges[0])
            .chain(edges.windows(2).map(|pair| pair[1] - pair[0]))
            .collect();
        assert_eq!(&widths[..10], &[12, 12, 12, 12, 8, 8, 8, 8, 5, 5]);
        assert_eq!(widths[widths.len() - 1], 1);
        assert!(edges[edges.len() - 1] >= 400);
        assert!(bar_edges(10, 0).iter().all(|&edge| edge <= 10));
    }

    #[test]
    fn panels_are_set_side_by_side_with_their_names() {
        let pitch = interval(125);
        let picture = target(pitch, Size::new(20.0, 16.0)).unwrap();
        let panels: Vec<Panel> = [
            ("Floyd-Steinberg", 0.3),
            ("Jarvis", 0.5),
            ("Bayer", 0.7),
            ("Stucki", 0.9),
        ]
        .into_iter()
        .map(|(label, level)| Panel {
            label: label.to_owned(),
            raster: dithered(&picture, pitch, level),
        })
        .collect();
        let made = card(&panels, Some("oak")).unwrap();
        assert_eq!(made.sheets.len(), 1);
        assert_eq!(made.sheets[0].name, "dither-125");
        let Artwork::Burn(raster) = &made.sheets[0].artwork else {
            panic!("a dither card is a raster");
        };
        assert_eq!(raster.pitch, pitch);
        let BurnPixels::Dithered(bits) = &raster.pixels else {
            panic!("a dither card is dots");
        };
        // Three to a row, so four panels make two rows.
        let size = raster.physical_size();
        assert!(
            size.width.get() > 3.0 * 20.0 && size.width.get() < 3.0 * 30.0,
            "{size}"
        );
        assert!(size.height.get() > 2.0 * 16.0 + 8.0, "{size}");
        // Each panel is on the card pixel for pixel.
        let gap = px(pitch, 3.0);
        let head = letter_px(pitch, 2.5) + gap;
        let BurnPixels::Dithered(first) = &panels[0].raster.pixels else {
            unreachable!()
        };
        let BurnPixels::Dithered(second) = &panels[1].raster.pixels else {
            unreachable!()
        };
        for (x, y) in [(0, 0), (17, 40), (249, 199), (100, 100)] {
            assert_eq!(bits[(x, head + y)], first[(x, y)]);
            // A cell is as wide as the widest label, which here is wider
            // than a panel.
            let cell = (bits.width() - 2 * gap) / 3;
            assert_eq!(bits[(cell + gap + x, head + y)], second[(x, y)]);
        }
        assert_eq!(made, card(&panels, Some("oak")).unwrap());
    }

    #[test]
    fn panels_that_cannot_share_a_card_are_refused() {
        let pitch = interval(125);
        let picture = target(pitch, Size::new(20.0, 16.0)).unwrap();
        let good = Panel {
            label: "Bayer".to_owned(),
            raster: dithered(&picture, pitch, 0.5),
        };
        let other_pitch = Panel {
            label: "Fine".to_owned(),
            raster: dithered(&picture, interval(200), 0.5),
        };
        let power = Panel {
            label: "Power".to_owned(),
            raster: BurnRaster::grayscale(GrayImage::new(10, 10, 9).unwrap(), pitch),
        };
        let unnamed = Panel {
            label: "  ".to_owned(),
            ..good.clone()
        };
        let accent = Panel {
            label: "Caf\u{e9}".to_owned(),
            ..good.clone()
        };
        for (panels, field, says) in [
            (vec![], "panels", "from 1 to 12"),
            (
                vec![good.clone(), other_pitch],
                "panels[1].raster",
                "one card is engraved at one interval",
            ),
            (
                vec![good.clone(), power],
                "panels[1].raster",
                "is not dithered",
            ),
            (vec![unnamed], "panels[0].label", "must not be empty"),
            (
                vec![good.clone(), accent],
                "panels[1].label",
                "there is no letter for",
            ),
        ] {
            let error = card(&panels, None).unwrap_err();
            assert_eq!(error.problems()[0].field, field, "{error}");
            assert!(error.to_string().contains(says), "{error}");
        }
        card(&[good], None).unwrap();
    }
}
