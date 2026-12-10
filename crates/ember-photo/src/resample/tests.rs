//! Tests of the one resample: what is exact about it, and what it does with
//! a warp, a turn, a crop and a cut-out.

use super::*;
use crate::frame::{Crop, Fit};
use crate::testing::{RowScale, Unsaid, Wild, interval};
use ember_core::raster::GrayImage;
use ember_core::warp::Identity;
use ember_fixtures::ramps;

/// A source from luminance values given row by row.
fn linear(width: u32, height: u32, value: impl FnMut(u32, u32) -> f32) -> Source {
    Source::from_linear(Raster::from_fn(width, height, value).unwrap(), None).unwrap()
}

/// The page on which a picture of `size` pixels lands with `per_line` of its
/// pixels to each line of `pitch`, across and down.
fn page(size: PixelSize, pitch: LineInterval, per_line: f64) -> Size {
    Size::new(
        f64::from(size.width) * pitch.mm() / per_line,
        f64::from(size.height) * pitch.mm() / per_line,
    )
}

fn flat_job(source: &Source, frame: &Frame, design: Size, lines: u32) -> Sampled {
    to_machine_grid(source, frame, &Identity::new(design), interval(lines)).unwrap()
}

// ---- The grid

#[test]
fn the_raster_is_the_machine_grid_of_the_output_page() {
    let source = linear(64, 40, |x, y| (x + y) as f32 / 104.0);
    let pitch = interval(125);
    let sampled = flat_job(&source, &Frame::default(), Size::new(100.0, 62.5), 125);
    // 62.5 mm is 781.25 lines: the nearest whole number is engraved.
    assert_eq!(sampled.size(), PixelSize::new(1250, 781));
    assert_eq!(
        sampled.size(),
        pitch.grid_size(Size::new(100.0, 62.5)).unwrap()
    );
    assert_eq!(sampled.pitch_mm(), pitch.mm());
    let engraved = sampled.physical_size();
    assert!((engraved.width.get() - 100.0).abs() < 1e-9);
    assert!((engraved.height.get() - 62.48).abs() < 1e-9);

    // Where the output page is not the design page, it is the output page
    // that sets the grid.
    let warp = RowScale {
        design: Size::new(80.0, 50.0),
        top: 1.0,
        bottom: 1.25,
    };
    let sampled = to_machine_grid(&source, &Frame::default(), &warp, interval(100)).unwrap();
    assert_eq!(sampled.size(), PixelSize::new(1000, 500));
}

#[test]
fn only_an_offered_interval_makes_a_machine_grid() {
    let source = linear(8, 8, |_, _| 0.5);
    let warp = Identity::new(Size::new(10.0, 10.0));
    for mm in [0.06, 0.03, 0.123] {
        let odd = LineInterval::from_mm(mm).unwrap();
        let error = to_machine_grid(&source, &Frame::default(), &warp, odd).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("offers only whole numbers from 10 to 300"),
            "{error}"
        );
    }
    // A preview may be on any grid.
    let sampled = to_grid(
        &source,
        &Frame::default(),
        &warp,
        PixelSize::new(33, 33),
        10.0 / 33.0,
    );
    assert_eq!(sampled.unwrap().size(), PixelSize::new(33, 33));
}

#[test]
fn a_grid_or_a_page_that_cannot_be_is_refused() {
    let source = linear(8, 8, |_, _| 0.5);
    let warp = Identity::new(Size::new(10.0, 10.0));
    let frame = Frame::default();
    for pitch in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(to_grid(&source, &frame, &warp, PixelSize::new(4, 4), pitch).is_err());
    }
    // More pixels than a raster may have, refused before any are made.
    let error = to_grid(
        &source,
        &frame,
        &warp,
        PixelSize::new(40_000, 40_000),
        0.001,
    )
    .unwrap_err();
    assert!(error.to_string().contains("1600 megapixels"), "{error}");
    // A page with no size, for the design or for the output.
    let nothing = Identity::new(Size::new(0.0, 10.0));
    assert!(to_grid(&source, &frame, &nothing, PixelSize::new(4, 4), 1.0).is_err());
    assert!(to_machine_grid(&source, &frame, &nothing, interval(100)).is_err());
    // A frame that cannot be used.
    let bad = Frame {
        rotate_deg: f64::NAN,
        ..Frame::default()
    };
    assert!(to_grid(&source, &bad, &warp, PixelSize::new(4, 4), 1.0).is_err());
}

// ---- What is exact

#[test]
fn a_picture_already_on_the_grid_passes_through_untouched() {
    let photo = ramps::synthetic_photo(97, 61, 7).unwrap();
    let picture = Picture::Gray8(photo);
    let source = Source::new(&picture);
    for lines in [10, 125, 143, 300] {
        let pitch = interval(lines);
        let design = page(picture.size(), pitch, 1.0);
        let sampled = flat_job(&source, &Frame::default(), design, lines);
        assert_eq!(sampled.size(), picture.size(), "{lines} lines per cm");
        // Bit for bit the picture's own luminance.
        assert_eq!(
            sampled.luminance(),
            &picture.luminance(),
            "{lines} lines per cm"
        );
        assert!(sampled.coverage().is_none());
    }
}

#[test]
fn the_faintest_value_beside_the_brightest_passes_through_untouched() {
    // The hardest case for exactness: 16-bit values a few codes above black
    // beside full white. The least trace of a neighbour would show.
    let picture = Picture::Gray16(
        Raster::from_fn(64, 48, |x, y| match (x + 2 * y) % 3 {
            0 => 1,
            1 => u16::MAX,
            _ => 2,
        })
        .unwrap(),
    );
    let source = Source::new(&picture);
    for lines in [37, 125, 299] {
        let design = page(picture.size(), interval(lines), 1.0);
        let sampled = flat_job(&source, &Frame::default(), design, lines);
        assert_eq!(
            sampled.luminance(),
            &picture.luminance(),
            "{lines} lines per cm"
        );
    }
}

#[test]
fn the_light_of_a_picture_survives_any_change_of_size() {
    // What the dither is held to later starts here: making the picture
    // larger or smaller neither adds light nor loses any, over the whole
    // picture or over any quarter of it.
    let photo = ramps::synthetic_photo(480, 360, 3).unwrap();
    let picture = Picture::Gray8(photo);
    let source = Source::new(&picture);
    // The mean of each quarter of an image, and of the whole.
    let means = |plane: &LinearImage| {
        let (width, height) = (plane.width(), plane.height());
        let mut sums = [0.0f64; 5];
        let mut counts = [0.0f64; 5];
        for y in 0..height {
            for x in 0..width {
                let quarter = usize::from(2 * x >= width) + 2 * usize::from(2 * y >= height);
                for part in [quarter, 4] {
                    sums[part] += f64::from(plane[(x, y)]);
                    counts[part] += 1.0;
                }
            }
        }
        [0, 1, 2, 3, 4].map(|part| sums[part] / counts[part])
    };
    let before = means(&picture.luminance());
    for per_line in [0.37, 0.8, 1.0, 1.3, 2.0, 3.0, 3.7, 6.55, 12.0] {
        let design = page(picture.size(), interval(125), per_line);
        let sampled = flat_job(&source, &Frame::default(), design, 125);
        let after = means(sampled.luminance());
        for (part, (before, after)) in before.iter().zip(after).enumerate() {
            // The whole is held to a thousandth. A quarter is held less
            // tightly: on a coarser grid its own edge falls up to half a
            // line from where it fell in the picture.
            let slack = if part == 4 { 0.001 } else { 0.006 };
            assert!(
                (after - before).abs() < slack,
                "{per_line} picture pixels a line, part {part}: {before} became {after}"
            );
        }
    }
}

#[test]
fn a_flat_tone_stays_that_tone_exactly() {
    let tone = 0.372_156_87f32;
    let source = linear(211, 157, |_, _| tone);
    let frames = [
        Frame::default(),
        Frame {
            rotate_deg: 33.0,
            ..Frame::default()
        },
        Frame {
            rotate_deg: 90.0,
            crop_px: Some(Crop {
                x: 10.3,
                y: 20.7,
                width: 100.1,
                height: 151.9,
            }),
            fit: Fit::Stretch,
        },
        Frame {
            rotate_deg: -7.5,
            crop_px: None,
            fit: Fit::Cover,
        },
    ];
    let pages = [
        Size::new(6.3, 4.7),
        Size::new(16.88, 12.56),
        Size::new(51.0, 38.0),
    ];
    let mut covered = 0usize;
    for frame in &frames {
        for design in pages {
            let warps: [Box<dyn Warp>; 2] = [
                Box::new(Identity::new(design)),
                Box::new(RowScale {
                    design,
                    top: 0.8,
                    bottom: 1.3,
                }),
            ];
            for warp in &warps {
                let sampled = to_machine_grid(&source, frame, warp, interval(125)).unwrap();
                let coverage = sampled.coverage();
                for (index, &value) in sampled.luminance().as_slice().iter().enumerate() {
                    let kept = coverage.map_or(1.0, |plane| plane.as_slice()[index]);
                    if kept > 0.0 {
                        assert_eq!(kept, 1.0, "an opaque picture covers a pixel or does not");
                        assert_eq!(value, tone, "{frame:?} on {design}");
                        covered += 1;
                    } else {
                        assert_eq!(value, 0.0);
                    }
                }
            }
        }
    }
    assert!(covered > 500_000, "only {covered} pixels were covered");
}

#[test]
fn a_ramp_stays_a_ramp_when_enlarged_or_reduced_by_a_whole_number() {
    // Luminance rising by a steady step per picture pixel, across and down.
    let (width, height) = (60u32, 40u32);
    let at = |x: f64, y: f64| 0.1 + 0.009 * x + 0.004 * y;
    let source = linear(width, height, |x, y| {
        at(f64::from(x) + 0.5, f64::from(y) + 0.5) as f32
    });
    for per_line in [1.0 / 3.0, 0.4, 1.0, 2.0, 4.0] {
        let design = page(PixelSize::new(width, height), interval(125), per_line);
        let sampled = flat_job(&source, &Frame::default(), design, 125);
        let size = sampled.size();
        // Away from the border, where the last pixel is repeated.
        let margin = (2.0 / per_line).ceil() as u32 + 1;
        let mut worst = 0.0f64;
        for y in margin..size.height - margin {
            for x in margin..size.width - margin {
                let expected = at(
                    (f64::from(x) + 0.5) * per_line,
                    (f64::from(y) + 0.5) * per_line,
                );
                worst = worst.max((f64::from(sampled.luminance()[(x, y)]) - expected).abs());
            }
        }
        assert!(
            worst < 2e-7,
            "{per_line} picture pixels a line: off by {worst}"
        );
    }
}

#[test]
fn an_edge_lands_where_the_page_says_to_a_fraction_of_a_pixel() {
    // Black left of picture pixel 137, white from it on, in every row. The
    // black of an output row, added up, is where the edge is.
    let (width, height, edge) = (400u32, 12u32, 137.0);
    let source = linear(
        width,
        height,
        |x, _| if f64::from(x) < edge { 0.0 } else { 1.0 },
    );
    for per_line in [0.3, 0.625, 1.0, 1.6, 2.5, 3.7, 9.1] {
        let design = page(PixelSize::new(width, height), interval(125), per_line);
        let sampled = flat_job(&source, &Frame::default(), design, 125);
        let row = sampled.luminance().row(sampled.size().height / 2);
        let black: f64 = row.iter().map(|&value| 1.0 - f64::from(value)).sum();
        let expected = edge / per_line;
        assert!(
            (black - expected).abs() < 0.05,
            "{per_line} picture pixels a line: the edge is at {black}, not {expected}"
        );
    }

    // And with a crop that starts part of the way into a pixel: no half
    // pixel is gained or lost.
    let frame = Frame {
        crop_px: Some(Crop {
            x: 20.25,
            y: 0.0,
            width: 300.0,
            height: 12.0,
        }),
        fit: Fit::Stretch,
        ..Frame::default()
    };
    let design = page(PixelSize::new(300, 12), interval(125), 2.0);
    let sampled = flat_job(&source, &frame, design, 125);
    assert_eq!(sampled.size(), PixelSize::new(150, 6));
    let black: f64 = sampled
        .luminance()
        .row(3)
        .iter()
        .map(|&v| 1.0 - f64::from(v))
        .sum();
    let expected = (edge - 20.25) / 2.0;
    assert!(
        (black - expected).abs() < 0.05,
        "{black} against {expected}"
    );
}

#[test]
fn fine_detail_is_averaged_when_reduced_not_skipped() {
    // Columns of black and white one pixel wide. Reduced, they must come out
    // as their average, never as stripes of some other width.
    let source = linear(600, 20, |x, _| (x % 2) as f32);
    for per_line in [2.0, 2.6, 4.3, 7.77, 20.0] {
        let design = page(PixelSize::new(600, 20), interval(125), per_line);
        let sampled = flat_job(&source, &Frame::default(), design, 125);
        let row = sampled.luminance().row(sampled.size().height / 2);
        let inner = &row[2..row.len() - 2];
        let (low, high) = inner.iter().fold((1.0f32, 0.0f32), |(low, high), &v| {
            (low.min(v), high.max(v))
        });
        assert!(
            low > 0.48 && high < 0.52,
            "{per_line} picture pixels a line: from {low} to {high}"
        );
    }
}

#[test]
fn enlarging_is_cubic_interpolation_between_the_nearest_pixels() {
    // Enlarged four times, the value half-way between two pixels is the
    // Catmull-Rom one: nine sixteenths of each neighbour less a sixteenth
    // of each of the next two.
    let values = [0.2f32, 0.1, 0.7, 0.9, 0.4, 0.3];
    let source = linear(6, 1, |x, _| values[x as usize]);
    let frame = Frame {
        fit: Fit::Stretch,
        ..Frame::default()
    };
    // Twelve lines across six pixels: line centres at 0.25, 0.75, 1.25...
    // picture pixels; none is half-way. With 13 lines the centres are at
    // (i + 0.5) * 6 / 13, and the seventh is at 3: half-way between the
    // pixels whose centres are at 2.5 and 3.5.
    let pitch = interval(100);
    let design = Size::new(1.3, 0.1);
    let sampled = to_machine_grid(&source, &frame, &Identity::new(design), pitch).unwrap();
    assert_eq!(sampled.size(), PixelSize::new(13, 1));
    let expected = (9.0 * (0.7 + 0.9) - (0.1 + 0.4)) / 16.0;
    assert!(
        (f64::from(sampled.luminance()[(6, 0)]) - expected).abs() < 1e-6,
        "{} against {expected}",
        sampled.luminance()[(6, 0)]
    );
}

// ---- Turns and crops

#[test]
fn a_quarter_turn_moves_pixels_and_changes_none() {
    let (width, height) = (5u32, 3u32);
    let source = linear(width, height, |x, y| (1 + x + 10 * y) as f32 / 64.0);
    let value = |x: u32, y: u32| (1 + x + 10 * y) as f32 / 64.0;
    let pitch = interval(125);

    // Clockwise: the left column of the result is the bottom row of the
    // picture.
    let frame = Frame {
        rotate_deg: 90.0,
        ..Frame::default()
    };
    let sampled = flat_job(&source, &frame, page(PixelSize::new(3, 5), pitch, 1.0), 125);
    assert_eq!(sampled.size(), PixelSize::new(3, 5));
    assert!(sampled.coverage().is_none());
    for j in 0..5 {
        for i in 0..3 {
            assert_eq!(sampled.luminance()[(i, j)], value(j, 2 - i), "({i}, {j})");
        }
    }

    // Upside down.
    let frame = Frame {
        rotate_deg: 180.0,
        ..Frame::default()
    };
    let sampled = flat_job(&source, &frame, page(PixelSize::new(5, 3), pitch, 1.0), 125);
    for j in 0..3 {
        for i in 0..5 {
            assert_eq!(
                sampled.luminance()[(i, j)],
                value(4 - i, 2 - j),
                "({i}, {j})"
            );
        }
    }

    // Anticlockwise: the left column of the result is the top row of the
    // picture, read right to left.
    let frame = Frame {
        rotate_deg: 270.0,
        ..Frame::default()
    };
    let sampled = flat_job(&source, &frame, page(PixelSize::new(3, 5), pitch, 1.0), 125);
    for j in 0..5 {
        for i in 0..3 {
            assert_eq!(sampled.luminance()[(i, j)], value(4 - j, i), "({i}, {j})");
        }
    }
}

#[test]
fn a_crop_on_whole_pixels_is_those_pixels() {
    let source = linear(40, 30, |x, y| (x + 40 * y) as f32 / 1200.0);
    let frame = Frame {
        crop_px: Some(Crop {
            x: 7.0,
            y: 11.0,
            width: 20.0,
            height: 10.0,
        }),
        ..Frame::default()
    };
    let sampled = flat_job(
        &source,
        &frame,
        page(PixelSize::new(20, 10), interval(125), 1.0),
        125,
    );
    assert_eq!(sampled.size(), PixelSize::new(20, 10));
    for j in 0..10 {
        for i in 0..20 {
            let expected = (i + 7 + 40 * (j + 11)) as f32 / 1200.0;
            assert_eq!(sampled.luminance()[(i, j)], expected);
        }
    }
}

#[test]
fn what_the_page_shows_outside_the_picture_is_blank() {
    // A wide picture contained on a square page: a strip above and below
    // shows nothing.
    let source = linear(60, 20, |_, _| 0.8);
    let sampled = flat_job(&source, &Frame::default(), Size::new(4.8, 4.8), 125);
    assert_eq!(sampled.size(), PixelSize::new(60, 60));
    let coverage = sampled.coverage().expect("part of the page is blank");
    for j in 0..60 {
        let inside = (20..40).contains(&j);
        for i in 0..60 {
            assert_eq!(
                coverage[(i, j)],
                if inside { 1.0 } else { 0.0 },
                "({i}, {j})"
            );
            assert_eq!(sampled.luminance()[(i, j)], if inside { 0.8 } else { 0.0 });
        }
    }

    // A picture turned by an odd angle leaves the corners of its box blank,
    // and covers its middle.
    let frame = Frame {
        rotate_deg: 45.0,
        ..Frame::default()
    };
    let square = linear(50, 50, |_, _| 0.25);
    let sampled = flat_job(&square, &frame, Size::new(8.0, 8.0), 125);
    let coverage = sampled.coverage().expect("the corners are blank");
    assert_eq!(coverage[(0, 0)], 0.0);
    assert_eq!(coverage[(99, 99)], 0.0);
    assert_eq!(coverage[(50, 50)], 1.0);
    assert_eq!(sampled.luminance()[(50, 50)], 0.25);
    // Half the box is picture.
    let kept: f64 = coverage.as_slice().iter().map(|&v| f64::from(v)).sum();
    assert!((kept / 10_000.0 - 0.5).abs() < 0.02, "{kept}");
}

// ---- Coverage: alpha and masks

#[test]
fn a_clear_pixel_adds_nothing_to_its_neighbours() {
    // Columns by turns white and opaque, black and clear. Reduced two to
    // one, every pixel is half covered, and what is covered is white: the
    // black stored in the clear pixels is never seen.
    let picture = Picture::GrayAlpha8(
        Raster::from_fn(40, 20, |x, _| if x % 2 == 0 { [255, 255] } else { [0, 0] }).unwrap(),
    );
    let source = Source::new(&picture);
    let design = page(picture.size(), interval(125), 2.0);
    let sampled = flat_job(&source, &Frame::default(), design, 125);
    assert_eq!(sampled.size(), PixelSize::new(20, 10));
    let coverage = sampled.coverage().expect("half of it is clear");
    for y in 0..10 {
        for x in 0..20 {
            // What is covered is white, everywhere.
            assert_eq!(sampled.luminance()[(x, y)], 1.0, "({x}, {y})");
            // Away from the two ends, where the last column is repeated,
            // half of every pixel is covered.
            if (2..18).contains(&x) {
                assert_eq!(coverage[(x, y)], 0.5, "({x}, {y})");
            }
        }
    }
}

#[test]
fn a_cut_out_keeps_its_tone_to_the_edge() {
    // A grey disc cut out of a picture whose discarded part is stored as
    // white. Reduced, the rim of the disc is partly covered, and what is
    // covered is still the grey of the disc, not a blend with the white.
    let tone = 0.3f32;
    let size = 200u32;
    let inside = |x: u32, y: u32| {
        let (dx, dy) = (f64::from(x) - 99.5, f64::from(y) - 99.5);
        dx * dx + dy * dy < 80.0 * 80.0
    };
    let luminance = Raster::from_fn(size, size, |x, y| if inside(x, y) { tone } else { 1.0 });
    let mask = Raster::from_fn(size, size, |x, y| f32::from(u8::from(inside(x, y))));
    let source = Source::from_linear(luminance.unwrap(), None)
        .unwrap()
        .with_mask(&mask.unwrap());
    let design = page(PixelSize::new(size, size), interval(125), 4.4);
    let sampled = flat_job(&source, &Frame::default(), design, 125);
    let coverage = sampled.coverage().expect("the disc is cut out");
    let (mut rim, mut blank) = (0, 0);
    for (&value, &kept) in sampled
        .luminance()
        .as_slice()
        .iter()
        .zip(coverage.as_slice())
    {
        if kept == 0.0 {
            blank += 1;
            assert_eq!(value, 0.0);
        } else {
            if kept < 1.0 {
                rim += 1;
            }
            assert!((value - tone).abs() < 1e-6, "{value} at coverage {kept}");
        }
    }
    assert!(rim > 50 && blank > 100, "{rim} on the rim, {blank} blank");
    // The disc has the area it had.
    let area: f64 = coverage.as_slice().iter().map(|&v| f64::from(v)).sum();
    let expected = std::f64::consts::PI * 80.0 * 80.0 / (4.4 * 4.4);
    assert!(
        (area / expected - 1.0).abs() < 0.01,
        "{area} against {expected}"
    );
}

// ---- The warp

#[test]
fn a_warp_that_changes_nothing_gives_what_the_identity_gives() {
    let photo = ramps::synthetic_photo(173, 131, 11).unwrap();
    let source = Source::new(&Picture::Gray8(photo));
    let frames = [
        Frame::default(),
        Frame {
            rotate_deg: 270.0,
            ..Frame::default()
        },
        Frame {
            crop_px: Some(Crop {
                x: 3.3,
                y: 1.9,
                width: 150.2,
                height: 100.4,
            }),
            fit: Fit::Cover,
            ..Frame::default()
        },
        Frame {
            rotate_deg: 17.0,
            ..Frame::default()
        },
    ];
    // On the grid, reduced and enlarged, by amounts that are not whole.
    let pages = [
        page(PixelSize::new(173, 131), interval(125), 1.0),
        Size::new(5.84, 4.4),
        Size::new(22.64, 17.04),
    ];
    for frame in &frames {
        for design in pages {
            let owned_up = Identity::new(design);
            let unsaid = Unsaid(owned_up);
            let pitch = interval(125);
            let size = pitch.grid_size(design).unwrap();
            let one = to_grid_on(&source, frame, &owned_up, size, pitch.mm(), 1).unwrap();
            let other = to_grid_on(&source, frame, &unsaid, size, pitch.mm(), 1).unwrap();
            // Bit for bit, though one is worked out a column and a row at a
            // time and the other pixel by pixel.
            assert_eq!(one, other, "{frame:?} on {design}");
        }
    }
}

#[test]
fn each_row_is_drawn_as_wide_as_the_warp_says() {
    // The design: 80 x 50 mm, black to the left of 60 mm and white to the
    // right. Each row is drawn wider about the centre line, from 1 at the
    // top to 1.25 at the bottom, so the output page is 100 mm wide.
    let warp = RowScale {
        design: Size::new(80.0, 50.0),
        top: 1.0,
        bottom: 1.25,
    };
    let source = linear(800, 500, |x, _| if x < 600 { 0.0 } else { 1.0 });
    let sampled = to_machine_grid(&source, &Frame::default(), &warp, interval(100)).unwrap();
    assert_eq!(sampled.size(), PixelSize::new(1000, 500));
    let coverage = sampled
        .coverage()
        .expect("the narrow rows leave blank margins");
    for j in [0u32, 99, 250, 400, 499] {
        let factor = warp.factor((f64::from(j) + 0.5) * 0.1);
        let covered: f64 = coverage.row(j).iter().map(|&v| f64::from(v)).sum();
        let black: f64 = sampled
            .luminance()
            .row(j)
            .iter()
            .zip(coverage.row(j))
            .map(|(&value, &kept)| f64::from(kept) * (1.0 - f64::from(value)))
            .sum();
        // The row is 80 mm of design drawn `factor` times as wide; three
        // quarters of it are black. The margins are cut to whole pixels.
        assert!(
            (covered - 800.0 * factor).abs() <= 1.0,
            "row {j}: {covered} covered"
        );
        assert!(
            (black - 600.0 * factor).abs() <= 1.0,
            "row {j}: {black} black"
        );
        // Blank at both ends, by the same amount.
        let first = coverage.row(j).iter().position(|&v| v > 0.0).unwrap();
        let last = coverage.row(j).iter().rposition(|&v| v > 0.0).unwrap();
        assert_eq!(first, 999 - last, "row {j}");
    }
    // The bottom row fills the page; the top row leaves a tenth at each
    // side.
    assert_eq!(coverage[(0, 499)], 1.0);
    assert_eq!(coverage[(99, 0)], 0.0);
    assert_eq!(coverage[(100, 0)], 1.0);
}

#[test]
fn a_row_that_is_drawn_narrower_is_averaged_over_more_of_the_picture() {
    // Stripes one picture pixel wide. Where the warp draws a row at half
    // width, two stripes land on each line and must come out as their
    // average; where it draws the row at full width they come out as they
    // are.
    let warp = RowScale {
        design: Size::new(40.0, 20.0),
        top: 0.5,
        bottom: 1.0,
    };
    let source = linear(400, 200, |x, _| (x % 2) as f32);
    let sampled = to_machine_grid(&source, &Frame::default(), &warp, interval(100)).unwrap();
    assert_eq!(sampled.size(), PixelSize::new(400, 200));
    let coverage = sampled.coverage().expect("the top rows leave margins");
    let spread = |j: u32| {
        let row: Vec<f32> = sampled
            .luminance()
            .row(j)
            .iter()
            .zip(coverage.row(j))
            .filter(|&(_, &kept)| kept > 0.0)
            .map(|(&value, _)| value)
            .collect();
        let inner = &row[3..row.len() - 3];
        inner.iter().fold((1.0f32, 0.0f32), |(low, high), &v| {
            (low.min(v), high.max(v))
        })
    };
    let (low, high) = spread(0);
    assert!(low > 0.45 && high < 0.55, "top row: {low} to {high}");
    let (low, high) = spread(199);
    assert!(low < 0.05 && high > 0.95, "bottom row: {low} to {high}");
}

#[test]
fn a_warp_that_runs_wild_leaves_blanks_and_breaks_nothing() {
    let design = Size::new(20.0, 20.0);
    let source = linear(100, 100, |_, _| 0.6);
    let sampled =
        to_machine_grid(&source, &Frame::default(), &Wild(design), interval(100)).unwrap();
    let coverage = sampled.coverage().expect("most of it is blank");
    // No answer for the left quarter, nowhere near the design for the
    // bottom quarter, and the picture everywhere else.
    assert_eq!(coverage[(10, 100)], 0.0);
    assert_eq!(coverage[(100, 190)], 0.0);
    assert_eq!(coverage[(100, 100)], 1.0);
    assert_eq!(sampled.luminance()[(100, 100)], 0.6);
    assert!(sampled.luminance().as_slice().iter().all(|v| v.is_finite()));
    // Beside the part with no answer the picture is still read.
    assert_eq!(coverage[(50, 100)], 1.0);
    assert_eq!(sampled.luminance()[(50, 100)], 0.6);
    assert_eq!(coverage[(49, 100)], 0.0);
}

// ---- Threads

#[test]
fn the_result_is_the_same_on_any_number_of_threads() {
    let photo = ramps::synthetic_photo(900, 700, 5).unwrap();
    let source = Source::new(&Picture::Gray8(photo));
    let design = Size::new(60.0, 46.0);
    let pitch = interval(125);
    let size = pitch.grid_size(design).unwrap();
    assert!(threads::bands(size.width as usize, size.height as usize, 7).len() > 1);
    let turned = Frame {
        rotate_deg: 12.0,
        ..Frame::default()
    };
    let taper = RowScale {
        design,
        top: 0.9,
        bottom: 1.2,
    };
    let flat = Identity::new(design);
    let cases: [(&Frame, &dyn Warp, PixelSize); 3] = [
        (&Frame::default(), &flat, size),
        (&turned, &flat, size),
        (
            &Frame::default(),
            &taper,
            pitch.grid_size(taper.output_size()).unwrap(),
        ),
    ];
    for (frame, warp, size) in cases {
        let one = to_grid_on(&source, frame, warp, size, pitch.mm(), 1).unwrap();
        for threads in [2, 7, 32] {
            let many = to_grid_on(&source, frame, warp, size, pitch.mm(), threads).unwrap();
            assert_eq!(one, many, "{threads} threads");
        }
    }
}

// ---- Previews

#[test]
fn a_preview_grid_shows_the_whole_page_at_a_wanted_size() {
    let (size, pitch) = preview_grid(Size::new(150.0, 100.0), 600).unwrap();
    assert_eq!(size, PixelSize::new(600, 400));
    assert_eq!(pitch, 0.25);
    let (size, pitch) = preview_grid(Size::new(30.0, 90.0), 300).unwrap();
    assert_eq!(size, PixelSize::new(100, 300));
    assert!((pitch - 0.3).abs() < 1e-12);
    // A sliver still has a pixel.
    let (size, _) = preview_grid(Size::new(1000.0, 0.1), 50).unwrap();
    assert_eq!(size, PixelSize::new(50, 1));
    assert!(preview_grid(Size::new(10.0, 10.0), 0).is_err());
    assert!(preview_grid(Size::new(0.0, 10.0), 100).is_err());
}

#[test]
fn a_reduced_source_is_the_same_picture_smaller() {
    let photo = ramps::synthetic_photo(640, 480, 9).unwrap();
    let picture = Picture::Gray8(photo);
    let source = Source::new(&picture);
    let small = reduced(&source, 160).unwrap();
    assert_eq!(small.size(), PixelSize::new(160, 120));
    assert!(small.is_opaque());
    // Four to one each way: it has the light the picture has.
    let mean = |plane: &LinearImage| {
        plane.as_slice().iter().map(|&v| f64::from(v)).sum::<f64>() / plane.as_slice().len() as f64
    };
    let (before, after) = (mean(&picture.luminance()), mean(small.premultiplied()));
    assert!((before - after).abs() < 0.001, "{before} became {after}");

    // One that is already small enough comes back as it is.
    assert_eq!(reduced(&source, 640).unwrap(), source);
    assert_eq!(reduced(&source, 5000).unwrap(), source);
    assert!(reduced(&source, 0).is_err());

    // A cut-out stays a cut-out.
    let mask = Raster::from_fn(640, 480, |x, _| if x < 320 { 1.0 } else { 0.0 }).unwrap();
    let small = reduced(&source.with_mask(&mask), 64).unwrap();
    assert_eq!(small.size(), PixelSize::new(64, 48));
    assert_eq!(small.pixel(10, 10).unwrap().1, 1.0);
    assert_eq!(small.pixel(50, 10).unwrap(), (0.0, 0.0));
}

#[test]
fn the_picture_on_a_grid_can_be_shown() {
    let source = linear(2, 1, |x, _| if x == 0 { 0.0 } else { 1.0 });
    let design = Size::new(0.16, 0.08);
    let sampled = flat_job(&source, &Frame::default(), design, 125);
    assert_eq!(
        sampled.to_picture(),
        Picture::Gray8(GrayImage::from_vec(2, 1, vec![0, 255]).unwrap())
    );
    // Linear light is encoded as sRGB for the screen: half the light is
    // code 188, not 128.
    let half = Sampled::new(Raster::new(1, 1, 0.5f32).unwrap(), None, 0.1).unwrap();
    assert_eq!(
        half.to_picture(),
        Picture::Gray8(GrayImage::new(1, 1, 188).unwrap())
    );
    // Coverage is shown as transparency.
    let part = Sampled::new(
        Raster::new(2, 1, 1.0f32).unwrap(),
        Some(Raster::from_vec(2, 1, vec![0.0f32, 0.5]).unwrap()),
        0.1,
    )
    .unwrap();
    assert_eq!(
        part.to_picture(),
        Picture::GrayAlpha8(Raster::from_vec(2, 1, vec![[255, 0], [255, 128]]).unwrap())
    );
}

#[test]
fn a_picture_on_a_grid_is_checked_when_it_is_made() {
    let plane = || Raster::from_vec(2, 1, vec![1.5f32, f32::NAN]).unwrap();
    let sampled = Sampled::new(plane(), None, 0.08).unwrap();
    assert_eq!(sampled.luminance().as_slice(), &[1.0, 0.0]);
    assert!(sampled.coverage().is_none());
    // Coverage that covers everything is no coverage.
    let whole = Raster::new(2, 1, 1.0f32).unwrap();
    assert!(
        Sampled::new(plane(), Some(whole), 0.08)
            .unwrap()
            .coverage()
            .is_none()
    );
    let wrong = Raster::new(3, 1, 1.0f32).unwrap();
    assert!(Sampled::new(plane(), Some(wrong), 0.08).is_err());
    for pitch in [0.0, -0.1, f64::NAN] {
        assert!(Sampled::new(plane(), None, pitch).is_err());
    }
}

// ---- The weights

#[test]
fn the_kernel_is_one_on_a_pixel_and_nothing_on_its_neighbours() {
    assert_eq!(kernel(0.0), 1.0);
    for whole in [1.0, 2.0, 3.0, 40.0] {
        assert_eq!(kernel(whole), 0.0);
        assert_eq!(kernel(-whole), 0.0);
    }
    // Half-way between two pixels: nine sixteenths of each, less a
    // sixteenth of each of the next two.
    assert_eq!(kernel(0.5), 0.5625);
    assert_eq!(kernel(1.5), -0.0625);
    for step in 0..=3000 {
        let x = f64::from(step) / 1000.0;
        assert_eq!(kernel(x), kernel(-x));
    }
}

#[test]
fn the_kernel_keeps_a_flat_tone_and_a_steady_ramp() {
    // Wherever a point lies between pixels, the weights of the pixels round
    // it add up to one, and weigh their own positions to the point's.
    for step in 0..1000 {
        let x = f64::from(step) / 1000.0;
        let (mut sum, mut place) = (0.0, 0.0);
        for k in -3..=4 {
            let weight = kernel(f64::from(k) - x);
            sum += weight;
            place += weight * f64::from(k);
        }
        assert!((sum - 1.0).abs() < 1e-14, "{x}: {sum}");
        assert!((place - x).abs() < 1e-14, "{x}: {place}");
    }
}

#[test]
fn weights_sum_to_one_and_stay_in_the_picture() {
    let mut weights = Vec::new();
    for len in [1usize, 2, 3, 7, 100] {
        for extent in [1.0, 1.4, 2.0, 3.0, 8.5, 250.0, 1e9] {
            for step in 0..=20 {
                let centre = len as f64 * f64::from(step) / 20.0;
                let first = taps(centre, extent, len, &mut weights);
                assert!(!weights.is_empty());
                assert!(
                    first + weights.len() <= len,
                    "{len} px, {extent} wide at {centre}"
                );
                let sum: f64 = weights.iter().sum();
                assert!((sum - 1.0).abs() < 1e-12, "{sum}");
            }
        }
    }
    // On a pixel's centre, at one pixel wide: that pixel and no other.
    assert_eq!(taps(41.5, 1.0, 100, &mut weights), 41);
    assert_eq!(weights, [1.0]);
    // Between two pixels, at one pixel wide: cubic interpolation.
    assert_eq!(taps(42.0, 1.0, 100, &mut weights), 40);
    assert_eq!(weights, [-0.0625, 0.5625, 0.5625, -0.0625]);
    // On the edge between two pixels, two wide: the same kernel at twice
    // the width, over eight pixels.
    assert_eq!(taps(42.0, 2.0, 100, &mut weights), 38);
    assert_eq!(
        weights,
        [
            -0.011_718_75,
            -0.035_156_25,
            0.113_281_25,
            0.433_593_75,
            0.433_593_75,
            0.113_281_25,
            -0.035_156_25,
            -0.011_718_75
        ]
    );
    // Past the end of the picture the last pixel is repeated.
    assert_eq!(taps(0.0, 1.0, 100, &mut weights), 0);
    let sum: f64 = weights.iter().sum();
    assert!((sum - 1.0).abs() < 1e-15 && weights[0] > 0.5);
}

#[test]
fn a_position_a_hair_off_a_pixel_is_taken_as_on_it() {
    assert_eq!(snap_to_half(41.5 + 3e-13), 41.5);
    assert_eq!(snap_to_half(42.0 - 3e-13), 42.0);
    assert_eq!(snap_to_half(41.75), 41.75);
    assert_eq!(snap_to_half(41.5 + 1e-6), 41.5 + 1e-6);
    assert_eq!(snap_to_whole(2.0 + 4e-10), 2.0);
    assert_eq!(snap_to_whole(2.000_001), 2.000_001);
    // A footprint is never narrower than a pixel, whatever is measured.
    assert_eq!(extent(0.3), 1.0);
    assert_eq!(extent(0.0), 1.0);
    assert_eq!(extent(f64::NAN), 1.0);
    assert_eq!(extent(f64::INFINITY), 1.0);
    assert_eq!(extent(2.5), 2.5);
}

#[test]
fn a_slope_is_measured_across_the_neighbours_that_are_points() {
    let p = |x: f64, y: f64| Point::new(x, y);
    let nowhere = p(f64::NAN, 0.0);
    // Two pixels of 0.1 mm apart, the point has moved 0.3 and 0.1.
    assert_eq!(
        slope(p(1.0, 5.0), p(1.15, 5.05), p(1.3, 5.1), 0.1),
        (1.5, 0.5)
    );
    // With one neighbour missing the other is used alone.
    assert_eq!(slope(nowhere, p(1.15, 5.05), p(1.3, 5.1), 0.1), (1.5, 0.5));
    assert_eq!(slope(p(1.0, 5.0), p(1.15, 5.05), nowhere, 0.1), (1.5, 0.5));
    assert_eq!(slope(nowhere, p(1.0, 5.0), nowhere, 0.1), (0.0, 0.0));
    // The last bits of arithmetic do not make a still warp move.
    let pitch = 0.08;
    let (x, y) = slope(
        p(17.5 * pitch, 3.0),
        p(18.5 * pitch, 3.0),
        p(19.5 * pitch, 3.0),
        pitch,
    );
    assert_eq!((x, y), (1.0, 0.0));
}
