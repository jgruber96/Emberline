//! The weld, held to what it promises: nothing covered twice, the same fill
//! as before, curves kept where nothing touched them, and the same result
//! every time.

use ember_core::error::ErrorKind;
use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::vector::{Contour, Path, Point, Segment, VectorArt, VectorLayer};
use ember_fixtures::render::{FillRule, fill_layer};
use ember_fixtures::rng::Rng;
use ember_fixtures::shapes;

use super::exact::{self, GridPoint};
use super::*;

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Contour {
    shapes::rectangle(x, y, width, height)
}

fn filled(paths: Vec<Path>) -> VectorLayer {
    VectorLayer {
        name: "Fill".to_owned(),
        operation: Operation::FillEngrave,
        paths,
    }
}

fn art(size: f64, layers: Vec<VectorLayer>) -> VectorArt {
    VectorArt {
        size_mm: Size::new(size, size),
        layers,
    }
}

fn welded(layer: VectorLayer) -> VectorLayer {
    let mut welded = weld(&art(100.0, vec![layer])).unwrap();
    welded.layers.remove(0)
}

fn contours(layer: &VectorLayer) -> Vec<&Contour> {
    layer.paths.iter().flat_map(|path| &path.contours).collect()
}

/// The filled area of a layer whose outlines do not overlap: the sum of
/// the signed areas of its contours, each exact.
fn area(layer: &VectorLayer) -> f64 {
    contours(layer).iter().map(|c| c.signed_area()).sum()
}

/// Checks the shape of a welded layer: each path an outline, running
/// clockwise, then holes running the other way, each inside its outline;
/// no two edges crossing and no point in the middle of an edge; no contour
/// passing through a point twice; and nothing covered twice.
fn assert_well_formed(layer: &VectorLayer) {
    assert!(!has_overlaps(layer).unwrap(), "{layer:?}");
    let rings: Vec<Vec<GridPoint>> = contours(layer)
        .iter()
        .map(|contour| on_grid(contour).unwrap())
        .collect();
    for ring in &rings {
        let mut points = ring.clone();
        points.sort();
        points.dedup();
        assert_eq!(points.len(), ring.len(), "a contour touches itself");
    }
    for path in &layer.paths {
        assert!(
            path.contours[0].signed_area() > 0.0,
            "an outline runs clockwise"
        );
        for hole in &path.contours[1..] {
            assert!(hole.signed_area() < 0.0, "a hole runs the other way");
            // Some point of the hole is inside the outline.
            let probe = hole.flatten(TOLERANCE_MM)[0];
            let outline = Contour::polygon(&path.contours[0].flatten(TOLERANCE_MM)).unwrap();
            assert!(winds_round(&outline, probe) != 0 || on_outline(&outline, probe));
        }
    }
    let edges: Vec<(GridPoint, GridPoint)> = rings
        .iter()
        .flat_map(|ring| (0..ring.len()).map(move |i| (ring[i], ring[(i + 1) % ring.len()])))
        .collect();
    for (i, &(a, b)) in edges.iter().enumerate() {
        for &(c, d) in &edges[i + 1..] {
            assert_eq!(
                exact::crossing(a, b, c, d),
                None,
                "{a:?} {b:?} and {c:?} {d:?}"
            );
            for point in [c, d] {
                assert!(
                    !exact::strictly_inside(a, b, point),
                    "{point:?} on {a:?} {b:?}"
                );
            }
            for point in [a, b] {
                assert!(
                    !exact::strictly_inside(c, d, point),
                    "{point:?} on {c:?} {d:?}"
                );
            }
        }
    }
}

/// How many times the polygon `outline` winds round `point`.
fn winds_round(outline: &Contour, point: Point) -> i32 {
    let vertices = outline.flatten(TOLERANCE_MM);
    let mut winding = 0;
    for index in 0..vertices.len() {
        let (a, b) = (vertices[index], vertices[(index + 1) % vertices.len()]);
        if (a.y <= point.y) != (b.y <= point.y) {
            let x = a.x + (point.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if x > point.x {
                winding += if b.y > a.y { 1 } else { -1 };
            }
        }
    }
    winding
}

fn on_outline(outline: &Contour, point: Point) -> bool {
    outline.flatten(TOLERANCE_MM).contains(&point)
}

/// Checks that `after` fills what `before` filled by the non-zero rule,
/// and fills it the same by the even-odd rule, drawn by the fixtures'
/// rasterizer, which shares nothing with the weld.
fn assert_fills_alike(before: &VectorLayer, after: &VectorLayer, size: f64) {
    let pixels_per_mm = 400.0 / size;
    let draw = |layer: &VectorLayer, rule| {
        fill_layer(&art(size, vec![layer.clone()]), 0, pixels_per_mm, rule).unwrap()
    };
    let wanted = draw(before, FillRule::NonZero);
    // The pixels along an edge, where a difference may show.
    let edge_pixels = wanted
        .as_slice()
        .iter()
        .filter(|&&coverage| coverage > 0.0 && coverage < 1.0)
        .count() as f64;
    for rule in [FillRule::NonZero, FillRule::EvenOdd] {
        let got = draw(after, rule);
        let mut worst: f64 = 0.0;
        let mut total = 0.0;
        for (a, b) in wanted.as_slice().iter().zip(got.as_slice()) {
            worst = worst.max((a - b).abs());
            total += (a - b).abs();
        }
        // An edge moved by the tolerance, under a hundredth of a pixel
        // here, can tip one of the rasterizer's 32 sample lines in a
        // pixel, a thirty-second of its coverage; on average it moves
        // far less. A hole where the even-odd rule leaves one would be
        // whole pixels.
        assert!(worst < 0.1, "{rule:?}: a pixel differs by {worst}");
        assert!(
            total < 0.02 * edge_pixels + 1.0,
            "{rule:?}: {total} pixels differ in all, along {edge_pixels} pixels of edge"
        );
    }
}

#[test]
fn a_layer_with_nothing_covered_twice_is_left_exactly_as_it_was() {
    let ring = Path::new(vec![
        shapes::circle(pt(20.0, 20.0), 10.0),
        shapes::circle(pt(20.0, 20.0), 5.0).reversed(),
    ]);
    let island = Path::from(shapes::circle(pt(20.0, 20.0), 2.0));
    // Side by side, sharing an edge; and corner to corner.
    let left = Path::from(rect(40.0, 10.0, 10.0, 10.0));
    let right = Path::from(rect(50.0, 10.0, 10.0, 10.0));
    let corner = Path::from(rect(60.0, 20.0, 5.0, 5.0));
    // A figure eight, crossing itself, its loops wound opposite ways.
    let eight = Path::from(
        Contour::polygon(&[
            pt(70.0, 50.0),
            pt(90.0, 70.0),
            pt(90.0, 50.0),
            pt(70.0, 70.0),
        ])
        .unwrap(),
    );
    let original = art(
        100.0,
        vec![
            filled(vec![ring, island, left, right, corner, eight]),
            VectorLayer {
                name: "Score".to_owned(),
                operation: Operation::Score,
                paths: vec![Path::from(
                    Contour::new(pt(1.0, 1.0)).line_to(pt(99.0, 99.0)),
                )],
            },
        ],
    );
    assert!(!has_overlaps(&original.layers[0]).unwrap());
    assert_eq!(weld(&original).unwrap(), original);
}

#[test]
fn two_overlapping_squares_become_one_outline() {
    let layer = filled(vec![
        Path::from(rect(10.0, 10.0, 10.0, 10.0)),
        Path::from(rect(15.0, 15.0, 10.0, 10.0)),
    ]);
    assert!(has_overlaps(&layer).unwrap());
    let result = welded(layer.clone());
    assert_eq!(result.paths.len(), 1);
    assert_eq!(result.paths[0].contours.len(), 1);
    let outline = &result.paths[0].contours[0];
    // Eight corners, the two where the squares cross among them, starting
    // from the smallest and running clockwise.
    assert_eq!(
        outline.flatten(1.0),
        [
            pt(10.0, 10.0),
            pt(20.0, 10.0),
            pt(20.0, 15.0),
            pt(25.0, 15.0),
            pt(25.0, 25.0),
            pt(15.0, 25.0),
            pt(15.0, 20.0),
            pt(10.0, 20.0),
        ]
    );
    assert_eq!(area(&result), 175.0);
    assert_well_formed(&result);
    assert_fills_alike(&layer, &result, 40.0);
}

#[test]
fn the_same_shape_twice_is_drawn_once() {
    let square = Path::from(rect(10.0, 10.0, 10.0, 10.0));
    let layer = filled(vec![square.clone(), square]);
    assert!(has_overlaps(&layer).unwrap());
    let result = welded(layer);
    assert_eq!(result.paths.len(), 1);
    assert_eq!(area(&result), 100.0);
    assert_well_formed(&result);
}

#[test]
fn a_shape_lying_on_another_disappears_into_it() {
    let square = rect(10.0, 10.0, 40.0, 40.0);
    let layer = filled(vec![
        Path::from(square.clone()),
        Path::from(shapes::circle(pt(30.0, 30.0), 10.0)),
    ]);
    assert!(has_overlaps(&layer).unwrap());
    // Nothing came near the square's edges, so it is the square as drawn.
    assert_eq!(welded(layer).paths, [Path::from(square)]);
}

#[test]
fn a_hole_survives_a_bar_across_its_outline() {
    // A ring, and a bar across its right-hand side that stays clear of the
    // hole.
    let hole = shapes::circle(pt(30.0, 30.0), 8.0).reversed();
    let layer = filled(vec![
        Path::new(vec![shapes::circle(pt(30.0, 30.0), 15.0), hole.clone()]),
        Path::from(rect(40.0, 27.0, 20.0, 6.0)),
    ]);
    let result = welded(layer.clone());
    assert_eq!(result.paths.len(), 1);
    assert_eq!(result.paths[0].contours.len(), 2);
    // The hole kept its curves: nothing came near it.
    assert_eq!(result.paths[0].contours[1], hole);
    assert_well_formed(&result);
    assert_fills_alike(&layer, &result, 70.0);
}

#[test]
fn a_bar_right_across_a_hole_cuts_it_in_two() {
    let layer = filled(vec![
        Path::new(vec![
            rect(10.0, 10.0, 40.0, 40.0),
            rect(20.0, 20.0, 20.0, 20.0).reversed(),
        ]),
        Path::from(rect(5.0, 28.0, 50.0, 4.0)),
    ]);
    let result = welded(layer.clone());
    assert_eq!(result.paths.len(), 1);
    assert_eq!(result.paths[0].contours.len(), 3);
    assert_eq!(area(&result), 1600.0 - 400.0 + 80.0 + 2.0 * 5.0 * 4.0);
    assert_well_formed(&result);
    assert_fills_alike(&layer, &result, 60.0);
}

#[test]
fn a_star_drawn_in_one_stroke_keeps_its_middle() {
    // A pentagram: one outline crossing itself, its middle wound twice.
    let tips: Vec<Point> = (0..5)
        .map(|n| shapes::polar(pt(30.0, 30.0), 20.0, -90.0 + 144.0 * f64::from(n)))
        .collect();
    let layer = filled(vec![Path::from(Contour::polygon(&tips).unwrap())]);
    assert!(has_overlaps(&layer).unwrap());
    let result = welded(layer.clone());
    assert_eq!(result.paths.len(), 1);
    assert_eq!(result.paths[0].contours.len(), 1);
    // Five tips and the five points where the strokes cross.
    assert_eq!(result.paths[0].contours[0].segments.len(), 10 - 1);
    assert_well_formed(&result);
    assert_fills_alike(&layer, &result, 60.0);
}

#[test]
fn curves_that_nothing_comes_near_are_kept() {
    let circle = shapes::circle(pt(70.0, 70.0), 10.0);
    let layer = filled(vec![
        Path::from(rect(10.0, 10.0, 10.0, 10.0)),
        Path::from(rect(15.0, 15.0, 10.0, 10.0)),
        Path::from(circle.clone()),
        // A circle drawn the other way round, as a shape: it comes out
        // turned to run clockwise, curves and all.
        Path::from(shapes::circle(pt(70.0, 30.0), 10.0).reversed()),
    ]);
    let result = welded(layer);
    assert_eq!(result.paths.len(), 3);
    assert_eq!(result.paths[1].contours, [circle]);
    assert_eq!(
        result.paths[2].contours,
        [shapes::circle(pt(70.0, 30.0), 10.0)]
    );
    assert!(
        result.paths[2].contours[0]
            .segments
            .iter()
            .all(|segment| matches!(segment, Segment::Cubic { .. }))
    );
}

#[test]
fn overlapping_circles_are_flattened_within_the_tolerance() {
    let (first, second) = (pt(40.0, 50.0), pt(55.0, 50.0));
    let radius = 10.0;
    let layer = filled(vec![
        Path::from(shapes::circle(first, radius)),
        Path::from(shapes::circle(second, radius)),
    ]);
    let result = welded(layer.clone());
    assert_eq!(result.paths.len(), 1);
    let outline = &result.paths[0].contours[0];
    // Four cubics are not quite a circle; this is how far they stray.
    let drawn = 3e-4 * radius;
    for point in outline.flatten(1.0) {
        let (to_first, to_second) = (point.distance(first), point.distance(second));
        // On one circle or the other, and inside neither.
        let on = (to_first - radius).abs().min((to_second - radius).abs());
        assert!(
            on <= drawn + TOLERANCE_MM + 1e-4,
            "{point:?} is {on} from both"
        );
        assert!(to_first >= radius - drawn - TOLERANCE_MM - 1e-4);
        assert!(to_second >= radius - drawn - TOLERANCE_MM - 1e-4);
    }
    assert_well_formed(&result);
    assert_fills_alike(&layer, &result, 100.0);
}

#[test]
fn holes_go_with_the_outline_they_are_cut_from() {
    // A square with a hole, an island in the hole with a hole of its own,
    // and a bar across the outside to make the layer need welding.
    let layer = filled(vec![
        Path::new(vec![
            rect(10.0, 10.0, 60.0, 60.0),
            rect(20.0, 20.0, 40.0, 40.0).reversed(),
        ]),
        Path::new(vec![
            rect(30.0, 30.0, 20.0, 20.0),
            rect(35.0, 35.0, 10.0, 10.0).reversed(),
        ]),
        Path::from(rect(5.0, 12.0, 70.0, 4.0)),
    ]);
    let result = welded(layer.clone());
    assert_eq!(result.paths.len(), 2);
    assert_eq!(result.paths[0].contours.len(), 2);
    assert_eq!(result.paths[1].contours.len(), 2);
    // The island and its hole are as drawn.
    assert_eq!(result.paths[1].contours[0], rect(30.0, 30.0, 20.0, 20.0));
    assert_eq!(
        result.paths[1].contours[1],
        rect(35.0, 35.0, 10.0, 10.0).reversed()
    );
    assert_well_formed(&result);
    assert_fills_alike(&layer, &result, 80.0);
}

#[test]
fn outlines_that_touch_at_a_corner_stay_two() {
    // Two squares overlap; a third meets the second at a corner.
    let layer = filled(vec![
        Path::from(rect(10.0, 10.0, 10.0, 10.0)),
        Path::from(rect(15.0, 15.0, 10.0, 10.0)),
        Path::from(rect(25.0, 25.0, 10.0, 10.0)),
    ]);
    let result = welded(layer.clone());
    assert_eq!(result.paths.len(), 2);
    assert!(result.paths.iter().all(|path| path.contours.len() == 1));
    assert_eq!(area(&result), 275.0);
    assert_well_formed(&result);
    assert_fills_alike(&layer, &result, 40.0);
}

#[test]
fn a_hole_that_touches_its_outline_at_a_point_stays_a_hole() {
    // A triangular hole whose tip touches the top of its square, and a bar
    // across the square's right side to make the layer need welding.
    let hole = Contour::polygon(&[pt(25.0, 10.0), pt(15.0, 30.0), pt(35.0, 30.0)]).unwrap();
    assert!(hole.signed_area() < 0.0);
    let layer = filled(vec![
        Path::new(vec![rect(10.0, 10.0, 30.0, 30.0), hole]),
        Path::from(rect(35.0, 20.0, 10.0, 4.0)),
    ]);
    let result = welded(layer.clone());
    // One path: the square and the bar as one outline, and the hole, apart
    // from it though they share a point.
    assert_eq!(result.paths.len(), 1);
    assert_eq!(result.paths[0].contours.len(), 2);
    assert_eq!(result.paths[0].contours[1].signed_area(), -200.0);
    assert_eq!(area(&result), 900.0 - 200.0 + 5.0 * 4.0);
    assert_well_formed(&result);
    assert_fills_alike(&layer, &result, 50.0);
}

#[test]
fn holes_that_touch_at_a_point_stay_two_holes() {
    // Two square holes meeting corner to corner in the middle of a square,
    // and a bar across the square's right side to make the layer need
    // welding.
    let layer = filled(vec![
        Path::new(vec![
            rect(10.0, 10.0, 40.0, 40.0),
            rect(15.0, 15.0, 10.0, 10.0).reversed(),
            rect(25.0, 25.0, 10.0, 10.0).reversed(),
        ]),
        Path::from(rect(45.0, 20.0, 10.0, 4.0)),
    ]);
    let result = welded(layer.clone());
    assert_eq!(result.paths.len(), 1);
    assert_eq!(result.paths[0].contours.len(), 3);
    for hole in &result.paths[0].contours[1..] {
        assert_eq!(hole.signed_area(), -100.0);
    }
    assert_eq!(area(&result), 1600.0 - 200.0 + 5.0 * 4.0);
    assert_well_formed(&result);
    assert_fills_alike(&layer, &result, 60.0);
}

#[test]
fn paths_come_out_in_the_order_they_went_in() {
    let layer = filled(vec![
        Path::from(rect(60.0, 60.0, 10.0, 10.0)),
        Path::from(rect(10.0, 10.0, 10.0, 10.0)),
        Path::from(rect(15.0, 15.0, 10.0, 10.0)),
        Path::from(rect(40.0, 40.0, 5.0, 5.0)),
    ]);
    let result = welded(layer);
    let corners: Vec<Point> = result
        .paths
        .iter()
        .map(|path| path.contours[0].start)
        .collect();
    assert_eq!(corners, [pt(60.0, 60.0), pt(10.0, 10.0), pt(40.0, 40.0)]);
}

#[test]
fn scored_layers_are_never_changed() {
    let crossing = VectorLayer {
        name: "Score".to_owned(),
        operation: Operation::Score,
        paths: vec![
            Path::from(rect(10.0, 10.0, 10.0, 10.0)),
            Path::from(rect(15.0, 15.0, 10.0, 10.0)),
        ],
    };
    assert!(!has_overlaps(&crossing).unwrap());
    let original = art(100.0, vec![crossing]);
    assert_eq!(weld(&original).unwrap(), original);
}

/// Shapes of every kind thrown on a page: circles, stars, rotated
/// rectangles, blobs, some with holes, some drawn the other way round.
fn scatter(seed: u64, count: usize) -> VectorLayer {
    let mut rng = Rng::new(seed);
    let mut paths = Vec::new();
    for _ in 0..count {
        let centre = pt(rng.range(20.0, 80.0), rng.range(20.0, 80.0));
        let size = rng.range(3.0, 15.0);
        let turn = rng.range(0.0, 360.0);
        let outline = match rng.next_u64() % 5 {
            0 => shapes::circle(centre, size),
            1 => shapes::star(centre, size, size * 0.45, 5, turn),
            2 => shapes::rotated(
                &rect(centre.x - size, centre.y - size / 3.0, 2.0 * size, size),
                centre,
                turn,
            ),
            3 => shapes::blob(centre, size, 4),
            _ => shapes::regular_polygon(centre, size, 6, turn),
        };
        let mut contours = vec![outline];
        if rng.uniform() < 0.3 {
            contours.push(shapes::circle(centre, size * 0.3).reversed());
        }
        if rng.uniform() < 0.2 {
            contours = contours.iter().map(Contour::reversed).collect();
        }
        paths.push(Path::new(contours));
    }
    filled(paths)
}

#[test]
fn a_welded_layer_has_nothing_covered_twice_and_fills_as_before() {
    for seed in 1..=12 {
        let layer = scatter(seed, 14);
        let result = welded(layer.clone());
        assert_well_formed(&result);
        assert_fills_alike(&layer, &result, 100.0);
    }
}

#[test]
fn welding_twice_changes_nothing() {
    for seed in 20..=26 {
        let once = weld(&art(100.0, vec![scatter(seed, 12)])).unwrap();
        let twice = weld(&once).unwrap();
        assert_eq!(twice, once, "seed {seed}");
    }
}

#[test]
fn the_same_artwork_is_welded_the_same_every_time() {
    let layer = scatter(7, 20);
    assert_eq!(welded(layer.clone()), welded(layer));
}

#[test]
fn artwork_too_far_from_its_page_corner_is_refused() {
    let far = 3.0e7;
    let mut huge = art(
        far + 100.0,
        vec![filled(vec![
            Path::from(rect(far, far, 10.0, 10.0)),
            Path::from(rect(far + 5.0, far + 5.0, 10.0, 10.0)),
        ])],
    );
    let error = weld(&huge).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Invalid);
    assert_eq!(error.problems()[0].field, "layers[0]");
    assert!(error.to_string().contains("too far to weld"), "{error}");
    // A curve far out and kilometres long is refused at once, not first
    // flattened into more points than there is memory for.
    let mut vast = art(
        1.0e20,
        vec![filled(vec![Path::from(
            Contour::new(pt(0.0, 0.0))
                .cubic_to(pt(1.0e20, 0.0), pt(1.0e20, 1.0e20), pt(0.0, 1.0e20))
                .close(),
        )])],
    );
    let error = weld(&vast).unwrap_err();
    assert!(error.to_string().contains("too far to weld"), "{error}");
    vast.layers[0].operation = Operation::Score;
    assert_eq!(weld(&vast).unwrap(), vast);
    // Within reach, the same is welded.
    huge.size_mm = Size::new(1.0e6, 1.0e6);
    huge.layers[0] = filled(vec![
        Path::from(rect(9.0e5, 9.0e5, 10.0, 10.0)),
        Path::from(rect(9.0e5 + 5.0, 9.0e5 + 5.0, 10.0, 10.0)),
    ]);
    assert_eq!(weld(&huge).unwrap().layers[0].paths.len(), 1);
}

#[test]
fn invalid_artwork_is_refused() {
    let mut open = art(
        100.0,
        vec![filled(vec![Path::from(rect(10.0, 10.0, 10.0, 10.0))])],
    );
    open.layers[0].paths[0].contours[0].closed = false;
    assert_eq!(weld(&open).unwrap_err().kind(), ErrorKind::Invalid);
}

/// The weld's own budget, in a release build: a sheet of lettering-sized
/// shapes that all overlap their neighbours.
#[test]
#[ignore = "a performance budget; run with --release -- --ignored"]
fn perf_weld_a_crowded_layer() {
    let mut rng = Rng::new(99);
    let mut paths = Vec::new();
    for row in 0..20 {
        for column in 0..30 {
            let centre = pt(10.0 + 9.0 * f64::from(column), 10.0 + 9.0 * f64::from(row));
            let outline = match (row + column) % 3 {
                0 => shapes::circle(centre, 6.0),
                1 => shapes::star(centre, 6.5, 3.0, 5, rng.range(0.0, 72.0)),
                _ => shapes::blob(centre, 6.0, 5),
            };
            paths.push(Path::new(vec![
                outline,
                shapes::circle(centre, 2.0).reversed(),
            ]));
        }
    }
    let layer = filled(paths);
    let page = art(300.0, vec![layer]);
    let started = std::time::Instant::now();
    let result = weld(&page).unwrap();
    let elapsed = started.elapsed();
    assert!(!has_overlaps(&result.layers[0]).unwrap());
    assert!(
        elapsed < std::time::Duration::from_secs(3),
        "welding 600 overlapping shapes took {elapsed:?}"
    );
}
