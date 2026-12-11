//! The budget for finding a calibration card in a photo from a phone
//! (brief section 7, "performance budgets").
//!
//! The case is a card 66 by 50 mm, marked at its corners, burned on a
//! piece of material and photographed slanted on a busy desk at 4032 by
//! 3024 pixels, 12 megapixels, as a phone takes it; and the same on a
//! cloth covered in dark squares like its corner squares, which is the
//! hardest desk for the search.
//!
//! | What | Budget | On the development PC |
//! |---|---|---|
//! | Finding the card and measuring its sides | 3 s | 0.05 s |
//! | The same on a cloth of dark squares in the card's own proportions | 3 s | 0.19 s |
//!
//! The limit is generous, as the other budgets are: it is there to catch
//! the search becoming many times slower, as it would if every square on a
//! busy desk were tried against every other without the checks that turn
//! most of them away. The finder's own tests (`src/marks.rs`) are the same
//! thing smaller, run always.

use std::time::{Duration, Instant};

use ember_core::geometry::Size;
use ember_core::raster::Picture;
use ember_core::vector::Point;
use ember_fixtures::paper::{Homography, Lighting, Shot, busy_desk, photograph_over};
use ember_fixtures::render::Plane;
use ember_trace::marks::{MarkedCard, Place, find_card};
use ember_trace::source::{Ink, Source};

/// How long finding the card may take.
const BUDGET: Duration = Duration::from_secs(3);

const PX_PER_MM: f64 = 10.0;
const MARGIN_MM: f64 = 15.0;

/// A card with corner squares, solid bars and bare places between patches.
fn card() -> MarkedCard {
    let place = |x: f64, y: f64, width: f64, height: f64| Place {
        x,
        y,
        width,
        height,
    };
    let mut solid_mm = Vec::new();
    let mut bare_mm = Vec::new();
    for top in [8.0, 27.0] {
        solid_mm.push(place(6.0, top, 54.0, 2.0));
        solid_mm.push(place(6.0, top + 10.0, 54.0, 2.0));
        for column in 0..7 {
            bare_mm.push(place(6.0 + 8.0 * f64::from(column), top + 3.0, 2.0, 6.0));
        }
    }
    MarkedCard {
        size_mm: Size::new(66.0, 50.0),
        first_corner_mm: 4.0,
        corner_mm: 2.5,
        solid_mm,
        bare_mm,
    }
}

/// The card burned on a piece of material, as coverage.
fn material(card: &MarkedCard) -> Plane {
    let size = |mm: f64| ((mm + 2.0 * MARGIN_MM) * PX_PER_MM) as u32;
    let squares = [
        (0.0, 0.0, card.first_corner_mm),
        (66.0 - card.corner_mm, 0.0, card.corner_mm),
        (66.0 - card.corner_mm, 50.0 - card.corner_mm, card.corner_mm),
        (0.0, 50.0 - card.corner_mm, card.corner_mm),
    ];
    Plane::from_fn(size(66.0), size(50.0), |x, y| {
        let (mx, my) = (
            (f64::from(x) + 0.5) / PX_PER_MM - MARGIN_MM,
            (f64::from(y) + 0.5) / PX_PER_MM - MARGIN_MM,
        );
        let in_square = squares.iter().any(|&(left, top, side)| {
            mx >= left && mx < left + side && my >= top && my < top + side
        });
        let in_solid = card.solid_mm.iter().any(|place| {
            mx >= place.x
                && mx < place.x + place.width
                && my >= place.y
                && my < place.y + place.height
        });
        if in_square || in_solid { 1.0 } else { 0.0 }
    })
    .unwrap()
}

/// Photographs the card slanted on `desk` at 4032 by 3024 pixels, finds
/// it, holds the corners found to the truth, and gives how long it took.
fn found_on(desk: &Plane) -> Duration {
    let card = card();
    let material = material(&card);
    let corners = [
        Point::new(1100.0, 800.0),
        Point::new(3000.0, 700.0),
        Point::new(3150.0, 2300.0),
        Point::new(950.0, 2400.0),
    ];
    let shot = Shot {
        width: 4032,
        height: 3024,
        paper: 0.7,
        ink: 0.1,
        desk: 0.3,
        lighting: Lighting {
            near: 1.0,
            far: 0.6,
            direction: Point::new(1.0, 0.2),
            vignette: 0.2,
        },
        blur_passes: 1,
        noise: 0.01,
        corners: Some(corners),
        seed: 21,
    };
    let photo = photograph_over(&material, &shot, desk).unwrap();
    let source = Source::new(&Picture::Gray8(photo), Ink::Dark);

    let started = Instant::now();
    let found = find_card(&source, &card).expect("the card is found");
    let took = started.elapsed();

    let to_photo = Homography::rectangle_to_quad(
        f64::from(material.width()),
        f64::from(material.height()),
        corners,
    )
    .unwrap();
    let truth = [(0.0, 0.0), (66.0, 0.0), (66.0, 50.0), (0.0, 50.0)].map(|(x, y)| {
        to_photo.apply(Point::new(
            (x + MARGIN_MM) * PX_PER_MM,
            (y + MARGIN_MM) * PX_PER_MM,
        ))
    });
    assert!(found.measured);
    for (corner, truth) in found.corners.iter().zip(truth) {
        assert!(corner.distance(truth) < 1.5, "{corner:?} against {truth:?}");
    }
    took
}

fn within_budget(what: &str, took: Duration) {
    assert!(
        took <= BUDGET,
        "{what} took {:.2} s; the budget is {} s",
        took.as_secs_f64(),
        BUDGET.as_secs()
    );
}

#[test]
#[ignore = "a performance budget: run in a release build"]
#[allow(clippy::print_stdout)] // a budget reports what it measured
fn perf_a_card_in_a_phone_photo_is_found_within_its_budget() {
    let took = found_on(&busy_desk(4032, 3024, 21).unwrap());
    println!(
        "12-megapixel photo: card found in {:.2} s",
        took.as_secs_f64()
    );
    within_budget("finding the card", took);
}

#[test]
#[ignore = "a performance budget: run in a release build"]
#[allow(clippy::print_stdout)] // a budget reports what it measured
fn perf_a_card_on_a_cloth_of_squares_like_its_own_is_found_within_its_budget() {
    // Dark squares 60 pixels apart, every other one 30 pixels and the rest
    // 19, the card's own proportion: hundreds of likely corners.
    let cloth = Plane::from_fn(4032, 3024, |x, y| {
        let side = if (x / 60 + y / 60) % 2 == 0 { 30 } else { 19 };
        if x % 60 < side && y % 60 < side {
            0.03
        } else {
            0.6
        }
    })
    .unwrap();
    let took = found_on(&cloth);
    println!(
        "12-megapixel photo on a cloth of squares: card found in {:.2} s",
        took.as_secs_f64()
    );
    within_budget("finding the card on a cloth of squares", took);
}
