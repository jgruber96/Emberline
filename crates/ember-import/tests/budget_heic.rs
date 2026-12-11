//! The budget for opening an iPhone's photo: 12 megapixels, 4032 x 3024,
//! as a HEIC in tiles of 512 x 512, stored on its side with the turn that
//! stands it up.
//!
//! **Time: 2 seconds. Memory: 2.5 times the opened picture.** The opened
//! picture is 37 MB (three bytes a pixel). There are two copies at most:
//! first the decoder's luma and chroma planes (two bytes a sample) and the
//! picture it makes from them, then that picture and the upright one the
//! reader makes from it. On the development PC it opens in a fifth of a
//! second, holding 2.03 times the picture at most.
//!
//! The file is the fixtures' own, whose pictures are stored uncompressed
//! (PCM), so the time is that of everything but the HEVC decoding itself,
//! which for a camera's file is most of it. A camera's file could not be
//! made here, nor kept in the repository; what this catches is the rest of
//! the reader becoming slow or greedy.
//!
//! This file is a test program of its own so that it can count memory, as
//! `budget.rs` is.

use std::time::{Duration, Instant};

use ember_core::geometry::PixelSize;
use ember_core::raster::{Picture, RgbImage};
use ember_fixtures::alloc::Counting;
use ember_fixtures::heic::{self, Options};
use ember_fixtures::png_io::Pixels;
use ember_fixtures::ramps;
use ember_import::{Orientation, decode};

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// How long the 12-megapixel photo may take to open.
const TIME_BUDGET: Duration = Duration::from_secs(2);

/// How much memory opening it may take, as a multiple of the opened
/// picture's own size.
const MEMORY_BUDGET: f64 = 2.5;

/// A colour photograph, quick to make: the fixtures' synthetic photo at a
/// small size, enlarged, with a cast across it.
fn photograph(width: u32, height: u32) -> RgbImage {
    let small = ramps::synthetic_photo(512, 384, 12).unwrap();
    RgbImage::from_fn(width, height, |x, y| {
        let base = i32::from(
            small[(
                (u64::from(x) * 512 / u64::from(width)) as u32,
                (u64::from(y) * 384 / u64::from(height)) as u32,
            )],
        );
        let warm = (x * 32 / width) as i32;
        [
            (base + warm - 16).clamp(0, 255) as u8,
            base.clamp(0, 255) as u8,
            (base - warm + 16).clamp(0, 255) as u8,
        ]
    })
    .unwrap()
}

/// A HEIC of that photograph as an iPhone held upright writes it, in the
/// iPhone's own tiles.
fn file_from_an_iphone(width: u32, height: u32) -> Vec<u8> {
    let options = Options {
        tile_size: Some(512),
        ..Options::iphone()
    };
    heic::encode(&Pixels::Rgb(photograph(width, height)), &options).unwrap()
}

/// Opens `file`, and returns the picture's size with how long it took and
/// the most memory it held at once.
fn open(file: &[u8]) -> (PixelSize, Duration, usize) {
    let started = Instant::now();
    let (image, peak) = Counting::measure(|| decode(file).unwrap());
    let elapsed = started.elapsed();
    assert_eq!(image.info.orientation, Orientation::QuarterTurnRight);
    assert!(matches!(image.picture, Picture::Rgb8(_)));
    (image.picture.size(), elapsed, peak)
}

/// The same measurement on a small photo, in every ordinary test run.
#[test]
fn opening_an_iphone_photo_stays_within_its_memory_budget() {
    // Upright, 512 x 1024: stored 1024 x 512, in two tiles.
    let (width, height) = (512u32, 1024u32);
    let file = file_from_an_iphone(width, height);
    let (size, _, peak) = open(&file);
    assert_eq!(size, PixelSize::new(width, height));
    let opened = f64::from(width) * f64::from(height) * 3.0;
    assert!(
        peak as f64 <= MEMORY_BUDGET * opened,
        "peak {peak} bytes is {:.2} times the picture",
        peak as f64 / opened
    );
}

#[test]
#[ignore = "a performance budget: run in a release build, by itself"]
#[allow(clippy::print_stdout)] // a budget reports what it measured
fn perf_a_12_megapixel_iphone_heic_opens_within_its_budget() {
    let (width, height) = (3024u32, 4032u32);
    let file = file_from_an_iphone(width, height);
    let megabytes = |bytes: f64| bytes / (1024.0 * 1024.0);
    let (size, elapsed, peak) = open(&file);
    assert_eq!(size, PixelSize::new(width, height));

    let opened = f64::from(width) * f64::from(height) * 3.0;
    println!(
        "12-megapixel HEIC ({:.1} MB): opened in {:.2} s, peak {:.0} MB ({:.2} times the picture)",
        megabytes(file.len() as f64),
        elapsed.as_secs_f64(),
        megabytes(peak as f64),
        peak as f64 / opened
    );
    assert!(
        elapsed <= TIME_BUDGET,
        "opening took {:.2} s; the budget is {} s",
        elapsed.as_secs_f64(),
        TIME_BUDGET.as_secs()
    );
    assert!(
        peak as f64 <= MEMORY_BUDGET * opened,
        "opening held {:.0} MB at once, {:.2} times the picture; the budget is {MEMORY_BUDGET} \
         times",
        megabytes(peak as f64),
        peak as f64 / opened
    );
}
