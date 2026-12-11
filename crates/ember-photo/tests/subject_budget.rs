//! The budget for finding the subject of a 12-megapixel photo, the size a
//! phone's camera gives.
//!
//! The work does not grow with the photo: the subject is found on a
//! picture [`ember_photo::subject::CUT_PX`] pixels on its longer side and
//! its border settled on one of [`ember_photo::subject::MASK_PX`], so a
//! large photo costs only the making of those two small pictures from it.
//!
//! | What | Budget | On the development PC |
//! |---|---|---|
//! | A box given | 10 s | 0.23 s |
//! | No box: the box is guessed | 10 s | 0.18 s |
//! | A box and marks, as after each stroke of the brush | 10 s | 0.24 s |
//! | Memory, over and above the photo | 160 MB | 97 MB |
//!
//! The time limits are generous for the reason given in `budget.rs`: the
//! development PC has 32 threads and a CI runner has two slower ones, and
//! the cut itself runs on one thread whatever the computer. They are there
//! to catch the work becoming several times slower.
//!
//! This file is a test program of its own so that it can count memory. The
//! budget is marked `#[ignore]` and runs in the release build, by itself;
//! the other test is what runs otherwise, and keeps the budget from
//! rotting.

use std::time::{Duration, Instant};

use ember_core::raster::{Picture, Raster};
use ember_fixtures::alloc::Counting;
use ember_fixtures::subject::{Scene, figure};
use ember_photo::subject::{Found, Hints, MASK_PX, Mark, Region, isolate};

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// How long finding the subject may take, whatever is given.
const BUDGET: Duration = Duration::from_secs(10);

/// How much memory finding the subject may hold at once, over and above
/// the photo, whatever the photo's size: the two small pictures and the
/// graph of the larger of them.
const MEMORY_BUDGET: usize = 160 * 1024 * 1024;

fn region_of(scene: &Scene) -> Region {
    let [x, y, width, height] = scene.region;
    Region {
        x,
        y,
        width,
        height,
    }
}

/// Marks as a person would make them on `scene`: a stroke to keep down the
/// middle of the box and a stroke to remove beside it.
fn marks_on(scene: &Scene) -> Raster<Mark> {
    let region = region_of(scene);
    let (width, height) = (256u32, 192u32);
    let column = |at: f64| (at * f64::from(width)) as u32;
    let keep = column(region.x + region.width / 2.0);
    let remove = column((region.x + region.width + 0.04).min(0.99));
    Raster::from_fn(width, height, |x, y| {
        let down = f64::from(y) / f64::from(height);
        let within = down > region.y + 0.3 * region.height && down < region.y + 0.6 * region.height;
        if within && x.abs_diff(keep) < 2 {
            Mark::Keep
        } else if within && x.abs_diff(remove) < 2 {
            Mark::Remove
        } else {
            Mark::None
        }
    })
    .unwrap()
}

/// Finds the subject, and returns it with how long it took and the most
/// memory held at once.
fn run(picture: &Picture, hints: &Hints<'_>) -> (Found, Duration, usize) {
    let started = Instant::now();
    let (found, peak) = Counting::measure(|| isolate(picture, hints).unwrap());
    (found, started.elapsed(), peak)
}

/// The three ways of asking, by name.
fn cases<'a>(scene: &Scene, marks: &'a Raster<Mark>) -> [(&'static str, Hints<'a>); 3] {
    let region = Some(region_of(scene));
    [
        (
            "a box given",
            Hints {
                region,
                marks: None,
            },
        ),
        ("no box", Hints::default()),
        (
            "a box and marks",
            Hints {
                region,
                marks: Some(marks),
            },
        ),
    ]
}

/// The same on a photo of two megapixels, in every ordinary test run: it
/// keeps the budget test itself from rotting, and holds the memory rule,
/// which is the same for a photo of any size.
#[test]
fn finding_a_subject_holds_no_more_than_its_two_small_pictures_and_a_graph() {
    let scene = figure(1600, 1200, 1).unwrap();
    let picture = Picture::Rgb8(scene.picture.clone());
    let marks = marks_on(&scene);
    for (name, hints) in cases(&scene, &marks) {
        let (found, _, peak) = run(&picture, &hints);
        assert_eq!((found.mask.width(), found.mask.height()), (MASK_PX, 768));
        assert!(peak <= MEMORY_BUDGET, "{name}: peak {peak} bytes");
        // The counter is this program's allocator, so the figure is real:
        // at least the mask and the small picture it was cut from.
        assert!(peak >= 13 * 1024 * 768, "{name}: peak {peak} bytes");
    }
}

#[test]
#[ignore = "a performance budget: run in a release build, by itself"]
#[allow(clippy::print_stdout)] // a budget reports what it measured
fn perf_the_subject_of_a_12_megapixel_photo_is_found_within_its_budget() {
    let scene = figure(4000, 3000, 1).unwrap();
    let picture = Picture::Rgb8(scene.picture.clone());
    let marks = marks_on(&scene);
    for (name, hints) in cases(&scene, &marks) {
        let (found, elapsed, peak) = run(&picture, &hints);
        let score = scene.score(&found.mask);
        println!(
            "the subject of a 12-megapixel photo, {name}: {:.2} s, peak {:.0} MB, overlap {:.3}",
            elapsed.as_secs_f64(),
            peak as f64 / (1024.0 * 1024.0),
            score.overlap
        );
        assert!(
            elapsed <= BUDGET,
            "{name}: finding the subject took {:.2} s; the budget is {} s",
            elapsed.as_secs_f64(),
            BUDGET.as_secs()
        );
        assert!(peak <= MEMORY_BUDGET, "{name}: peak {peak} bytes");
        // And it is the subject that was found, where a box says where.
        if hints.region.is_some() {
            assert!(
                score.kept > 0.99 && score.spilled < 0.05,
                "{name}: {score:?}"
            );
        }
    }
}
