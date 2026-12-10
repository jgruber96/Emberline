//! The budget for turning a 45-megapixel photo into dots (brief section 7:
//! "full-resolution dither of a 45-megapixel image within a set time on the
//! CI runner").
//!
//! The case is the largest an ordinary photo gives the pipeline: a camera
//! frame of 8192 x 5464 pixels engraved one picture pixel to a laser line,
//! so that the raster is 45 megapixels too. (At 300 lines per cm that is a
//! piece 273 mm wide, which fits the bed.)
//!
//! | What | Budget | On the development PC |
//! |---|---|---|
//! | The whole pipeline, nothing adjusted | 15 s | 0.5 s |
//! | The whole pipeline, every adjustment on | 45 s | 0.8 s |
//! | The dither alone, each method | 10 s | up to 0.5 s |
//! | Memory, over and above the photo | 9.5 bytes a pixel of the raster | 8.0 |
//!
//! The time limits are generous because the development PC has 32 threads
//! and a CI runner has two slower ones, and a budget that fails by chance
//! teaches nobody anything; they are there to catch the pipeline becoming
//! several times slower, not ten per cent.
//!
//! This file is a test program of its own so that it can count memory: the
//! counting allocator counts for the whole program. The budget is marked
//! `#[ignore]` and runs in the release build, by itself; the other test is
//! what runs otherwise, and keeps the budget from rotting.

use std::time::{Duration, Instant};

use ember_core::geometry::PixelSize;
use ember_core::job::Operation;
use ember_core::material::BurnResult;
use ember_core::raster::{BurnRaster, GrayImage, LinearImage, Picture};
use ember_core::units::LineInterval;
use ember_core::warp::Identity;
use ember_fixtures::alloc::Counting;
use ember_fixtures::ramps;
use ember_photo::dither::{Dither, Method, dither};
use ember_photo::{Settings, Source, Target, Tone, process};

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// How long the whole pipeline may take with nothing adjusted.
const PLAIN_BUDGET: Duration = Duration::from_secs(15);

/// How long the whole pipeline may take with every adjustment on.
const ADJUSTED_BUDGET: Duration = Duration::from_secs(45);

/// How long the dither alone may take, for any one method.
const DITHER_BUDGET: Duration = Duration::from_secs(10);

/// How much memory the pipeline may hold at once, over and above the
/// source, in bytes for each pixel of the raster: the picture on the grid
/// and one working copy of it, four bytes each, and the raster itself at
/// one. A little is left for the rows each thread works in.
const MEMORY_BUDGET: f64 = 9.5;

/// A photograph of any size, quick to make: the fixtures' synthetic photo at
/// a small size, enlarged, with grain of its own in every pixel so that it
/// has the fine detail a camera's has.
fn photograph(width: u32, height: u32) -> Picture {
    let small = ramps::synthetic_photo(1024, 683, 45).unwrap();
    let image = GrayImage::from_fn(width, height, |x, y| {
        let base = i32::from(
            small[(
                (u64::from(x) * 1024 / u64::from(width)) as u32,
                (u64::from(y) * 683 / u64::from(height)) as u32,
            )],
        );
        let hash =
            (x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA6B)).wrapping_mul(0xC2B2_AE35);
        let grain = (hash >> 27) as i32 - 16;
        (base + grain).clamp(0, 255) as u8
    });
    Picture::Gray8(image.unwrap())
}

/// The finest interval offered: the one at which a 45-megapixel photo, one
/// pixel to a line, still fits the bed.
fn interval() -> LineInterval {
    LineInterval::offered(300).unwrap()
}

fn target(operation: Operation) -> Target {
    Target {
        interval: interval(),
        operation,
        burn_result: BurnResult::Dark,
        tone_curve: None,
    }
}

/// Every adjustment at work, at sizes that are ordinary for an engraving.
fn adjusted() -> Settings {
    Settings {
        tone: Tone {
            exposure_stops: 0.3,
            contrast: 0.4,
            local_contrast: 0.5,
            local_contrast_radius_mm: 3.0,
            sharpen: 1.0,
            sharpen_radius_mm: None,
        },
        ..Settings::default()
    }
}

/// Runs the whole pipeline on `source`, one picture pixel to a line, and
/// returns the raster with how long it took and the most memory it held at
/// once.
fn run(
    source: &Source,
    settings: &Settings,
    operation: Operation,
) -> (BurnRaster, Duration, usize) {
    let warp = Identity::new(interval().physical_size(source.size()));
    let started = Instant::now();
    let (raster, peak) =
        Counting::measure(|| process(source, settings, &warp, &target(operation)).unwrap());
    (raster, started.elapsed(), peak)
}

/// The same pipeline on a small photo, in every ordinary test run: it keeps
/// the budget test itself from rotting, and holds the memory rule at a size
/// where it costs nothing to check.
#[test]
fn the_pipeline_holds_the_picture_twice_and_the_raster_and_no_more() {
    let (width, height) = (1600u32, 1067u32);
    let source = Source::new(&photograph(width, height));
    let pixels = f64::from(width) * f64::from(height);
    for (settings, operation) in [
        (Settings::default(), Operation::DitherEngrave),
        (adjusted(), Operation::DitherEngrave),
        (adjusted(), Operation::GrayscaleEngrave),
    ] {
        let (raster, _, peak) = run(&source, &settings, operation);
        assert_eq!(raster.size(), PixelSize::new(width, height));
        // The counter is this program's allocator, so the figure is real:
        // at least the raster and the picture it was made from.
        assert!(peak as f64 >= 5.0 * pixels, "peak {peak} bytes");
        assert!(
            peak as f64 <= MEMORY_BUDGET * pixels,
            "peak {peak} bytes is {:.2} bytes a pixel",
            peak as f64 / pixels
        );
    }
}

#[test]
#[ignore = "a performance budget: run in a release build, by itself"]
#[allow(clippy::print_stdout)] // a budget reports what it measured
fn perf_a_45_megapixel_photo_is_dithered_within_its_budget() {
    let (width, height) = (8192u32, 5464u32);
    let source = Source::new(&photograph(width, height));
    let pixels = f64::from(width) * f64::from(height);
    let megabytes = |bytes: usize| bytes as f64 / (1024.0 * 1024.0);

    // The whole pipeline: nothing adjusted, then everything.
    for (name, settings, budget) in [
        ("nothing adjusted", Settings::default(), PLAIN_BUDGET),
        ("every adjustment on", adjusted(), ADJUSTED_BUDGET),
    ] {
        let (raster, elapsed, peak) = run(&source, &settings, Operation::DitherEngrave);
        assert_eq!(raster.size(), PixelSize::new(width, height));
        println!(
            "45-megapixel photo to dots, {name}: {:.2} s, peak {:.0} MB ({:.2} bytes a pixel)",
            elapsed.as_secs_f64(),
            megabytes(peak),
            peak as f64 / pixels
        );
        assert!(
            elapsed <= budget,
            "{name}: the pipeline took {:.2} s; the budget is {} s",
            elapsed.as_secs_f64(),
            budget.as_secs()
        );
        assert!(
            peak as f64 <= MEMORY_BUDGET * pixels,
            "{name}: the pipeline held {:.0} MB at once, {:.2} bytes a pixel; the budget is \
             {MEMORY_BUDGET}",
            megabytes(peak),
            peak as f64 / pixels
        );
    }

    // The dither alone, method by method, on the burn the photo asks for.
    let burn: LinearImage = match &photograph(width, height) {
        Picture::Gray8(image) => image.map(|&value| 1.0 - f32::from(value) / 255.0),
        _ => unreachable!("the photograph is grey"),
    };
    for method in Method::ALL {
        let started = Instant::now();
        let dots = dither(&burn, interval().mm(), &Dither::new(method)).unwrap();
        let elapsed = started.elapsed();
        assert_eq!(dots.size(), PixelSize::new(width, height));
        println!(
            "45 megapixels dithered by {method}: {:.2} s",
            elapsed.as_secs_f64()
        );
        assert!(
            elapsed <= DITHER_BUDGET,
            "{method}: the dither took {:.2} s; the budget is {} s",
            elapsed.as_secs_f64(),
            DITHER_BUDGET.as_secs()
        );
    }
}
