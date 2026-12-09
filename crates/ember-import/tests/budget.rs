//! The budget for opening a 45-megapixel photo (brief sections 3 and 7).
//!
//! The case is the heaviest an ordinary photo gives the reader: a colour
//! JPEG of 8192 x 5464 pixels that was taken with the camera on its side, so
//! that it has to be turned as well as decoded.
//!
//! **Time: 4 seconds. Memory: 2.1 times the opened picture.** The opened
//! picture is 134 MB (three bytes a pixel), so the limit is 282 MB over and
//! above the file's own bytes. The two copies are the decoder's output and
//! the upright picture made from it; there is no third.
//!
//! On the development PC the load takes about a third of a second and holds
//! exactly the two copies, 256 MB. The limit is
//! generous because CI runners are several times slower and uneven, and a
//! budget that fails by chance teaches nobody anything; it is there to catch
//! the load becoming several times slower, not ten per cent.
//!
//! This file is a test program of its own so that it can count memory: the
//! counting allocator counts for the whole program, and only one test here
//! runs at a time (the budget is marked `#[ignore]` and runs in the release
//! build, by itself; the other test is what runs otherwise).

use std::time::{Duration, Instant};

use ember_core::geometry::PixelSize;
use ember_core::raster::{Picture, RgbImage};
use ember_fixtures::alloc::Counting;
use ember_fixtures::jpeg::{self, Options};
use ember_fixtures::png_io::Pixels;
use ember_fixtures::ramps;
use ember_import::{Orientation, decode};

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// How long the 45-megapixel photo may take to open.
const TIME_BUDGET: Duration = Duration::from_secs(4);

/// How much memory opening a turned colour photo may take, as a multiple of
/// the opened picture's own size.
const MEMORY_BUDGET: f64 = 2.1;

/// A colour photograph of any size, quick to make: the fixtures' synthetic
/// photo at a small size, enlarged, with grain of its own in every pixel so
/// that the file has the fine detail a camera's has, and a cast that drifts
/// across it so that it has colour.
fn photograph(width: u32, height: u32) -> RgbImage {
    let small = ramps::synthetic_photo(1024, 683, 45).unwrap();
    RgbImage::from_fn(width, height, |x, y| {
        let base = i32::from(
            small[(
                (u64::from(x) * 1024 / u64::from(width)) as u32,
                (u64::from(y) * 683 / u64::from(height)) as u32,
            )],
        );
        // A cheap hash of the position: grain from -16 to 15, about what a
        // camera's sensor adds, which is what makes a photo's file large.
        let hash =
            (x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA6B)).wrapping_mul(0xC2B2_AE35);
        let grain = (hash >> 27) as i32 - 16;
        let warm = (x / (width / 32).max(1)) as i32;
        let cool = (y / (height / 32).max(1)) as i32;
        [
            (base + grain + warm - 16).clamp(0, 255) as u8,
            (base + grain).clamp(0, 255) as u8,
            (base + grain + cool - 16).clamp(0, 255) as u8,
        ]
    })
    .unwrap()
}

/// A JPEG of that photograph as a phone held upright writes it: stored on
/// its side, with the tag that says to turn it a quarter turn clockwise.
fn file_from_a_phone(width: u32, height: u32) -> Vec<u8> {
    let options = Options {
        quality: 95,
        exif: Some(jpeg::exif_with_orientation(6)),
        ..Options::default()
    };
    jpeg::encode(&Pixels::Rgb(photograph(width, height)), &options).unwrap()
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

/// The same measurement on a small photo, in every ordinary test run: it
/// keeps the budget test itself from rotting, and holds the memory rule at
/// a size where it costs nothing to check.
#[test]
fn opening_a_turned_photo_takes_two_copies_of_it_and_no_more() {
    let (width, height) = (1600u32, 1067u32);
    let file = file_from_a_phone(width, height);
    let (size, _, peak) = open(&file);
    assert_eq!(size, PixelSize::new(height, width));
    let opened = (width * height * 3) as f64;
    // The counter is this program's allocator, so the figure is real: at
    // least the two copies, and within the budget.
    assert!(peak as f64 >= 2.0 * opened, "peak {peak} bytes");
    assert!(
        peak as f64 <= MEMORY_BUDGET * opened,
        "peak {peak} bytes is {:.2} times the picture",
        peak as f64 / opened
    );
}

#[test]
#[ignore = "a performance budget: run in a release build, by itself"]
#[allow(clippy::print_stdout)] // a budget reports what it measured
fn perf_a_45_megapixel_jpeg_opens_within_its_budget() {
    let (width, height) = (8192u32, 5464u32);
    let file = file_from_a_phone(width, height);
    let megabytes = |bytes: f64| bytes / (1024.0 * 1024.0);
    // A camera's 45-megapixel JPEG is 15 to 25 MB. A test file much smaller
    // than that would have less to decode and flatter the result.
    assert!(
        megabytes(file.len() as f64) >= 15.0,
        "the test photo is only {:.1} MB",
        megabytes(file.len() as f64)
    );
    let (size, elapsed, peak) = open(&file);
    assert_eq!(size, PixelSize::new(height, width));

    let opened = f64::from(width) * f64::from(height) * 3.0;
    println!(
        "45-megapixel JPEG ({:.1} MB): opened in {:.2} s, peak {:.0} MB ({:.2} times the picture)",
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
