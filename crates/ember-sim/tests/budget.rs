//! The preview's performance budget (brief section 7).
//!
//! Brief section 6: "A 45-megapixel photo must stay interactive: preview at
//! screen resolution, full resolution only on export." A raster for the
//! laser of that size is previewed at the size of a screen within the
//! budget below, in the release build. The test is ignored in an ordinary
//! run; CI runs it with `cargo test --release ... -- --ignored`.

use std::time::{Duration, Instant};

use ember_core::geometry::PixelSize;
use ember_core::material::Material;
use ember_core::raster::{BitImage, BurnRaster, GrayImage};
use ember_core::units::LineInterval;
use ember_sim::preview::{self, Appearance, BurnOptions, Spot, View};

/// A 45-megapixel camera frame, as in the reader's budget.
const SIZE: PixelSize = PixelSize::new(8192, 5464);

/// The width of the preview: a large screen.
const SCREEN: u32 = 1920;

/// Dots with no pattern to them, a given share of them on.
fn dots(share_in_256: u64) -> BitImage {
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    BitImage::from_fn(SIZE.width, SIZE.height, |_, _| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % 256 < share_in_256
    })
    .unwrap()
}

fn timed(what: &str, budget: Duration, work: impl FnOnce() -> f64) -> f64 {
    let started = Instant::now();
    let result = work();
    let took = started.elapsed();
    assert!(
        took <= budget,
        "{what} took {took:?}, over its budget of {budget:?}"
    );
    result
}

/// The budgets are several times what the development PC needs, because a
/// CI runner is slower and uneven, and a budget that fails by chance
/// teaches nothing. Measured there, in the release build: 0.4 s for dots
/// at the matched interval, 1.7 s at the finest, 2.2 s for power at the
/// finest.
#[test]
#[ignore = "a performance budget; run in the release build"]
fn perf_a_45_megapixel_raster_previews_at_screen_size_within_its_budget() {
    let wood = &Material::builtin()[1];
    let options = BurnOptions {
        spot: Spot::new(0.08, 0.08).unwrap(),
        appearance: Appearance::of(wood),
        tone: None,
    };
    let image = dots(100);

    // At the interval that matches the spot, where a job usually is.
    let matched = BurnRaster::dithered(image.clone(), LineInterval::offered(125).unwrap());
    let view = View::across(matched.physical_size(), SCREEN).unwrap();
    let mark = timed("dots at 125 lines per cm", Duration::from_secs(4), || {
        preview::render_burn(&matched, &options, &view)
            .unwrap()
            .mean_mark()
    });
    assert!((mark - 100.0 / 256.0).abs() < 0.01, "{mark}");

    // At the finest interval offered, where the spot reaches furthest.
    let finest = BurnRaster::dithered(image, LineInterval::offered(300).unwrap());
    let view = View::across(finest.physical_size(), SCREEN).unwrap();
    let mark = timed("dots at 300 lines per cm", Duration::from_secs(15), || {
        preview::render_burn(&finest, &options, &view)
            .unwrap()
            .mean_mark()
    });
    assert!(mark > 0.7, "{mark}");

    // Power by pixel, which cannot be looked up and is worked out.
    let power = BurnRaster::grayscale(
        GrayImage::from_fn(SIZE.width, SIZE.height, |x, y| (x ^ y) as u8).unwrap(),
        LineInterval::offered(300).unwrap(),
    );
    let mark = timed("power at 300 lines per cm", Duration::from_secs(20), || {
        preview::render_burn(&power, &options, &view)
            .unwrap()
            .mean_mark()
    });
    assert!(mark > 0.5, "{mark}");
}
