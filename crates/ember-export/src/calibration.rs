//! Artwork for finding out how xTool Studio reads what Emberline writes.
//!
//! Three things can only be settled on the owner's own copy of Studio, and
//! the brief says so:
//!
//! - **Does an SVG land at its size?** Studio has a setting for the
//!   resolution it assumes of an imported SVG, and "the first-run checklist
//!   must walk the owner through one calibration import (a 100 mm square)"
//!   (section 4.7). [`square`] is that square.
//! - **Does Studio split a multi-colour SVG into layers by colour?** (Open
//!   question 3, "a five-minute test with a file Emberline generates".)
//!   [`layer_swatches`] is that file: one swatch in each of the eight layer
//!   colours.
//! - **Does a PNG land at the size its recorded resolution says?** (Open
//!   question 7.) [`raster_square`] is a raster of known size, with patches
//!   of single-pixel lines for checking, on the machine, that it is engraved
//!   pixel for pixel.
//!
//! These functions make the artwork; the command line writes the files
//! (`emberline-cli export calibration`), and the app's first-run checklist
//! will use the same ones.

use ember_core::error::{Error, Result};
use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::raster::{BitImage, BurnRaster};
use ember_core::units::{LineInterval, Mm};
use ember_core::vector::{Contour, Path, Point, VectorArt, VectorLayer};

use crate::svg::LAYER_COLORS;

/// The side of one swatch of [`layer_swatches`], in millimetres.
const SWATCH_MM: f64 = 20.0;
/// The gap between swatches.
const SWATCH_GAP_MM: f64 = 5.0;
/// The side of the hole in the first swatch.
const SWATCH_HOLE_MM: f64 = 8.0;

/// Which pixels of a patch are on, given a pixel's place within the patch.
type Pattern = fn(u32, u32) -> bool;

fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Contour {
    Contour::new(Point::new(x, y))
        .line_to(Point::new(x + width, y))
        .line_to(Point::new(x + width, y + height))
        .line_to(Point::new(x, y + height))
        .close()
}

/// A square outline `side` on a side, on a page of exactly that size, with a
/// small corner mark inside its top-left corner so that a mirrored or turned
/// import shows. One scored layer.
///
/// Imported into Studio it should measure `side` by `side`.
pub fn square(side: Mm) -> Result<VectorArt> {
    let side = side.get();
    if !(side.is_finite() && side > 0.0) {
        return Err(Error::invalid(
            "calibration square",
            "side",
            "must be greater than zero",
        ));
    }
    // An L a tenth of the side long, a twentieth in from the corner.
    let (near, far) = (side * 0.05, side * 0.15);
    let mark = Contour::new(Point::new(near, far))
        .line_to(Point::new(near, near))
        .line_to(Point::new(far, near));
    Ok(VectorArt {
        size_mm: Size::new(side, side),
        layers: vec![VectorLayer {
            name: "Square".to_owned(),
            operation: Operation::Score,
            paths: vec![
                Path::from(rectangle(0.0, 0.0, side, side)),
                Path::from(mark),
            ],
        }],
    })
}

/// Eight squares in a row, 20 mm each, one in each of the layer colours in
/// the order layers take them, each on a layer named for its colour. The
/// first has a square hole in it. `operation` says whether they are filled
/// shapes or outlines: [`Operation::FillEngrave`] or [`Operation::Score`].
///
/// Imported into Studio, each square should be on a layer of its own; and
/// engraved as a fill, the first should keep its hole.
pub fn layer_swatches(operation: Operation) -> Result<VectorArt> {
    if !operation.is_vector() {
        return Err(Error::invalid(
            "calibration swatches",
            "operation",
            format!("{operation} is not a vector operation"),
        ));
    }
    let count = LAYER_COLORS.len() as f64;
    let layers = LAYER_COLORS
        .iter()
        .enumerate()
        .map(|(index, color)| {
            let x = index as f64 * (SWATCH_MM + SWATCH_GAP_MM);
            let mut contours = vec![rectangle(x, 0.0, SWATCH_MM, SWATCH_MM)];
            if index == 0 {
                // The hole runs the other way round, as the non-zero rule
                // needs.
                let inset = (SWATCH_MM - SWATCH_HOLE_MM) / 2.0;
                contours
                    .push(rectangle(x + inset, inset, SWATCH_HOLE_MM, SWATCH_HOLE_MM).reversed());
            }
            VectorLayer {
                name: color.name.to_owned(),
                operation,
                paths: vec![Path::new(contours)],
            }
        })
        .collect();
    Ok(VectorArt {
        size_mm: Size::new(count * SWATCH_MM + (count - 1.0) * SWATCH_GAP_MM, SWATCH_MM),
        layers,
    })
}

/// A dithered raster of a square `side` on a side at `pitch`: a frame 2 mm
/// thick, a cross through the centre 1 mm thick, and in the top-left quarter
/// three patches a tenth of the side across, of lines one pixel wide running
/// down, lines one pixel wide running across, and a chequer of single
/// pixels.
///
/// Imported into Studio it should measure `side` by `side`, snapped to whole
/// lines. Engraved pixel for pixel, the patches come out as even fine lines;
/// resampled, they show bands.
pub fn raster_square(side: Mm, pitch: LineInterval) -> Result<BurnRaster> {
    /// A metre at the finest interval: far past the bed, and a raster that
    /// still fits in memory (a byte a pixel, under a gibibyte).
    const MAX_LINES: u32 = 30_000;
    let pixels = pitch.pixel_count(side)?;
    if pixels < 40 {
        return Err(Error::invalid(
            "calibration raster",
            "side",
            format!("{side} is only {pixels} lines at {pitch}; the pattern needs at least 40"),
        ));
    }
    if pixels > MAX_LINES {
        return Err(Error::invalid(
            "calibration raster",
            "side",
            format!("{side} is {pixels} lines at {pitch}; the most that is made is {MAX_LINES}"),
        ));
    }
    let lines = |mm: f64| ((mm / pitch.mm()).round() as u32).max(1);
    let frame = lines(2.0).min(pixels / 10);
    let bar = lines(1.0).min(pixels / 20);
    let bar_from = pixels / 2 - bar / 2;
    let patch = pixels / 10;
    // The three patches: where each starts, and which of its pixels are on.
    let patches: [(u32, u32, Pattern); 3] = [
        (patch, patch, |x, _| x % 2 == 0),
        (patch * 5 / 2, patch, |_, y| y % 2 == 0),
        (patch, patch * 5 / 2, |x, y| (x + y) % 2 == 0),
    ];
    let image = BitImage::from_fn(pixels, pixels, |x, y| {
        let in_frame = x < frame || y < frame || x >= pixels - frame || y >= pixels - frame;
        let in_cross =
            (bar_from..bar_from + bar).contains(&x) || (bar_from..bar_from + bar).contains(&y);
        let in_patch = patches.iter().any(|&(from_x, from_y, on)| {
            (from_x..from_x + patch).contains(&x)
                && (from_y..from_y + patch).contains(&y)
                && on(x - from_x, y - from_y)
        });
        in_frame || in_cross || in_patch
    })?;
    Ok(BurnRaster::dithered(image, pitch))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{png, svg};
    use ember_core::geometry::PixelSize;
    use ember_core::raster::BurnPixels;
    use ember_core::vector::Bounds;

    #[test]
    fn the_square_fills_its_page_exactly() {
        let art = square(Mm::new(100.0)).unwrap();
        art.validate().unwrap();
        assert_eq!(art.size_mm, Size::new(100.0, 100.0));
        let Bounds { min, max } = art.bounds().unwrap();
        assert_eq!((min, max), (Point::new(0.0, 0.0), Point::new(100.0, 100.0)));
        // The mark is inside the top-left corner and nowhere else.
        let mark = art.layers[0].paths[1].bounds().unwrap();
        assert_eq!(mark.min, Point::new(5.0, 5.0));
        assert_eq!(mark.max, Point::new(15.0, 15.0));

        // As a file it states the same size.
        let info = svg::inspect(&svg::write(&art).unwrap()).unwrap();
        assert_eq!(info.size_mm, Size::new(100.0, 100.0));
        assert_eq!(info.layers.len(), 1);
        assert_eq!(info.layers[0].operation, Operation::Score);

        for bad in [0.0, -5.0, f64::NAN, f64::INFINITY] {
            assert!(square(Mm::new(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn there_is_a_swatch_on_a_layer_of_its_own_for_every_colour() {
        for operation in [Operation::FillEngrave, Operation::Score] {
            let art = layer_swatches(operation).unwrap();
            art.validate().unwrap();
            assert_eq!(art.size_mm, Size::new(195.0, 20.0));
            let info = svg::inspect(&svg::write(&art).unwrap()).unwrap();
            assert_eq!(info.layers.len(), 8);
            for (layer, color) in info.layers.iter().zip(LAYER_COLORS) {
                assert_eq!(layer.name, color.name);
                assert_eq!(layer.color, color.hex());
                assert_eq!(layer.operation, operation);
                assert_eq!(layer.paths, 1);
            }
            // The swatches run left to right in the order of the colours.
            for (index, layer) in art.layers.iter().enumerate() {
                let bounds = layer.paths[0].bounds().unwrap();
                assert_eq!(bounds.min.x, index as f64 * 25.0);
                assert_eq!(bounds.size(), Size::new(20.0, 20.0));
            }
            // The first has a hole: a second contour running the other way.
            let first = &art.layers[0].paths[0].contours;
            assert_eq!(first.len(), 2);
            assert!(first[0].signed_area() > 0.0 && first[1].signed_area() < 0.0);
            assert_eq!(first[1].signed_area(), -64.0);
            assert!(
                art.layers[1..]
                    .iter()
                    .all(|layer| layer.paths[0].contours.len() == 1)
            );
        }
        assert!(layer_swatches(Operation::DitherEngrave).is_err());
    }

    #[test]
    fn the_raster_square_is_the_stated_size_with_its_pattern() {
        let pitch = LineInterval::offered(125).unwrap();
        let raster = raster_square(Mm::new(100.0), pitch).unwrap();
        assert_eq!(raster.size(), PixelSize::new(1250, 1250));
        let BurnPixels::Dithered(image) = &raster.pixels else {
            panic!("the calibration raster is dithered");
        };
        // The frame is 2 mm, 25 lines, thick on every side.
        for at in [0, 24, 1225, 1249] {
            assert!(image[(at, 600)] && image[(600, at)], "{at}");
        }
        assert!(!image[(25, 600)] && !image[(1224, 600)]);
        // The cross is 1 mm through the centre: 12.5 lines, so 13.
        assert!(image[(625, 300)] && image[(300, 625)]);
        assert!(image[(619, 300)] && image[(631, 300)]);
        assert!(!image[(618, 300)] && !image[(632, 300)]);
        // The patches, each 125 pixels across: columns, rows and a chequer.
        assert!(image[(125, 130)] && !image[(126, 130)] && image[(127, 131)]);
        assert!(image[(320, 125)] && !image[(320, 126)] && image[(321, 127)]);
        assert!(image[(125, 312)] && !image[(126, 312)] && image[(126, 313)]);
        // Between them, and in the other quarters, nothing.
        assert!(!image[(270, 130)] && !image[(900, 900)] && !image[(300, 300)]);

        // As a file it is the size it says.
        let info = png::inspect(&png::write_burn(&raster).unwrap()).unwrap();
        assert_eq!(info.size_px, PixelSize::new(1250, 1250));
        assert_eq!(info.bit_depth, 1);
        assert_eq!(info.size_mm, Some(Size::new(100.0, 100.0)));
    }

    #[test]
    fn the_raster_square_works_at_every_offered_interval() {
        // A square too large to make is refused, not attempted.
        let error = raster_square(Mm::new(1e6), LineInterval::offered(300).unwrap()).unwrap_err();
        assert!(
            error.to_string().contains("the most that is made is 30000"),
            "{error}"
        );

        for lines_per_cm in LineInterval::OFFERED_LINES_PER_CM {
            let pitch = LineInterval::offered(lines_per_cm).unwrap();
            // A hundred lines across for most, to keep the test quick; the
            // full 100 mm at four intervals across the range.
            let full = [10, 50, 125, 300].contains(&lines_per_cm);
            let (side, across) = if full {
                (100.0, lines_per_cm * 10)
            } else {
                (1000.0 / f64::from(lines_per_cm), 100)
            };
            let raster = raster_square(Mm::new(side), pitch).unwrap();
            assert_eq!(raster.size().width, across, "{lines_per_cm} lines per cm");
            let BurnPixels::Dithered(image) = &raster.pixels else {
                panic!("the calibration raster is dithered");
            };
            let pixels = raster.size().width;
            // Framed all round, crossed in the middle, blank bottom right.
            assert!(image[(0, 0)] && image[(pixels - 1, pixels - 1)]);
            assert!(image[(pixels / 2, pixels / 3)]);
            assert!(!image[(pixels * 3 / 4, pixels * 3 / 4)]);
        }
        // Too small to draw the pattern in.
        let coarse = LineInterval::offered(10).unwrap();
        let error = raster_square(Mm::new(30.0), coarse).unwrap_err();
        assert!(error.to_string().contains("only 30 lines"), "{error}");
        assert!(raster_square(Mm::new(0.0), coarse).is_err());
    }
}
