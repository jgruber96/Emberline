//! Subject isolation held to scenes whose subject is known exactly
//! (`ember_fixtures::subject`): a figure in front of crowded shelves, a
//! portrait with strands of hair, and a dog on a carpet of nearly its own
//! colour. Each mask is scored against the truth.
//!
//! The scores a test asks for are a little under what the code reaches
//! today, so that a change for the worse fails; where it reaches less than
//! one would wish, the test says so.

use ember_core::raster::{GrayImage, Picture, Raster};
use ember_fixtures::subject::{Scene, Score, figure, pale_dog, portrait};

use super::area::Pieces;
use super::*;

fn region_of(scene: &Scene) -> Region {
    let [x, y, width, height] = scene.region;
    Region {
        x,
        y,
        width,
        height,
    }
}

fn picture_of(scene: &Scene) -> Picture {
    Picture::Rgb8(scene.picture.clone())
}

fn boxed(scene: &Scene) -> Found {
    let hints = Hints {
        region: Some(region_of(scene)),
        marks: None,
    };
    isolate(&picture_of(scene), &hints).unwrap()
}

fn unaided(scene: &Scene) -> Found {
    isolate(&picture_of(scene), &Hints::default()).unwrap()
}

/// Whether the place `at` along a row (`step` 1) or a column through
/// `(cx, cy)` is `inside`.
fn inside_at(
    inside: &impl Fn(usize, usize) -> bool,
    step: usize,
    at: usize,
    cx: usize,
    cy: usize,
) -> bool {
    if step == 1 {
        inside(at, cy)
    } else {
        inside(cx, at)
    }
}

/// One stroke of the brush as a person would make it on seeing `found`:
/// through the largest patch that is wrong, well inside it, to keep it if
/// it was left out and to remove it if it was let in. `false` if nothing is
/// wrong enough to brush.
fn brush(scene: &Scene, found: &GrayImage, marks: &mut Raster<Mark>) -> bool {
    let (width, height) = (found.width() as usize, found.height() as usize);
    let truth = scene.truth();
    let said: Vec<bool> = found.as_slice().iter().map(|&v| v >= 128).collect();
    let is: Vec<bool> = truth.as_slice().iter().map(|&v| v >= 128).collect();
    let mut best: Option<(usize, Vec<bool>, Mark)> = None;
    for (mark, wrong) in [
        (
            Mark::Remove,
            said.iter()
                .zip(&is)
                .map(|(&s, &i)| s && !i)
                .collect::<Vec<bool>>(),
        ),
        (
            Mark::Keep,
            said.iter().zip(&is).map(|(&s, &i)| !s && i).collect(),
        ),
    ] {
        let pieces = Pieces::of(&wrong, width);
        let largest = pieces.largest();
        if largest > best.as_ref().map_or(60, |b| b.0) {
            let number = pieces
                .sizes
                .iter()
                .position(|&size| size == largest)
                .unwrap() as u32;
            let patch = pieces.piece.iter().map(|&piece| piece == number).collect();
            best = Some((largest, patch, mark));
        }
    }
    let Some((_, mut patch, mark)) = best else {
        return false;
    };
    // How deep each pixel lies in the patch: how often the patch's rim can
    // be taken off before the pixel goes with it.
    let mut depth = vec![0u32; patch.len()];
    let mut deepest = 0;
    loop {
        let thinner: Vec<bool> = (0..patch.len())
            .map(|i| {
                let (x, y) = (i % width, i / width);
                patch[i]
                    && x > 0
                    && y > 0
                    && x + 1 < width
                    && y + 1 < height
                    && patch[i - 1]
                    && patch[i + 1]
                    && patch[i - width]
                    && patch[i + width]
            })
            .collect();
        if !thinner.iter().any(|&is| is) {
            break;
        }
        deepest += 1;
        for (depth, _) in depth.iter_mut().zip(&thinner).filter(|(_, is)| **is) {
            *depth = deepest;
        }
        patch = thinner;
    }
    // One stroke through the deepest place, along the patch or down it,
    // whichever is longer, staying well inside, with a brush a third as
    // wide as the patch is deep.
    let middle = depth.iter().position(|&d| d == deepest).unwrap();
    let (cx, cy) = (middle % width, middle / width);
    let inside = |x: usize, y: usize| 2 * depth[y * width + x] >= deepest.max(1);
    let run = |step: usize, most: usize, at: usize| {
        let (mut from, mut to) = (at, at);
        while from > 0 && inside_at(&inside, step, from - 1, cx, cy) {
            from -= 1;
        }
        while to + 1 < most && inside_at(&inside, step, to + 1, cx, cy) {
            to += 1;
        }
        (from, to)
    };
    let across = run(1, width, cx);
    let down = run(width, height, cy);
    let radius = i64::from(deepest / 3).max(1);
    let stroke: Vec<(usize, usize)> = if across.1 - across.0 >= down.1 - down.0 {
        (across.0..=across.1).map(|x| (x, cy)).collect()
    } else {
        (down.0..=down.1).map(|y| (cx, y)).collect()
    };
    for (cx, cy) in stroke {
        let (cx, cy) = (cx as i64, cy as i64);
        for y in (cy - radius).max(0)..(cy + radius + 1).min(height as i64) {
            for x in (cx - radius).max(0)..(cx + radius + 1).min(width as i64) {
                if (x - cx) * (x - cx) + (y - cy) * (y - cy) <= radius * radius {
                    marks[(x as u32, y as u32)] = mark;
                }
            }
        }
    }
    true
}

/// The subject found in a box, and then corrected with up to `strokes`
/// strokes of the brush: the score with the box alone, and after each
/// stroke.
fn corrected(scene: &Scene, strokes: usize) -> Vec<Score> {
    let picture = picture_of(scene);
    let mut found = boxed(scene);
    let mut scores = vec![scene.score(&found.mask)];
    let mut marks = Raster::new(found.mask.width(), found.mask.height(), Mark::None).unwrap();
    while scores.len() <= strokes && brush(scene, &found.mask, &mut marks) {
        let hints = Hints {
            region: Some(region_of(scene)),
            marks: Some(&marks),
        };
        found = isolate(&picture, &hints).unwrap();
        scores.push(scene.score(&found.mask));
    }
    scores
}

#[test]
fn a_figure_is_cut_from_a_busy_background_inside_a_box() {
    // Everything of the figure is kept. Something beside it of nearly its
    // own colour may be let in with it, which is what the brush is for:
    // see the next test.
    for (width, height, seed) in [(1024, 768, 1), (768, 1024, 1), (1024, 768, 3)] {
        let scene = figure(width, height, seed).unwrap();
        let found = boxed(&scene);
        let score = scene.score(&found.mask);
        assert!(
            score.kept > 0.99,
            "{width} x {height}, seed {seed}: {score:?}"
        );
        assert!(
            score.spilled < 0.045,
            "{width} x {height}, seed {seed}: {score:?}"
        );
        assert!(
            score.overlap > 0.78,
            "{width} x {height}, seed {seed}: {score:?}"
        );
        assert!(!found.guessed && !found.is_empty());
        let truth = scene.truth();
        let share = truth.as_slice().iter().map(|&v| f64::from(v)).sum::<f64>()
            / (255.0 * truth.as_slice().len() as f64);
        assert!(
            (found.share - share).abs() < 0.05,
            "{} of {share}",
            found.share
        );
    }
}

#[test]
fn strokes_of_the_brush_put_right_what_the_box_left_wrong() {
    // Shelves full of things, some the colour of the figure's clothes. The
    // first of these is the best of the scenes, right after one stroke, and
    // the second the worst, which takes six; each stroke leaves the mask
    // better than it was.
    for (width, height, seed, strokes) in [(768, 1024, 1, 1), (1024, 768, 2, 6)] {
        let scene = figure(width, height, seed).unwrap();
        let scores = corrected(&scene, strokes);
        let last = scores.last().unwrap();
        assert!(
            last.overlap > 0.975 && last.kept > 0.99 && last.spilled < 0.004,
            "{width} x {height}, seed {seed}: {scores:?}"
        );
        for pair in scores.windows(2) {
            assert!(pair[0].overlap < pair[1].overlap, "{scores:?}");
        }
    }
}

#[test]
fn strands_of_hair_are_kept_and_the_gaps_between_them_are_not() {
    for (width, height, seed) in [(1024, 768, 1), (768, 1024, 2)] {
        let scene = portrait(width, height, seed).unwrap();
        let score = scene.score(&boxed(&scene).mask);
        assert!(score.overlap > 0.97, "{width} x {height}: {score:?}");
        assert!(score.strands_kept > 0.97, "{width} x {height}: {score:?}");
        assert!(score.kept > 0.995, "{width} x {height}: {score:?}");
        // What is let in is a little of the background between strands
        // that lie close together.
        assert!(score.spilled < 0.015, "{width} x {height}: {score:?}");
        assert!(score.error < 0.01, "{width} x {height}: {score:?}");
    }
}

#[test]
fn a_subject_nearly_the_colour_of_its_background_is_found_in_a_box() {
    for (width, height, seed) in [(1024, 768, 1), (768, 1024, 2)] {
        let scene = pale_dog(width, height, seed).unwrap();
        let score = scene.score(&boxed(&scene).mask);
        assert!(score.overlap > 0.93, "{width} x {height}: {score:?}");
        assert!(score.kept > 0.92, "{width} x {height}: {score:?}");
        assert!(score.spilled < 0.01, "{width} x {height}: {score:?}");
    }
}

#[test]
fn a_portrait_is_found_with_no_box_at_all() {
    for (width, height, seed) in [(1024, 768, 1), (768, 1024, 1), (1024, 768, 3)] {
        let scene = portrait(width, height, seed).unwrap();
        let found = unaided(&scene);
        let score = scene.score(&found.mask);
        assert!(found.guessed);
        assert!(score.overlap > 0.97, "{width} x {height}: {score:?}");
        assert!(score.spilled < 0.006, "{width} x {height}: {score:?}");
        // The shoulders run off the bottom of the picture, and so does the
        // box that was guessed.
        assert!(
            found.region.y + found.region.height > 0.99,
            "{:?}",
            found.region
        );
    }
}

/// A box drawn by hand round a head and shoulders stops a little short of
/// the bottom of the picture, where the shoulders run off it. The sliver
/// of jacket below the box must not be taken for what the background looks
/// like and cost the portrait its jacket, which is what it did: at 0.02
/// short, 13% of the picture was found where the subject is 40% of it.
#[test]
fn a_box_drawn_just_short_of_the_pictures_bottom_does_not_cost_the_subject_its_colours() {
    for (width, height, seed) in [(768, 1024, 1), (1024, 768, 2)] {
        let scene = portrait(width, height, seed).unwrap();
        let [x, y, w, _] = scene.region;
        for short in [0.02, 0.045] {
            let drawn = Region {
                x,
                y,
                width: w,
                height: 1.0 - short - y,
            };
            let hints = Hints {
                region: Some(drawn),
                marks: None,
            };
            let found = isolate(&picture_of(&scene), &hints).unwrap();
            assert!(!found.guessed);
            // The box is the limit it always is: scored on what is inside
            // it, the subject is whole, and below it there is none.
            let (w_px, h_px) = (found.mask.width(), found.mask.height());
            let rows = ((1.0 - short) * f64::from(h_px)).floor() as u32 - 2;
            let truth = scene.truth();
            let (mut both, mut either, mut below) = (0u32, 0u32, 0u32);
            for row in 0..h_px {
                for column in 0..w_px {
                    let said = found.mask[(column, row)] >= 128;
                    let is = truth[(column, row)] >= 128;
                    if row < rows {
                        both += u32::from(said && is);
                        either += u32::from(said || is);
                    } else if row > rows + 4 {
                        below += u32::from(said);
                    }
                }
            }
            let overlap = f64::from(both) / f64::from(either);
            assert!(
                overlap > 0.97,
                "{width} x {height}, {short} short: {overlap}"
            );
            assert_eq!(below, 0, "{width} x {height}, {short} short");
        }
    }
}

#[test]
fn only_what_is_under_a_box_that_stops_near_the_pictures_bottom_teaches_nothing() {
    let frame = |bottom| Frame {
        left: 100,
        top: 50,
        right: 300,
        bottom,
    };
    // 5% of 384 is 19 pixels.
    assert!(below_the_box(&frame(365), 100, 365, 384));
    assert!(below_the_box(&frame(365), 299, 383, 384));
    // Beside the box, above its bottom, or under a box that stops well
    // short of the picture's bottom, the picture teaches as it always did.
    assert!(!below_the_box(&frame(365), 99, 370, 384));
    assert!(!below_the_box(&frame(365), 300, 370, 384));
    assert!(!below_the_box(&frame(365), 200, 364, 384));
    assert!(!below_the_box(&frame(364), 200, 370, 384));
    assert!(!below_the_box(&frame(384), 200, 383, 384));
}

#[test]
fn a_guess_on_a_hard_picture_is_a_start_or_nothing() {
    // With no box, how much is found depends on the picture. A subject
    // against a plain background is found (the test above). Here are the
    // two that are hard, and what is asked of them is what is reached: in
    // front of the crowded shelves, part of the figure or all of it, with
    // some of the shelves, or nothing; on the carpet of its own colour, the
    // dog whole, or nothing. Never the surroundings in place of the
    // subject. These are the pictures a box is for.
    for seed in 1..=3 {
        let scene = figure(640, 480, seed).unwrap();
        let found = unaided(&scene);
        let score = scene.score(&found.mask);
        assert!(found.guessed);
        assert!(score.spilled < 0.25, "figure, seed {seed}: {score:?}");
        assert!(
            found.is_empty() || score.kept > 0.5,
            "figure, seed {seed}: {score:?}"
        );

        let scene = pale_dog(640, 480, seed).unwrap();
        let found = unaided(&scene);
        let score = scene.score(&found.mask);
        assert!(
            found.is_empty() || score.overlap > 0.9,
            "pale dog, seed {seed}: {score:?}"
        );
    }
}

#[test]
fn marks_are_kept_exactly_and_a_mark_outside_the_box_makes_the_box_larger() {
    let scene = portrait(512, 384, 1).unwrap();
    let picture = picture_of(&scene);
    // A box round the head alone, and a mark on the jacket below it.
    let head = Region {
        x: 0.3,
        y: 0.05,
        width: 0.4,
        height: 0.6,
    };
    let without = isolate(
        &picture,
        &Hints {
            region: Some(head),
            marks: None,
        },
    )
    .unwrap();
    assert_eq!(without.mask[(256, 370)], 0);
    let mut marks = Raster::new(128, 96, Mark::None).unwrap();
    for y in 86..92 {
        for x in 56..72 {
            marks[(x, y)] = Mark::Keep;
        }
    }
    // And a mark to remove, across the face.
    for x in 60..68 {
        marks[(x, 44)] = Mark::Remove;
    }
    let with = isolate(
        &picture,
        &Hints {
            region: Some(head),
            marks: Some(&marks),
        },
    )
    .unwrap();
    assert!(
        with.region.y + with.region.height > 0.95,
        "{:?}",
        with.region
    );
    for y in 0..384u32 {
        for x in 0..512u32 {
            match marks[(x / 4, y / 4)] {
                Mark::Keep => assert_eq!(with.mask[(x, y)], 255, "({x}, {y})"),
                Mark::Remove => assert_eq!(with.mask[(x, y)], 0, "({x}, {y})"),
                Mark::None => {}
            }
        }
    }
    assert!(with.share > without.share);
}

/// The app looks again after each stroke of the brush, in the box the last
/// look reported. That box is in fractions of the picture, which do not
/// all round back to the pixel they were made from; an edge must not move
/// out by a pixel each time for that.
#[test]
fn a_box_that_was_found_is_the_same_box_when_handed_back() {
    for (width, height) in [(512, 384), (384, 512), (341, 512), (512, 289), (97, 61)] {
        for left in (0..width - 1).step_by(7) {
            for top in (0..height - 1).step_by(11) {
                let frame = Frame {
                    left,
                    top,
                    right: (left + 1 + (left * 5 + top) % (width - left)).min(width),
                    bottom: (top + 1 + (top * 3 + left) % (height - top)).min(height),
                };
                let region = Region::of(&frame, width, height);
                assert_eq!(region.frame(width, height), frame, "{width}x{height}");
                region.check().unwrap();
            }
        }
    }
    // A box drawn by hand still takes in every pixel it touches.
    let drawn = Region {
        x: 0.1,
        y: 0.1,
        width: 0.8,
        height: 0.8,
    };
    assert_eq!(
        drawn.frame(512, 384),
        Frame {
            left: 51,
            top: 38,
            right: 461,
            bottom: 346
        }
    );
}

#[test]
fn a_box_that_is_no_box_is_refused() {
    let scene = pale_dog(64, 48, 1).unwrap();
    let picture = picture_of(&scene);
    for (region, says) in [
        (
            Region {
                x: f64::NAN,
                ..Region::WHOLE
            },
            "finite",
        ),
        (
            Region {
                width: 0.0,
                ..Region::WHOLE
            },
            "above zero",
        ),
        (
            Region {
                x: 1.2,
                ..Region::WHOLE
            },
            "outside the picture",
        ),
        (
            Region {
                x: -0.5,
                width: 0.5,
                ..Region::WHOLE
            },
            "outside the picture",
        ),
    ] {
        let error = isolate(
            &picture,
            &Hints {
                region: Some(region),
                marks: None,
            },
        )
        .unwrap_err();
        assert!(error.to_string().contains(says), "{error}");
    }
    // One that reaches past the picture is cut off at its edge.
    let past = Region {
        x: -0.2,
        y: 0.1,
        width: 0.9,
        height: 2.0,
    };
    let found = isolate(
        &picture,
        &Hints {
            region: Some(past),
            marks: None,
        },
    )
    .unwrap();
    assert_eq!(found.region.x, 0.0);
    assert!(found.region.y + found.region.height <= 1.0);
}

#[test]
fn every_layout_of_picture_is_taken_and_a_small_one_has_a_mask_its_own_size() {
    let scene = portrait(200, 150, 1).unwrap();
    let rgb = &scene.picture;
    let grey = rgb.map(|p| ((u16::from(p[0]) + u16::from(p[1]) + u16::from(p[2])) / 3) as u8);
    let pictures = [
        Picture::Rgb8(rgb.clone()),
        Picture::Rgba8(rgb.map(|p| [p[0], p[1], p[2], 255])),
        Picture::Rgb16(rgb.map(|p| p.map(|v| u16::from(v) * 257))),
        Picture::Rgba16(rgb.map(|p| {
            [
                u16::from(p[0]) * 257,
                u16::from(p[1]) * 257,
                u16::from(p[2]) * 257,
                u16::MAX,
            ]
        })),
        Picture::Gray8(grey.clone()),
        Picture::GrayAlpha8(grey.map(|&v| [v, 255])),
        Picture::Gray16(grey.map(|&v| u16::from(v) * 257)),
        Picture::GrayAlpha16(grey.map(|&v| [u16::from(v) * 257, u16::MAX])),
    ];
    let hints = Hints {
        region: Some(region_of(&scene)),
        marks: None,
    };
    let colour = isolate(&pictures[0], &hints).unwrap();
    assert_eq!((colour.mask.width(), colour.mask.height()), (200, 150));
    for picture in &pictures[1..4] {
        // The same colours, however they are stored, give the same mask.
        assert_eq!(
            isolate(picture, &hints).unwrap().mask,
            colour.mask,
            "{}",
            picture.label()
        );
    }
    // In grey there is less to tell the subject from its background by,
    // here a face as light as the wall behind it; most of it is still
    // found, and the same however the grey is stored.
    let grey = isolate(&pictures[4], &hints).unwrap();
    let score = scene.score(&grey.mask);
    assert!(score.overlap > 0.65 && score.spilled < 0.05, "{score:?}");
    for picture in &pictures[5..] {
        assert_eq!(
            isolate(picture, &hints).unwrap().mask,
            grey.mask,
            "{}",
            picture.label()
        );
    }
}

#[test]
fn what_is_already_clear_in_the_picture_is_background() {
    // The portrait with its right half made clear, the colours still in
    // the file underneath: nothing is found there, with a box or without,
    // and the half that is left is found as it was.
    let scene = portrait(320, 240, 1).unwrap();
    let mut half = scene.picture.map(|p| [p[0], p[1], p[2], 255]);
    for y in 0..240 {
        for x in 160..320 {
            half[(x, y)][3] = 0;
        }
    }
    let half = Picture::Rgba8(half);
    for region in [None, Some(Region::WHOLE), Some(region_of(&scene))] {
        let found = isolate(
            &half,
            &Hints {
                region,
                marks: None,
            },
        )
        .unwrap();
        for y in 0..240 {
            for x in 160..320 {
                assert_eq!(found.mask[(x, y)], 0, "({x}, {y}), {region:?}");
            }
        }
        assert_eq!(found.mask[(120, 200)], 255, "{region:?}");
        assert_eq!(found.mask[(140, 100)], 255, "{region:?}");
        assert_eq!(found.mask[(20, 20)], 0, "{region:?}");
    }
}

#[test]
fn a_picture_with_nothing_in_it_has_no_subject() {
    let flat = Picture::Gray8(GrayImage::new(300, 200, 128).unwrap());
    let found = isolate(&flat, &Hints::default()).unwrap();
    assert!(found.is_empty() && found.guessed);
    assert!(found.mask.as_slice().iter().all(|&v| v == 0));
    assert_eq!((found.mask.width(), found.mask.height()), (300, 200));
    // A box that is the whole picture says no more than no box.
    let whole = Hints {
        region: Some(Region::WHOLE),
        marks: None,
    };
    assert!(isolate(&flat, &whole).unwrap().is_empty());
    // And a picture of a single pixel is not an error.
    let dot = Picture::Gray8(GrayImage::new(1, 1, 7).unwrap());
    assert!(isolate(&dot, &Hints::default()).unwrap().is_empty());
}

#[test]
fn the_mask_is_the_same_on_any_number_of_threads() {
    // Large enough that the border is cut a second time at the mask's size.
    for scene in [
        figure(1100, 825, 1).unwrap(),
        portrait(825, 1100, 2).unwrap(),
    ] {
        let picture = picture_of(&scene);
        let hints = Hints {
            region: Some(region_of(&scene)),
            marks: None,
        };
        let one = isolate_on(&picture, &hints, 1).unwrap();
        assert!(!one.is_empty());
        assert_eq!(one, isolate_on(&picture, &hints, 7).unwrap());
    }
}

#[test]
fn the_mask_is_the_longest_side_allowed_and_the_pictures_shape() {
    let scene = portrait(2400, 1500, 1).unwrap();
    let found = boxed(&scene);
    assert_eq!((found.mask.width(), found.mask.height()), (1024, 640));
    let score: Score = scene.score(&found.mask);
    assert!(score.overlap > 0.97, "{score:?}");
    let coverage = found.coverage();
    assert_eq!(coverage.size(), found.mask.size());
    assert_eq!(coverage[(512, 600)], 1.0);
    assert_eq!(coverage[(5, 5)], 0.0);
}
