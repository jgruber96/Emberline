//! Tests of the preview as a whole. The exposure is held to a second
//! calculation that shares nothing with it but the model's definition.

use ember_core::geometry::{PixelSize, Size};
use ember_core::material::{BurnResult, Material};
use ember_core::raster::{BitImage, BurnRaster, GrayImage, Raster};
use ember_core::tone::ToneCurve;
use ember_core::units::LineInterval;
use ember_core::vector::Point;
use ember_core::warp::{Identity, Warp};

use super::expose::{Exposure, Frame, expose};
use super::model::Geometry;
use super::*;

/// Repeatable noise for making test grids.
struct Noise(u64);

impl Noise {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn bits(&mut self, width: u32, height: u32, on_in_256: u64) -> BitImage {
        BitImage::from_fn(width, height, |_, _| self.next() % 256 < on_in_256).unwrap()
    }

    fn levels(&mut self, width: u32, height: u32) -> GrayImage {
        GrayImage::from_fn(width, height, |_, _| (self.next() % 256) as u8).unwrap()
    }
}

fn rows_of(image: &dyn Levels) -> Vec<Vec<f64>> {
    let size = image.size();
    (0..size.height)
        .map(|y| {
            let mut row = vec![0.0; size.width as usize];
            image.fill(y, &mut row);
            row
        })
        .collect()
}

/// The dose at a point, straight from the model's definition: for every
/// pass within half the spot's height, the mean of its row over the spot's
/// width.
fn dose_at(grid: &[Vec<f64>], across: f64, down: f64, x: f64, y: f64) -> f64 {
    let mut dose = 0.0;
    for (j, row) in grid.iter().enumerate() {
        if (y - (j as f64 + 0.5)).abs() < down / 2.0 {
            let (from, to) = (x - across / 2.0, x + across / 2.0);
            let mut sum = 0.0;
            for (i, &level) in row.iter().enumerate() {
                let overlap = to.min(i as f64 + 1.0) - from.max(i as f64);
                if overlap > 0.0 {
                    sum += level * overlap;
                }
            }
            dose += sum / across;
        }
    }
    dose
}

/// The mean mark over each pixel of `frame`, by adding the definition up:
/// exactly down the page (the dose only changes where a pass begins or
/// ends), and at many points across it.
fn by_definition(grid: &[Vec<f64>], across: f64, down: f64, frame: &Frame) -> Vec<f64> {
    const SAMPLES: usize = 200;
    let mut marks = Vec::with_capacity(frame.width * frame.height);
    for py in 0..frame.height {
        let (top, bottom) = (
            frame.y0 + py as f64 * frame.step,
            frame.y0 + (py + 1) as f64 * frame.step,
        );
        // Every height within the pixel at which a pass begins or ends.
        let mut heights = vec![top, bottom];
        for j in 0..grid.len() {
            for edge in [j as f64 + 0.5 - down / 2.0, j as f64 + 0.5 + down / 2.0] {
                if edge > top && edge < bottom {
                    heights.push(edge);
                }
            }
        }
        heights.sort_by(f64::total_cmp);
        for px in 0..frame.width {
            let left = frame.x0 + px as f64 * frame.step;
            let mut total = 0.0;
            for strip in heights.windows(2) {
                let y = 0.5 * (strip[0] + strip[1]);
                let mut sum = 0.0;
                for sample in 0..SAMPLES {
                    let x = left + (sample as f64 + 0.5) / SAMPLES as f64 * frame.step;
                    sum += dose_at(grid, across, down, x, y).min(1.0);
                }
                total += sum / SAMPLES as f64 * (strip[1] - strip[0]);
            }
            marks.push(total / frame.step);
        }
    }
    marks
}

fn exposed(image: &dyn Levels, across: f64, down: f64, frame: &Frame) -> Exposure {
    let geometry = Geometry::new(1.0, Spot::new(across, down).unwrap()).unwrap();
    expose(image, &geometry, frame, None)
}

const SPOTS: [(f64, f64); 8] = [
    (1.0, 1.0),
    (1.6, 1.6),
    (2.4, 2.4),
    (0.6, 0.6),
    (1.3, 0.8),
    (2.0, 3.0),
    (0.25, 2.2),
    (4.7, 1.0),
];

/// Frames that look at a 9 by 7 grid from far, from 1:1 off the pixel
/// lattice, and from close, each reaching past the grid.
fn frames() -> Vec<Frame> {
    vec![
        Frame {
            x0: -3.0,
            y0: -3.0,
            step: 2.5,
            width: 6,
            height: 6,
        },
        Frame {
            x0: -1.3,
            y0: -0.7,
            step: 1.0,
            width: 12,
            height: 9,
        },
        Frame {
            x0: 2.1,
            y0: 1.9,
            step: 0.37,
            width: 11,
            height: 9,
        },
        Frame {
            x0: 0.0,
            y0: 0.0,
            step: 3.0,
            width: 3,
            height: 3,
        },
    ]
}

#[test]
fn the_exposure_is_the_models_definition_added_up() {
    let mut noise = Noise(0x9E37_79B9_7F4A_7C15);
    let dots = noise.bits(9, 7, 110);
    let power = noise.levels(9, 7);
    for (across, down) in SPOTS {
        for frame in frames() {
            for (name, image) in [("dots", &dots as &dyn Levels), ("power", &power)] {
                let expected = by_definition(&rows_of(image), across, down, &frame);
                let found = exposed(image, across, down, &frame).mark;
                for (index, (found, expected)) in found.iter().zip(&expected).enumerate() {
                    assert!(
                        (found - expected).abs() < 2e-4,
                        "{name}, spot {across} x {down}, step {}, pixel {index}: {found} but \
                         the definition gives {expected}",
                        frame.step
                    );
                }
            }
        }
    }
}

/// Dots are looked up in a table where they can be; the same dots given as
/// levels are worked out. The two must agree to the last bit.
#[test]
fn looking_dots_up_gives_exactly_what_working_them_out_does() {
    let mut noise = Noise(0x1234_5678_9ABC_DEF1);
    for on_in_256 in [20, 128, 230] {
        let dots = noise.bits(40, 30, on_in_256);
        let as_power: GrayImage = dots.map(|&on| if on { 255 } else { 0 });
        for (across, down) in SPOTS {
            for frame in frames().into_iter().chain([Frame {
                x0: -2.5,
                y0: -2.5,
                step: 4.3,
                width: 11,
                height: 9,
            }]) {
                let looked_up = exposed(&dots, across, down, &frame).mark;
                let worked_out = exposed(&as_power, across, down, &frame).mark;
                assert_eq!(
                    looked_up, worked_out,
                    "spot {across} x {down}, step {}",
                    frame.step
                );
            }
        }
    }
}

/// However finely the picture is cut into pixels, the marks add up to the
/// same amount: nothing is lost between pixels or counted twice.
#[test]
fn the_marks_add_up_to_the_same_at_every_scale() {
    let mut noise = Noise(0x0BAD_C0FF_EE15_600D);
    let dots = noise.bits(16, 12, 100);
    let power = noise.levels(16, 12);
    for (across, down) in SPOTS {
        for image in [&dots as &dyn Levels, &power] {
            let mut totals = Vec::new();
            // Each frame covers the grid and all the spot can reach beyond.
            for (step, width, height) in [(4.0, 6, 5), (1.0, 24, 20), (0.5, 48, 40), (0.3, 80, 67)]
            {
                let frame = Frame {
                    x0: -4.0,
                    y0: -4.0,
                    step,
                    width,
                    height,
                };
                let sum: f64 = exposed(image, across, down, &frame).mark.iter().sum();
                totals.push(sum * step * step);
            }
            for total in &totals {
                assert!(
                    (total - totals[0]).abs() < 1e-9 * totals[0].max(1.0),
                    "spot {across} x {down}: {totals:?}"
                );
            }
        }
    }
}

/// A part of the picture made on its own is the same as that part of the
/// whole.
#[test]
fn a_part_of_the_picture_is_the_same_made_alone() {
    let mut noise = Noise(0x5EED_5EED_5EED_5EED);
    let dots = noise.bits(30, 20, 128);
    for (across, down) in [(1.0, 1.0), (1.6, 1.6), (2.4, 2.4)] {
        for step in [0.4, 1.0, 2.5] {
            let whole = Frame {
                x0: -2.0,
                y0: -2.0,
                step,
                width: 30,
                height: 24,
            };
            let part = Frame {
                x0: whole.x0 + 7.0 * step,
                y0: whole.y0 + 5.0 * step,
                step,
                width: 12,
                height: 10,
            };
            let all = exposed(&dots, across, down, &whole).mark;
            let alone = exposed(&dots, across, down, &part).mark;
            for y in 0..part.height {
                for x in 0..part.width {
                    let (a, b) = (
                        all[(y + 5) * whole.width + x + 7],
                        alone[y * part.width + x],
                    );
                    assert!(
                        (a - b).abs() < 1e-11,
                        "step {step} at ({x}, {y}): {a} and {b}"
                    );
                }
            }
        }
    }
}

#[test]
fn more_dots_never_mark_less() {
    let mut noise = Noise(0xFEED_FACE_CAFE_BEEF);
    let sparse = noise.bits(20, 14, 90);
    // The same dots and more.
    let dense = BitImage::from_fn(20, 14, |x, y| {
        sparse[(x, y)] || noise.next().is_multiple_of(4)
    })
    .unwrap();
    for (across, down) in SPOTS {
        for frame in frames() {
            let less = exposed(&sparse, across, down, &frame).mark;
            let more = exposed(&dense, across, down, &frame).mark;
            for (less, more) in less.iter().zip(&more) {
                assert!(more >= less, "spot {across} x {down}: {more} < {less}");
                assert!((0.0..=1.0 + 1e-12).contains(more));
            }
        }
    }
}

/// What was asked of the laser is added up exactly as well: it is the mean
/// of the levels under each pixel.
#[test]
fn what_was_asked_is_the_mean_of_the_levels_under_each_pixel() {
    let power = GrayImage::from_fn(4, 2, |x, y| (x * 60 + y * 15) as u8).unwrap();
    let geometry = Geometry::new(1.0, Spot::new(1.0, 1.0).unwrap()).unwrap();
    let whole = |level: f64| level;
    // Two cells to a pixel across, one down.
    let frame = Frame {
        x0: 0.0,
        y0: 0.0,
        step: 1.0,
        width: 4,
        height: 2,
    };
    let exposure = expose(&power, &geometry, &frame, Some(&whole));
    for (index, asked) in exposure.asked.iter().enumerate() {
        let (x, y) = (index as u32 % 4, index as u32 / 4);
        assert!((asked - f64::from(x * 60 + y * 15) / 255.0).abs() < 1e-12);
    }
    // A pixel that covers the whole grid holds the mean of all of it, and
    // one twice that size, half of that: the rest of it is off the grid.
    for (step, share) in [(4.0, 0.5), (8.0, 0.125)] {
        let frame = Frame {
            x0: 0.0,
            y0: 0.0,
            step,
            width: 1,
            height: 1,
        };
        let exposure = expose(&power, &geometry, &frame, Some(&whole));
        let mean = (0..8)
            .map(|i| f64::from((i % 4) * 60 + (i / 4) * 15))
            .sum::<f64>()
            / 8.0
            / 255.0;
        assert!(
            (exposure.asked[0] - mean * share).abs() < 1e-12,
            "step {step}: {}",
            exposure.asked[0]
        );
    }
    // Passed through a function first, when one is given.
    let squared = |level: f64| level * level;
    let exposure = expose(&power, &geometry, &frame, Some(&squared));
    let level = 75.0f64 / 255.0;
    assert!((exposure.asked[5] - level * level).abs() < 1e-12);
    // Off the pixel lattice: a pixel half over one cell and half over the
    // next holds the mean of the two.
    let shifted = Frame {
        x0: 0.5,
        y0: 0.0,
        step: 1.0,
        width: 3,
        height: 1,
    };
    let exposure = expose(&power, &geometry, &shifted, Some(&whole));
    assert!((exposure.asked[0] - 30.0 / 255.0).abs() < 1e-12);
    assert!((exposure.asked[2] - 150.0 / 255.0).abs() < 1e-12);
}

fn blue() -> Spot {
    Spot::new(0.08, 0.08).unwrap()
}

fn material(id: &str) -> Material {
    Material::builtin()
        .into_iter()
        .find(|material| material.id.as_str() == id)
        .unwrap()
}

fn options(id: &str) -> BurnOptions<'static> {
    BurnOptions {
        spot: blue(),
        appearance: Appearance::of(&material(id)),
        tone: None,
    }
}

fn dithered(
    lines_per_cm: u32,
    width: u32,
    height: u32,
    on: impl Fn(u32, u32) -> bool,
) -> BurnRaster {
    BurnRaster::dithered(
        BitImage::from_fn(width, height, on).unwrap(),
        LineInterval::offered(lines_per_cm).unwrap(),
    )
}

/// The middle of a preview, away from the edges of the artwork.
fn middle(preview: &Preview) -> f64 {
    let (width, height) = (preview.mark.width(), preview.mark.height());
    let mut sum = 0.0;
    let mut count = 0.0;
    for y in height / 4..height * 3 / 4 {
        for x in width / 4..width * 3 / 4 {
            sum += f64::from(preview.mark[(x, y)]);
            count += 1.0;
        }
    }
    sum / count
}

#[test]
fn at_an_interval_that_matches_the_spot_tone_is_kept() {
    for share in [1u32, 2, 4, 8] {
        // One dot in every `share`, spread out.
        let raster = dithered(125, 240, 240, |x, y| (x + y * 3) % share == 0);
        let view = View::across(raster.physical_size(), 60).unwrap();
        let preview = render_burn(&raster, &options("wood"), &view).unwrap();
        let expected = 1.0 / f64::from(share);
        assert!(
            (middle(&preview) - expected).abs() < 1e-6,
            "one in {share}: {}",
            middle(&preview)
        );
    }
}

/// Brief 4.5: "dots drawn at the real spot size with overlap, so the
/// preview shows mid-tone darkening".
#[test]
fn at_a_finer_interval_the_same_share_of_dots_comes_out_darker() {
    let mut previous = 0.0;
    for (lines_per_cm, at_least) in [(125, 0.499), (160, 0.55), (200, 0.6), (300, 0.75)] {
        let raster = dithered(lines_per_cm, 240, 240, |x, y| (x + y) % 2 == 0);
        let view = View::across(raster.physical_size(), 40).unwrap();
        let mark = middle(&render_burn(&raster, &options("wood"), &view).unwrap());
        assert!(mark > at_least, "{lines_per_cm} lines per cm: {mark}");
        assert!(
            mark >= previous,
            "{lines_per_cm} lines per cm: {mark} after {previous}"
        );
        previous = mark;
    }
    // Rows alternately on and off, where the overlap is easy to state: at
    // 200 lines per cm a row is 0.05 mm and the spot 0.08, so each row that
    // is on marks 0.08 of every 0.1 mm.
    let rows = dithered(200, 200, 200, |_, y| y % 2 == 0);
    let view = View::across(rows.physical_size(), 20).unwrap();
    let mark = middle(&render_burn(&rows, &options("wood"), &view).unwrap());
    assert!((mark - 0.8).abs() < 1e-6, "{mark}");
}

#[test]
fn at_a_coarser_interval_a_solid_area_is_striped() {
    // 100 lines per cm: lines 0.1 mm apart, each 0.08 mm high.
    let solid = dithered(100, 100, 100, |_, _| true);
    let far = View::across(solid.physical_size(), 20).unwrap();
    let mark = middle(&render_burn(&solid, &options("wood"), &far).unwrap());
    assert!((mark - 0.8).abs() < 1e-6, "{mark}");
    // Close in, the stripes themselves: 100 pixels to the millimetre, so
    // each line is 8 pixels of mark and 2 of bare material.
    let close = View::new(Point::new(4.0, 4.0), 0.01, PixelSize::new(4, 30)).unwrap();
    let preview = render_burn(&solid, &options("wood"), &close).unwrap();
    let column: Vec<f32> = (0..30).map(|y| preview.mark[(1, y)]).collect();
    // Lines are centred on 4.05, 4.15, ...: marked from 4.01 to 4.09.
    let expected: Vec<f32> = (0..30)
        .map(|y| if (1..9).contains(&(y % 10)) { 1.0 } else { 0.0 })
        .collect();
    assert_eq!(column, expected);
}

/// Brief 4.5: "... and lost fine detail honestly."
#[test]
fn detail_finer_than_the_spot_is_lost_along_a_pass_and_kept_across() {
    // 200 pixels to the millimetre: sixteen to a line of the raster.
    let close = |raster: &BurnRaster, options: &BurnOptions<'_>| {
        let view = View::new(Point::new(2.0, 2.0), 0.005, PixelSize::new(64, 64)).unwrap();
        render_burn(raster, options, &view).unwrap()
    };
    let spread = |preview: &Preview| {
        let marks = preview.mark.as_slice();
        let (low, high) = marks.iter().fold((1.0f32, 0.0f32), |(low, high), &mark| {
            (low.min(mark), high.max(mark))
        });
        high - low
    };
    let columns = dithered(125, 100, 100, |x, _| x % 2 == 0);
    let rows = dithered(125, 100, 100, |_, y| y % 2 == 0);

    // A beam twice as wide as a pixel: columns one pixel wide, on and off,
    // run together into an even half tone. Nothing of them is left.
    let wide_beam = BurnOptions {
        spot: Spot::new(0.16, 0.08).unwrap(),
        ..options("wood")
    };
    let preview = close(&columns, &wide_beam);
    assert!(spread(&preview) < 1e-6, "{}", spread(&preview));
    assert!((middle(&preview) - 0.5).abs() < 1e-6);
    // Rows one pixel high are passes of their own, and stay apart.
    assert!((spread(&close(&rows, &wide_beam)) - 1.0).abs() < 1e-6);

    // The S1's own beam, as wide as a pixel: the columns are still there,
    // but no longer as on and off. Along a row the mark runs evenly from
    // nothing at the centre of a pixel that is off to full at the centre
    // of one that is on.
    let preview = close(&columns, &options("wood"));
    // The view starts at pixel 25 of the raster, which is off; its centre
    // is 8 picture pixels in, and the centre of the next, which is on, 24.
    let along: Vec<f32> = (0..64).map(|x| preview.mark[(x, 10)]).collect();
    for (x, mark) in along.iter().enumerate() {
        // The mean over a picture pixel of a straight ramp is its value at
        // the pixel's middle, and no picture pixel spans a peak or a trough.
        let middle = x as f32 + 0.5;
        let from_off_centre = [8.0f32, 40.0, 72.0]
            .into_iter()
            .map(|centre| (middle - centre).abs())
            .fold(f32::INFINITY, f32::min);
        let expected = from_off_centre / 16.0;
        assert!(
            (mark - expected).abs() < 1e-5,
            "pixel {x}: {mark} not {expected}"
        );
    }
    assert!((middle(&preview) - 0.5).abs() < 1e-6);
    // Rows stay apart with this beam too.
    assert!((spread(&close(&rows, &options("wood"))) - 1.0).abs() < 1e-6);
    // Columns two pixels wide come through whole in their middles.
    let wide = dithered(125, 100, 100, |x, _| x % 4 < 2);
    assert!((spread(&close(&wide, &options("wood"))) - 1.0).abs() < 1e-6);

    // At 250 lines per cm the same beam is two pixels wide and two high:
    // single-pixel columns are not only run together but, with every point
    // under two passes, marked through.
    let fine = dithered(250, 200, 200, |x, _| x % 2 == 0);
    let preview = close(&fine, &options("wood"));
    assert!(
        preview
            .mark
            .as_slice()
            .iter()
            .all(|&mark| (mark - 1.0).abs() < 1e-6)
    );
}

#[test]
fn light_burning_and_dark_burning_materials_are_drawn_the_right_way_round() {
    let solid = dithered(125, 50, 50, |_, _| true);
    let blank = dithered(125, 50, 50, |_, _| false);
    let view = View::across(solid.physical_size(), 10).unwrap();
    for material in Material::builtin() {
        let options = BurnOptions {
            spot: blue(),
            appearance: Appearance::of(&material),
            tone: None,
        };
        let marked = render_burn(&solid, &options, &view).unwrap();
        let bare = render_burn(&blank, &options, &view).unwrap();
        let marked = marked.image[(5, 5)];
        let bare = bare.image[(5, 5)];
        assert_eq!(bare, options.appearance.untouched, "{}", material.id);
        assert_eq!(marked, options.appearance.marked, "{}", material.id);
        let (marked, bare) = (color::luminance(marked), color::luminance(bare));
        match material.burn_result {
            BurnResult::Light => assert!(marked > bare + 0.2, "{}", material.id),
            BurnResult::Dark => assert!(marked < bare - 0.2, "{}", material.id),
        }
    }
}

#[test]
fn every_material_has_a_look_that_burns_its_way() {
    use ember_core::id::MaterialId;
    use ember_core::material::MaterialFamily;
    for material in Material::builtin() {
        assert_eq!(Appearance::of(&material).burns(), material.burn_result);
    }
    // A material of the owner's own, in every family, burning either way.
    for family in MaterialFamily::ALL {
        for burn in BurnResult::ALL {
            let own = Material::new(MaterialId::new("own").unwrap(), "Own", family, burn);
            let look = Appearance::of(&own);
            assert_eq!(look.burns(), burn, "{family} burning {burn}");
        }
    }
    // One of a family that looks like a built-in material takes its look.
    let oak = Material::new(
        MaterialId::new("oak").unwrap(),
        "Oak",
        MaterialFamily::Wood,
        BurnResult::Dark,
    );
    assert_eq!(Appearance::of(&oak), Appearance::of(&material("wood")));
    for burn in BurnResult::ALL {
        assert_eq!(Appearance::of_burn_result(burn).burns(), burn);
    }
}

#[test]
fn colours_are_mixed_in_linear_light() {
    let look = Appearance {
        untouched: [255, 255, 255],
        marked: [0, 0, 0],
    };
    assert_eq!(look.at(0.0), [255, 255, 255]);
    assert_eq!(look.at(1.0), [0, 0, 0]);
    // Half covered reflects half the light, which is code 188, not 128.
    assert_eq!(look.at(0.5), [188, 188, 188]);
    assert_eq!(look.at(-3.0), look.at(0.0));
    assert_eq!(look.at(7.0), look.at(1.0));
    assert_eq!(look.at(f64::NAN), look.at(0.0));
    let wood = Appearance::of(&material("wood"));
    assert_eq!(wood.at(0.0), wood.untouched);
    assert_eq!(wood.at(1.0), wood.marked);
    // It reads and writes as JSON, for the logbook.
    let text = serde_json::to_string(&wood).unwrap();
    assert_eq!(text, r#"{"untouched":[221,194,155],"marked":[58,37,23]}"#);
    assert_eq!(serde_json::from_str::<Appearance>(&text).unwrap(), wood);
}

#[test]
fn a_raster_that_varies_power_marks_in_proportion_until_passes_overlap() {
    let level = |lines_per_cm: u32, power: u8| {
        let raster = BurnRaster::grayscale(
            GrayImage::new(120, 120, power).unwrap(),
            LineInterval::offered(lines_per_cm).unwrap(),
        );
        let view = View::across(raster.physical_size(), 12).unwrap();
        middle(&render_burn(&raster, &options("wood"), &view).unwrap())
    };
    for power in [0u8, 51, 128, 204, 255] {
        let asked = f64::from(power) / 255.0;
        assert!((level(125, power) - asked).abs() < 1e-6, "{power}");
    }
    // At 200 lines per cm every point is under 1.6 passes on average: 0.4
    // of the surface under one and 0.6 under two.
    let asked = 51.0 / 255.0;
    assert!((level(200, 51) - 1.6 * asked).abs() < 1e-6);
    let asked: f64 = 204.0 / 255.0;
    let expected = 0.4 * asked + 0.6 * (2.0 * asked).min(1.0);
    assert!((level(200, 204) - expected).abs() < 1e-6);
    assert!((level(200, 255) - 1.0).abs() < 1e-6);
}

fn gain() -> ToneCurve {
    ToneCurve::from_points([(0.0, 0.0), (0.25, 0.4), (0.5, 0.7), (1.0, 1.0)]).unwrap()
}

/// With a tone curve from the logbook, a view of the whole job shows what
/// was measured, whatever the geometry alone would predict.
#[test]
fn a_tone_curve_is_what_the_preview_of_a_whole_job_shows() {
    let curve = gain();
    for lines_per_cm in [125, 200] {
        for (share, pattern) in [
            (
                0.25,
                (|x, y| x % 2 == 0 && y % 2 == 0) as fn(u32, u32) -> bool,
            ),
            (0.5, |x, y| (x + y) % 2 == 0),
            (1.0, |_, _| true),
            (0.0, |_, _| false),
        ] {
            let raster = dithered(lines_per_cm, 400, 400, pattern);
            let view = View::across(raster.physical_size(), 20).unwrap();
            let with = BurnOptions {
                tone: Some(&curve),
                ..options("wood")
            };
            let mark = middle(&render_burn(&raster, &with, &view).unwrap());
            assert!(
                (mark - curve.response(share)).abs() < 1e-6,
                "{lines_per_cm} lines per cm, {share}: {mark}"
            );
        }
    }
    // The identity curve says the material responds as asked, and that is
    // then what is shown, even where passes overlap.
    let identity = ToneCurve::identity();
    let raster = dithered(200, 400, 400, |x, y| (x + y) % 2 == 0);
    let view = View::across(raster.physical_size(), 20).unwrap();
    let with = BurnOptions {
        tone: Some(&identity),
        ..options("wood")
    };
    assert!((middle(&render_burn(&raster, &with, &view).unwrap()) - 0.5).abs() < 1e-6);
}

/// What the photo pipeline does with the curve, the preview undoes: asked
/// for the burn that gives a mark, it shows that mark.
#[test]
fn a_picture_corrected_with_the_curve_previews_as_the_picture() {
    let curve = gain();
    for wanted in [0.1, 0.3, 0.5, 0.7, 0.9] {
        // The pipeline asks for this share of dots; a 16 by 16 ordered
        // pattern holds it to within one dot in 256.
        let burn = curve.burn_for(wanted);
        let on = (burn * 256.0).round() as u32;
        let raster = dithered(125, 320, 320, |x, y| (x % 16) * 16 + (y * 7) % 16 < on);
        let view = View::across(raster.physical_size(), 10).unwrap();
        let with = BurnOptions {
            tone: Some(&curve),
            ..options("wood")
        };
        let mark = middle(&render_burn(&raster, &with, &view).unwrap());
        assert!(
            (mark - wanted).abs() < 0.01,
            "wanted {wanted}, shown {mark}"
        );
    }
}

#[test]
fn a_tone_curve_for_power_answers_for_each_level() {
    let curve = gain();
    let raster = BurnRaster::grayscale(
        GrayImage::from_fn(200, 200, |x, _| if x < 100 { 64 } else { 128 }).unwrap(),
        LineInterval::offered(200).unwrap(),
    );
    let view = View::across(raster.physical_size(), 20).unwrap();
    let with = BurnOptions {
        tone: Some(&curve),
        ..options("wood")
    };
    let preview = render_burn(&raster, &with, &view).unwrap();
    let left = f64::from(preview.mark[(4, 10)]);
    let right = f64::from(preview.mark[(15, 10)]);
    assert!((left - curve.response(64.0 / 255.0)).abs() < 1e-6, "{left}");
    assert!(
        (right - curve.response(128.0 / 255.0)).abs() < 1e-6,
        "{right}"
    );
}

/// Close in, a tone curve changes the weight of the dots and leaves them
/// where they are; the mean over an area is still what was measured.
#[test]
fn close_in_a_tone_curve_keeps_the_dots_and_the_measured_mean() {
    let curve = gain();
    let raster = dithered(125, 200, 200, |x, y| x % 2 == 0 && y % 2 == 0);
    // 50 pixels to the millimetre: four to a line of the raster. The view
    // starts at pixel 80 of the raster each way, which is on.
    let view = View::new(Point::new(6.4, 6.4), 0.02, PixelSize::new(160, 160)).unwrap();
    let with = BurnOptions {
        tone: Some(&curve),
        ..options("wood")
    };
    let plain = render_burn(&raster, &options("wood"), &view).unwrap();
    let held = render_burn(&raster, &with, &view).unwrap();
    assert!((plain.mean_mark() - 0.25).abs() < 0.01);
    assert!((held.mean_mark() - curve.response(0.25)).abs() < 0.01);
    // The dots are still there. Just right of a dot's centre the model
    // marks from full down to three quarters; a row below, between dots,
    // nothing.
    assert!(
        (plain.mark[(2, 2)] - 0.875).abs() < 1e-6,
        "{}",
        plain.mark[(2, 2)]
    );
    assert_eq!(plain.mark[(2, 6)], 0.0);
    let (strong, weak) = (held.mark[(2, 2)], held.mark[(2, 6)]);
    assert!(strong > weak + 0.3, "{strong} and {weak}");
    // The gain that was measured shows as mark between the dots.
    assert!(weak > 0.05, "{weak}");
    // And a part of the picture made alone is the same as that part of the
    // whole, curve and all.
    let part = View::new(Point::new(6.8, 7.0), 0.02, PixelSize::new(40, 30)).unwrap();
    let alone = render_burn(&raster, &with, &part).unwrap();
    for y in 0..30 {
        for x in 0..40 {
            let (a, b) = (alone.mark[(x, y)], held.mark[(x + 20, y + 30)]);
            assert!((a - b).abs() < 1e-5, "({x}, {y}): {a} and {b}");
        }
    }
}

#[test]
fn a_view_is_the_page_at_a_width_or_at_a_scale() {
    let page = Size::new(100.0, 62.5);
    let view = View::across(page, 400).unwrap();
    assert_eq!(view.size(), PixelSize::new(400, 250));
    assert_eq!(view.mm_per_px(), 0.25);
    assert_eq!(view.origin(), Point::ZERO);
    assert_eq!(view.size_mm(), page);
    // A height that is not a whole number of pixels is rounded up: the
    // last row reaches past the page.
    assert_eq!(
        View::across(Size::new(100.0, 62.6), 400).unwrap().size(),
        PixelSize::new(400, 251)
    );
    assert_eq!(
        View::at_scale(page, 10.0).unwrap().size(),
        PixelSize::new(1000, 625)
    );
    // A size that is a whole number of pixels but for rounding is that
    // number.
    assert_eq!(
        View::at_scale(Size::new(0.3, 0.1), 10.0).unwrap().size(),
        PixelSize::new(3, 1)
    );
    assert_eq!(
        View::across(Size::new(1.0, 0.001), 5).unwrap().size(),
        PixelSize::new(5, 1)
    );
    for (bad, field) in [
        (View::across(page, 0), "width"),
        (View::across(Size::new(0.0, 5.0), 10), "page"),
        (View::at_scale(page, 0.0), "scale"),
        (View::at_scale(page, f64::NAN), "scale"),
        (View::at_scale(Size::new(f64::INFINITY, 1.0), 1.0), "page"),
        (
            View::new(Point::ZERO, 0.0, PixelSize::new(1, 1)),
            "mm_per_px",
        ),
        (View::new(Point::ZERO, 1.0, PixelSize::new(0, 1)), "size"),
        (
            View::new(Point::new(f64::NAN, 0.0), 1.0, PixelSize::new(1, 1)),
            "origin",
        ),
        (View::at_scale(page, 1e9), "size"),
    ] {
        let error = bad.unwrap_err();
        assert_eq!(error.problems()[0].field, field, "{error}");
    }
    // A picture too large to be a preview is refused by its size.
    let error = View::across(Size::new(100.0, 100.0), 9000).unwrap_err();
    assert!(
        error.to_string().contains("more than the 64 megapixels"),
        "{error}"
    );
}

#[test]
fn a_view_past_the_artwork_shows_bare_material() {
    let solid = dithered(125, 50, 50, |_, _| true);
    // From 1 mm before the artwork to 1 mm after, each way.
    let view = View::new(Point::new(-1.0, -1.0), 0.5, PixelSize::new(12, 12)).unwrap();
    let preview = render_burn(&solid, &options("slate"), &view).unwrap();
    let slate = Appearance::of(&material("slate"));
    assert_eq!(preview.image[(0, 0)], slate.untouched);
    assert_eq!(preview.image[(11, 11)], slate.untouched);
    assert_eq!(preview.image[(5, 5)], slate.marked);
    assert_eq!(preview.mark[(0, 6)], 0.0);
    assert_eq!(preview.mark[(6, 6)], 1.0);
}

/// A warp of the kind geometry makes: rows drawn wider towards the bottom
/// of the output, about its middle.
struct Flare;

impl Flare {
    const DESIGN: Size = Size::new(40.0, 20.0);
    const OUTPUT: Size = Size::new(60.0, 20.0);

    fn stretch(y: f64) -> f64 {
        1.0 + 0.5 * (y / 20.0)
    }
}

impl Warp for Flare {
    fn design_size(&self) -> Size {
        Self::DESIGN
    }

    fn output_size(&self) -> Size {
        Self::OUTPUT
    }

    fn design_point(&self, output: Point) -> Point {
        Point::new(20.0 + (output.x - 30.0) / Self::stretch(output.y), output.y)
    }

    fn output_point(&self, design: Point) -> Point {
        Point::new(30.0 + (design.x - 20.0) * Self::stretch(design.y), design.y)
    }
}

#[test]
fn a_preview_is_redrawn_as_it_sits_on_the_object() {
    let look = Appearance::of(&material("powder-coat"));
    // The output: a bar that was drawn stretched, so that on the object it
    // is a straight bar from 10 to 30 mm of the design.
    let lines = 1250;
    let raster = dithered(125, 750, 250, |x, y| {
        let output = Point::new((f64::from(x) + 0.5) * 0.08, (f64::from(y) + 0.5) * 0.08);
        let design = Flare.design_point(output);
        (10.0..30.0).contains(&design.x)
    });
    assert_eq!(raster.size().width * 5 / 3, lines);
    let view = View::at_scale(Flare::OUTPUT, 5.0).unwrap();
    let flat = render_burn(
        &raster,
        &BurnOptions {
            appearance: look,
            ..options("powder-coat")
        },
        &view,
    )
    .unwrap();
    // In the output the bar is wider at the bottom than at the top.
    let width_at = |preview: &Preview, y: u32| {
        (0..preview.mark.width())
            .map(|x| f64::from(preview.mark[(x, y)]))
            .sum::<f64>()
            * preview.view.mm_per_px()
    };
    assert!((width_at(&flat, 2) - 20.0 * Flare::stretch(0.5)).abs() < 0.3);
    assert!((width_at(&flat, 97) - 20.0 * Flare::stretch(19.5)).abs() < 0.3);
    // On the object it is 20 mm wide all the way down, from 10 to 30 mm.
    let wrapped = on_object(&flat, &Flare, look).unwrap();
    assert_eq!(wrapped.view.size(), PixelSize::new(200, 100));
    for y in [2, 30, 60, 97] {
        assert!((width_at(&wrapped, y) - 20.0).abs() < 0.25, "row {y}");
        assert_eq!(wrapped.mark[(40, y)], 0.0, "row {y}");
        assert_eq!(wrapped.mark[(100, y)], 1.0, "row {y}");
        assert_eq!(wrapped.mark[(160, y)], 0.0, "row {y}");
        assert_eq!(wrapped.image[(100, y)], look.marked);
    }
    // A flat job is returned as it is.
    let same = on_object(&flat, &Identity::new(Flare::OUTPUT), look).unwrap();
    assert_eq!(same, flat);
}

#[test]
fn a_warp_that_points_nowhere_leaves_the_object_bare() {
    struct Nowhere;
    impl Warp for Nowhere {
        fn design_size(&self) -> Size {
            Size::new(4.0, 4.0)
        }
        fn output_size(&self) -> Size {
            Size::new(4.0, 4.0)
        }
        fn design_point(&self, _: Point) -> Point {
            Point::new(f64::NAN, f64::NAN)
        }
        fn output_point(&self, design: Point) -> Point {
            if design.x < 2.0 {
                Point::new(f64::NAN, f64::INFINITY)
            } else {
                Point::new(design.x + 100.0, design.y)
            }
        }
    }
    let solid = dithered(125, 50, 50, |_, _| true);
    let look = Appearance::of(&material("wood"));
    let view = View::at_scale(Size::new(4.0, 4.0), 5.0).unwrap();
    let flat = render_burn(&solid, &options("wood"), &view).unwrap();
    let wrapped = on_object(&flat, &Nowhere, look).unwrap();
    assert!(wrapped.mark.as_slice().iter().all(|&mark| mark == 0.0));
}

mod artwork {
    use super::*;
    use ember_core::job::Operation;
    use ember_core::vector::{Contour, Path, VectorArt, VectorLayer};

    fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Contour {
        Contour::polygon(&[
            Point::new(x, y),
            Point::new(x + width, y),
            Point::new(x + width, y + height),
            Point::new(x, y + height),
        ])
        .unwrap()
    }

    fn art_options(lines_per_cm: u32) -> ArtOptions<'static> {
        ArtOptions {
            spot: blue(),
            appearance: Appearance::of(&material("wood")),
            fill_interval: LineInterval::offered(lines_per_cm).unwrap(),
            strengths: &[],
        }
    }

    fn layer(name: &str, operation: Operation, contours: Vec<Contour>) -> VectorLayer {
        VectorLayer {
            name: name.to_owned(),
            operation,
            paths: contours.into_iter().map(Path::from).collect(),
        }
    }

    #[test]
    fn a_filled_shape_marks_its_own_area() {
        // 10 by 6 mm in the middle of a 20 by 10 mm page.
        let art = VectorArt {
            size_mm: Size::new(20.0, 10.0),
            layers: vec![layer(
                "Fill",
                Operation::FillEngrave,
                vec![rectangle(5.0, 2.0, 10.0, 6.0)],
            )],
        };
        let view = View::at_scale(art.size_mm, 10.0).unwrap();
        let preview = render_art(&art, &art_options(125), &view).unwrap();
        // 60 of the page's 200 square millimetres.
        assert!(
            (preview.mean_mark() - 0.3).abs() < 1e-3,
            "{}",
            preview.mean_mark()
        );
        assert_eq!(preview.mark[(100, 50)], 1.0);
        assert_eq!(preview.mark[(20, 50)], 0.0);
        assert_eq!(preview.mark[(100, 5)], 0.0);
        assert_eq!(preview.image[(100, 50)], art_options(125).appearance.marked);
        // At a coarser interval than the spot is high it is striped.
        let striped = render_art(&art, &art_options(100), &view).unwrap();
        assert!(
            (striped.mean_mark() - 0.3 * 0.8).abs() < 2e-3,
            "{}",
            striped.mean_mark()
        );
    }

    #[test]
    fn a_hole_stays_a_hole_and_overlapping_layers_mark_once() {
        let outer = rectangle(2.0, 2.0, 16.0, 6.0);
        let hole = rectangle(8.0, 4.0, 4.0, 2.0).reversed();
        let art = VectorArt {
            size_mm: Size::new(20.0, 10.0),
            layers: vec![
                VectorLayer {
                    name: "Ring".to_owned(),
                    operation: Operation::FillEngrave,
                    paths: vec![Path::new(vec![outer, hole])],
                },
                // A second layer lying over part of the first.
                layer(
                    "Over",
                    Operation::FillEngrave,
                    vec![rectangle(2.0, 2.0, 4.0, 6.0)],
                ),
            ],
        };
        let view = View::at_scale(art.size_mm, 10.0).unwrap();
        let preview = render_art(&art, &art_options(125), &view).unwrap();
        assert_eq!(preview.mark[(100, 50)], 0.0, "inside the hole");
        assert_eq!(preview.mark[(40, 50)], 1.0, "under both layers");
        assert_eq!(preview.mark[(150, 50)], 1.0);
        let expected = (16.0 * 6.0 - 4.0 * 2.0) / 200.0;
        assert!((preview.mean_mark() - expected).abs() < 1e-3);
    }

    #[test]
    fn a_layer_marks_as_strongly_as_it_is_given() {
        let art = VectorArt {
            size_mm: Size::new(20.0, 10.0),
            layers: vec![
                layer(
                    "Light",
                    Operation::FillEngrave,
                    vec![rectangle(1.0, 1.0, 8.0, 8.0)],
                ),
                layer(
                    "Dark",
                    Operation::FillEngrave,
                    vec![rectangle(11.0, 1.0, 8.0, 8.0)],
                ),
            ],
        };
        let view = View::at_scale(art.size_mm, 10.0).unwrap();
        let strengths = [("Light", 0.25)];
        let preview = render_art(
            &art,
            &ArtOptions {
                strengths: &strengths,
                ..art_options(125)
            },
            &view,
        )
        .unwrap();
        assert_eq!(preview.mark[(50, 50)], 0.25);
        assert_eq!(preview.mark[(150, 50)], 1.0);
        for bad in [-0.1, 1.5, f64::NAN] {
            let strengths = [("Light", bad)];
            let error = render_art(
                &art,
                &ArtOptions {
                    strengths: &strengths,
                    ..art_options(125)
                },
                &view,
            )
            .unwrap_err();
            assert!(error.to_string().contains("between 0 and 1"), "{error}");
        }
    }

    #[test]
    fn a_scored_line_is_as_wide_as_the_spot() {
        // Across the page, down it, and at a slant.
        let across = Contour::new(Point::new(2.0, 3.0)).line_to(Point::new(18.0, 3.0));
        let art = VectorArt {
            size_mm: Size::new(20.0, 10.0),
            layers: vec![layer("Score", Operation::Score, vec![across])],
        };
        let view = View::at_scale(art.size_mm, 50.0).unwrap();
        let preview = render_art(&art, &art_options(125), &view).unwrap();
        // 16 mm long and 0.08 high, with half a spot more at each end.
        let area = preview.mean_mark() * 200.0;
        assert!((area - 16.08 * 0.08).abs() < 1e-6, "{area}");
        // Its height, read down a column: 0.08 mm is four pixels.
        let column: f64 = (0..500).map(|y| f64::from(preview.mark[(500, y)])).sum();
        assert!((column - 4.0).abs() < 1e-6, "{column}");

        // With a spot that is not square, a line down the page is as wide
        // as the spot is wide and one across it as high as the spot is high.
        let down = Contour::new(Point::new(10.0, 1.0)).line_to(Point::new(10.0, 9.0));
        let art = VectorArt {
            size_mm: Size::new(20.0, 10.0),
            layers: vec![layer("Score", Operation::Score, vec![down])],
        };
        let options = ArtOptions {
            spot: Spot::new(0.08, 0.06).unwrap(),
            ..art_options(125)
        };
        let preview = render_art(&art, &options, &view).unwrap();
        let row: f64 = (0..1000).map(|x| f64::from(preview.mark[(x, 250)])).sum();
        assert!((row - 4.0).abs() < 1e-6, "{row}");
        let area = preview.mean_mark() * 200.0;
        assert!((area - 8.06 * 0.08).abs() < 1e-6, "{area}");
    }

    #[test]
    fn a_closed_scored_contour_is_followed_all_the_way_round() {
        let square = rectangle(5.0, 2.0, 6.0, 6.0);
        let art = VectorArt {
            size_mm: Size::new(20.0, 10.0),
            layers: vec![layer("Score", Operation::Score, vec![square])],
        };
        let view = View::at_scale(art.size_mm, 25.0).unwrap();
        let preview = render_art(&art, &art_options(125), &view).unwrap();
        // All four sides are marked, the fourth being the closing one.
        for (x, y) in [(8.0, 2.0), (11.0, 5.0), (8.0, 8.0), (5.0, 5.0)] {
            let pixel = ((x * 25.0) as u32, (y * 25.0) as u32);
            assert!(preview.mark[pixel] > 0.5, "side at ({x}, {y})");
        }
        assert_eq!(preview.mark[(200, 125)], 0.0, "the inside is not filled");
    }

    #[test]
    fn artwork_that_does_not_hold_together_is_refused() {
        let art = VectorArt {
            size_mm: Size::new(20.0, 10.0),
            layers: vec![layer(
                "Fill",
                Operation::FillEngrave,
                vec![rectangle(5.0, 2.0, 100.0, 6.0)],
            )],
        };
        let view = View::at_scale(art.size_mm, 10.0).unwrap();
        let error = render_art(&art, &art_options(125), &view).unwrap_err();
        assert!(
            error.to_string().contains("outside the 20 x 10 mm page"),
            "{error}"
        );
    }
}

#[test]
fn two_outputs_are_compared_over_the_same_area_at_the_same_scale() {
    // The same 20 mm square, dithered at two intervals.
    let coarse = dithered(125, 250, 250, |x, y| (x + y) % 2 == 0);
    let fine = dithered(200, 400, 400, |x, y| (x + y) % 2 == 0);
    let wood = options("wood");
    let comparison = compare(&coarse, &wood, &fine, &wood, 100).unwrap();
    assert_eq!(comparison.first.view, comparison.second.view);
    assert_eq!(comparison.first.image.size(), PixelSize::new(100, 100));
    let [first, second] = comparison.mean_marks();
    assert!((first - 0.5).abs() < 0.01, "{first}");
    assert!(second > first + 0.1, "{second} against {first}");
    assert!((comparison.mean_difference() - (second - first)).abs() < 0.01);

    let both = side_by_side(&comparison, 6, [1, 2, 3]).unwrap();
    assert_eq!(both.size(), PixelSize::new(206, 100));
    assert_eq!(both[(50, 50)], comparison.first.image[(50, 50)]);
    assert_eq!(both[(102, 50)], [1, 2, 3]);
    assert_eq!(both[(156, 50)], comparison.second.image[(50, 50)]);

    // Two of different sizes share the larger page; the smaller is bare
    // beyond its own edge.
    let small = dithered(125, 125, 125, |_, _| true);
    let comparison = compare(&coarse, &wood, &small, &wood, 100).unwrap();
    assert_eq!(comparison.second.mark[(25, 25)], 1.0);
    assert_eq!(comparison.second.mark[(75, 75)], 0.0);
    // The same thing twice is no different from itself.
    let same = compare(&coarse, &wood, &coarse, &wood, 50).unwrap();
    assert_eq!(same.mean_difference(), 0.0);
}

#[test]
fn a_blank_raster_and_a_single_pixel_are_previewed() {
    let one = BurnRaster::dithered(
        Raster::new(1, 1, true).unwrap(),
        LineInterval::offered(10).unwrap(),
    );
    let view = View::across(one.physical_size(), 1).unwrap();
    let preview = render_burn(&one, &options("wood"), &view).unwrap();
    // A single dot a millimetre wide under a beam of 0.08: a band 0.08 mm
    // high across its middle. At each end the beam is half off the dot as
    // it switches, so the last 0.04 mm is marked three quarters on average
    // and the same again falls outside the picture.
    let expected = 0.08 * (1.0 - 2.0 * 0.04 * 0.25);
    assert!(
        (preview.mean_mark() - expected).abs() < 1e-6,
        "{}",
        preview.mean_mark()
    );
    let blank = dithered(300, 30, 30, |_, _| false);
    let view = View::across(blank.physical_size(), 7).unwrap();
    assert_eq!(
        render_burn(&blank, &options("wood"), &view)
            .unwrap()
            .mean_mark(),
        0.0
    );
}
