//! Warping vector artwork, held to what it promises: the warped paths lie
//! within the tolerance of where the warp really puts the design, however
//! the design is drawn and whatever the warp.
//!
//! The "true" warped curve is found here independently of the code under
//! test: every segment of the design is walked in thousands of small steps
//! and each point is put through the warp by itself.

use ember_core::error::ErrorKind;
use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::machine::{LaserKind, MachineProfile, RotaryMode};
use ember_core::object::ObjectShape;
use ember_core::units::Mm;
use ember_core::vector::{Contour, Path, Point, Segment, VectorArt, VectorLayer};
use ember_core::warp::{Identity, Warp};
use ember_fixtures::{font, shapes};
use ember_geom::rotary::RotarySetup;
use ember_geom::vector::{DEFAULT_TOLERANCE_MM, WarpOptions, warp_art};
use ember_geom::{RotaryWarp, Turn, WarpParts};

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

fn cubic_at(p0: Point, p1: Point, p2: Point, p3: Point, t: f64) -> Point {
    let u = 1.0 - t;
    p0 * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + p3 * (t * t * t)
}

fn options(tolerance_mm: f64) -> WarpOptions {
    WarpOptions { tolerance_mm }
}

fn boxed<W: Warp + 'static>(warp: W) -> Box<dyn Warp> {
    Box::new(warp)
}

/// The tumbler of `docs/geometry.md`, worked example 2, in the chuck with
/// its axis level: a design 80 by 100 mm, 25 mm below its top.
fn tumbler_warp(turn: Turn) -> RotaryWarp {
    let mut setup = RotarySetup::new(
        ObjectShape::Tapered {
            top_diameter_mm: Mm::new(88.0),
            bottom_diameter_mm: Mm::new(70.0),
            height_mm: Mm::new(150.0),
        },
        RotaryMode::Chuck,
        Size::new(80.0, 100.0),
        turn,
    );
    setup.offset_from_top_mm = Some(Mm::new(25.0));
    let (_, warp) = setup
        .plan(&MachineProfile::default(), LaserKind::BlueDiode)
        .unwrap()
        .into_parts();
    warp
}

/// A steep cone, to bend things harder: 15 degrees of half-angle, on
/// rollers that tilt it further, turned the other way.
fn steep_warp() -> RotaryWarp {
    RotaryWarp::new(WarpParts {
        design: Size::new(80.0, 100.0),
        top_radius: Mm::new(60.0),
        bottom_radius: Mm::new(33.0),
        reference_radius: Mm::new(50.0),
        along_scale: 0.87,
        turn: Turn::Counterclockwise,
    })
    .unwrap()
}

/// A cylinder: the warp is a quarter turn and nothing else.
fn cylinder_warp(turn: Turn) -> RotaryWarp {
    RotaryWarp::new(WarpParts {
        design: Size::new(80.0, 100.0),
        top_radius: Mm::new(44.0),
        bottom_radius: Mm::new(44.0),
        reference_radius: Mm::new(44.0),
        along_scale: 1.0,
        turn,
    })
    .unwrap()
}

/// A warp that is nobody's geometry: the design pushed sideways in a wave
/// and stretched downwards, to show that any warp will do.
struct Wave;

impl Warp for Wave {
    fn design_size(&self) -> Size {
        Size::new(80.0, 100.0)
    }

    fn output_size(&self) -> Size {
        Size::new(90.0, 125.0)
    }

    fn design_point(&self, output: Point) -> Point {
        let y = output.y / 1.25;
        pt(output.x - 5.0 - 5.0 * libm::sin(y / 12.0), y)
    }

    fn output_point(&self, design: Point) -> Point {
        pt(
            design.x + 5.0 + 5.0 * libm::sin(design.y / 12.0),
            design.y * 1.25,
        )
    }
}

fn layer(name: &str, operation: Operation, contours: Vec<Contour>) -> VectorLayer {
    VectorLayer {
        name: name.to_owned(),
        operation,
        paths: contours.into_iter().map(Path::from).collect(),
    }
}

fn art(layers: Vec<VectorLayer>) -> VectorArt {
    VectorArt {
        size_mm: Size::new(80.0, 100.0),
        layers,
    }
}

/// A design that asks a lot: curves that touch the edges of the page, sharp
/// corners, a frame on the very border, straight lines at every slant, a
/// shape with a hole, and pen strokes.
fn busy_art() -> VectorArt {
    let badge = Path::new(vec![
        shapes::circle(pt(40.0, 50.0), 40.0),
        shapes::star(pt(40.0, 50.0), 30.0, 13.0, 5, -90.0).reversed(),
    ]);
    let frame =
        Contour::polygon(&[pt(0.0, 0.0), pt(80.0, 0.0), pt(80.0, 100.0), pt(0.0, 100.0)]).unwrap();
    let lines = vec![
        Contour::new(pt(0.0, 0.0)).line_to(pt(80.0, 100.0)),
        Contour::new(pt(80.0, 0.0)).line_to(pt(0.0, 100.0)),
        Contour::new(pt(10.0, 3.0)).line_to(pt(10.0, 97.0)),
        Contour::new(pt(3.0, 60.0)).line_to(pt(77.0, 60.0)),
        Contour::new(pt(40.0, 0.0)).line_to(pt(40.0, 100.0)),
    ];
    let words: Vec<Contour> = font::text_strokes("TUMBLER", pt(8.0, 80.0), 9.0)
        .unwrap()
        .into_iter()
        .filter(|stroke| stroke.len() > 1)
        .map(|stroke| {
            let mut contour = Contour::new(stroke[0]);
            for &point in &stroke[1..] {
                contour = contour.line_to(point);
            }
            contour
        })
        .collect();
    assert!(words.len() > 10, "the lettering has strokes");
    let mut strokes = lines;
    strokes.extend(words);
    strokes.push(frame);
    art(vec![
        VectorLayer {
            name: "Badge".to_owned(),
            operation: Operation::FillEngrave,
            paths: vec![
                badge,
                Path::from(shapes::rounded_rectangle(2.0, 2.0, 20.0, 12.0, 4.0)),
                Path::from(shapes::blob(pt(62.0, 18.0), 12.0, 5)),
            ],
        },
        layer("Lines", Operation::Score, strokes),
    ])
}

/// The segments of `contour` as curves, the straight line that closes it
/// included if it has one.
fn curves(contour: &Contour) -> Vec<[Point; 4]> {
    let mut list = Vec::new();
    let mut from = contour.start;
    let line =
        |from: Point, to: Point| [from, from.lerp(to, 1.0 / 3.0), from.lerp(to, 2.0 / 3.0), to];
    for segment in &contour.segments {
        match *segment {
            Segment::Line { to } => list.push(line(from, to)),
            Segment::Cubic { ctrl1, ctrl2, to } => list.push([from, ctrl1, ctrl2, to]),
        }
        from = segment.end();
    }
    if contour.closed && from != contour.start {
        list.push(line(from, contour.start));
    }
    list
}

/// `contour` walked in small steps: `per_segment` points to each segment.
fn walk(contour: &Contour, per_segment: u32) -> Vec<Point> {
    let mut points = vec![contour.start];
    for [p0, p1, p2, p3] in curves(contour) {
        for step in 1..=per_segment {
            let t = f64::from(step) / f64::from(per_segment);
            points.push(cubic_at(p0, p1, p2, p3, t));
        }
    }
    points
}

fn distance_to_edge(point: Point, a: Point, b: Point) -> f64 {
    let along = b - a;
    let length_squared = along.dot(along);
    let t = if length_squared == 0.0 {
        0.0
    } else {
        ((point - a).dot(along) / length_squared).clamp(0.0, 1.0)
    };
    point.distance(a + along * t)
}

/// The furthest any point of `walked` lies from the polyline `path`. Both
/// run the same way from the same start, so each point is looked for near
/// where the last one was found.
fn furthest(walked: &[Point], path: &[Point]) -> f64 {
    let edges = path.len() - 1;
    let mut worst: f64 = 0.0;
    let mut near = 0usize;
    for &point in walked {
        let from = near.saturating_sub(6);
        let to = (near + 90).min(edges);
        let mut best = f64::INFINITY;
        for edge in from..to {
            let distance = distance_to_edge(point, path[edge], path[edge + 1]);
            if distance < best {
                best = distance;
                near = edge;
            }
        }
        worst = worst.max(best);
    }
    worst
}

/// How far the warped artwork `warped` is from where `warp` really puts
/// `design`: the larger of the furthest that the truth lies from the
/// result and the furthest that the result lies from the truth.
fn deviation<W: Warp + ?Sized>(design: &VectorArt, warped: &VectorArt, warp: &W) -> f64 {
    let mut worst: f64 = 0.0;
    assert_eq!(design.layers.len(), warped.layers.len());
    for (design_layer, warped_layer) in design.layers.iter().zip(&warped.layers) {
        assert_eq!(design_layer.paths.len(), warped_layer.paths.len());
        for (design_path, warped_path) in design_layer.paths.iter().zip(&warped_layer.paths) {
            assert_eq!(design_path.contours.len(), warped_path.contours.len());
            for (before, after) in design_path.contours.iter().zip(&warped_path.contours) {
                // The truth: the design walked finely, each point warped.
                let truth: Vec<Point> = walk(before, 1600)
                    .into_iter()
                    .map(|point| warp.output_point(point))
                    .collect();
                let result = walk(after, 800);
                worst = worst.max(furthest(&truth, &result));
                worst = worst.max(furthest(&result, &truth));
            }
        }
    }
    worst
}

/// What the walking itself can be off by: the chords of the two walks cut
/// the corners of the curves they follow by this much at most.
const WALK_SLACK_MM: f64 = 2e-5;

#[test]
fn warped_paths_stay_within_the_tolerance_of_where_the_warp_puts_them() {
    let design = busy_art();
    let warps = [
        ("tumbler", boxed(tumbler_warp(Turn::Clockwise))),
        ("steep cone", boxed(steep_warp())),
        ("wave", boxed(Wave)),
        ("cylinder", boxed(cylinder_warp(Turn::Clockwise))),
    ];
    for (name, warp) in &warps {
        for tolerance in [DEFAULT_TOLERANCE_MM, 0.1] {
            let warped = warp_art(&design, warp.as_ref(), &options(tolerance)).unwrap();
            warped.validate().unwrap();
            assert_eq!(warped.size_mm, warp.output_size());
            let off = deviation(&design, &warped, warp.as_ref());
            assert!(
                off <= tolerance + WALK_SLACK_MM,
                "{name} at {tolerance} mm: off by {off} mm"
            );
        }
    }
}

/// A finer tolerance never takes fewer nodes, and few are needed: the fit
/// gets sixteen times closer each time a piece is halved.
#[test]
fn few_nodes_are_needed_and_a_finer_tolerance_never_takes_fewer() {
    let circle = art(vec![layer(
        "Circle",
        Operation::FillEngrave,
        vec![shapes::circle(pt(40.0, 50.0), 35.0)],
    )]);
    assert_eq!(circle.segment_count(), 4);
    let warp = tumbler_warp(Turn::Clockwise);
    let mut previous = 0;
    let mut counts = Vec::new();
    for tolerance in [0.1, 0.01, 0.001, DEFAULT_TOLERANCE_MM, 0.000_05] {
        let warped = warp_art(&circle, &warp, &options(tolerance)).unwrap();
        let count = warped.segment_count();
        assert!(count >= previous, "{tolerance}: {count} after {previous}");
        previous = count;
        counts.push(count);
        let off = deviation(&circle, &warped, &warp);
        assert!(off <= tolerance + WALK_SLACK_MM, "{tolerance}: {off}");
    }
    // A circle 70 mm across on the tumbler, which is four curves in the
    // design: within a tenth of a millimetre in 8, and within half a
    // micrometre in 32.
    assert!(counts[0] <= 8, "{counts:?}");
    assert!(counts[3] <= 32, "{counts:?}");
    // The whole busy design, at the default tolerance, stays within a few
    // times its own node count.
    let design = busy_art();
    let warped = warp_art(&design, &warp, &WarpOptions::default()).unwrap();
    assert!(
        warped.segment_count() <= design.segment_count() * 4,
        "{} nodes became {}",
        design.segment_count(),
        warped.segment_count()
    );
}

/// On a cylinder the warp is a turn, which carries every line and curve to
/// a line or curve of the same kind: the points are moved and none added.
#[test]
fn a_turn_moves_every_point_and_adds_none() {
    let design = busy_art();
    let page = design.size_mm;
    for turn in [Turn::Clockwise, Turn::Counterclockwise, Turn::Half] {
        let warp = cylinder_warp(turn);
        let warped = warp_art(&design, &warp, &WarpOptions::default()).unwrap();
        // Exactly the artwork with every defining point turned.
        let mut expected = design.map_points(|point| turn.apply(point, page));
        expected.size_mm = turn.turned(page);
        assert_eq!(warped, expected, "{turn:?}");
        assert_eq!(warped.segment_count(), design.segment_count());
    }
}

#[test]
fn the_identity_gives_the_artwork_back() {
    let design = busy_art();
    let flat = Identity::new(design.size_mm);
    assert_eq!(
        warp_art(&design, &flat, &WarpOptions::default()).unwrap(),
        design
    );
    // A cylinder that is not turned is the identity too, and says so.
    let warp = cylinder_warp(Turn::None);
    assert!(warp.is_identity());
    assert_eq!(
        warp_art(&design, &warp, &WarpOptions::default()).unwrap(),
        design
    );
    // The same warp behind a type that does not say so gives the same
    // artwork: saying so only saves the work.
    struct Quiet(RotaryWarp);
    impl Warp for Quiet {
        fn design_size(&self) -> Size {
            self.0.design_size()
        }
        fn output_size(&self) -> Size {
            self.0.output_size()
        }
        fn design_point(&self, output: Point) -> Point {
            self.0.design_point(output)
        }
        fn output_point(&self, design: Point) -> Point {
            self.0.output_point(design)
        }
    }
    assert_eq!(
        warp_art(&design, &Quiet(warp), &WarpOptions::default()).unwrap(),
        design
    );
}

/// Worked example 3 of `docs/geometry.md`: a frame round the edge of the
/// design on the cup. Its top and bottom stay straight and are drawn at
/// 57.56 and 62.66 mm; its sides bow inwards by a twentieth of a
/// millimetre, because the scale goes as one over the radius.
#[test]
fn a_frame_on_the_cup_becomes_a_trapezium_with_bowed_sides() {
    let frame =
        Contour::polygon(&[pt(0.0, 0.0), pt(60.0, 0.0), pt(60.0, 29.0), pt(0.0, 29.0)]).unwrap();
    let design = VectorArt {
        size_mm: Size::new(60.0, 29.0),
        layers: vec![layer("Frame", Operation::Score, vec![frame])],
    };
    let warp = RotaryWarp::new(WarpParts {
        design: Size::new(60.0, 29.0),
        top_radius: Mm::new(41.8),
        bottom_radius: Mm::new(38.4),
        reference_radius: Mm::new(40.1),
        along_scale: 144.0 / 145.0,
        turn: Turn::None,
    })
    .unwrap();
    let warped = warp_art(&design, &warp, &WarpOptions::default()).unwrap();
    let outline = &warped.layers[0].paths[0].contours[0];
    assert!(outline.closed);
    assert!(close(outline.start.x, 2.548_220_693_779_9, 1e-9));
    assert_eq!(outline.start.y, 0.0);

    // The top edge is a straight line to the top-right corner.
    let Segment::Line { to: top_right } = outline.segments[0] else {
        panic!("the top edge is {:?}", outline.segments[0]);
    };
    assert!(close(
        top_right.x - outline.start.x,
        57.559_808_612_440_2,
        1e-9
    ));
    assert_eq!(top_right.y, 0.0);
    // The sides are curves; the bottom edge, between them, is a line as
    // wide as the output.
    let lines: Vec<Point> = outline
        .segments
        .iter()
        .filter_map(|segment| match *segment {
            Segment::Line { to } => Some(to),
            Segment::Cubic { .. } => None,
        })
        .collect();
    assert_eq!(lines.len(), 2, "{outline:?}");
    assert!(lines[1].distance(pt(0.0, 28.8)) < 1e-9, "{:?}", lines[1]);
    let curved = outline.segments.len() - 2;
    assert!((2..=8).contains(&curved), "{curved} curves for two sides");
    // The contour ends where it began: its last side is drawn in.
    assert!(outline.end().distance(outline.start) < 1e-12);

    // Half-way down, the left side is at 31.328125 - 30 = 1.328125: the
    // middle row has a scale of exactly 1. A straight side would be at
    // 1.2741 there.
    let on_the_side = walk(outline, 400)
        .into_iter()
        .filter(|point| point.x < 10.0)
        .min_by(|a, b| (a.y - 14.4).abs().partial_cmp(&(b.y - 14.4).abs()).unwrap())
        .unwrap();
    assert!(close(on_the_side.y, 14.4, 0.05), "{on_the_side:?}");
    let expected = 31.328_125 - 30.0 * 40.1 / (41.8 - 3.4 * (on_the_side.y / 28.8));
    assert!(close(on_the_side.x, expected, 1e-3), "{on_the_side:?}");
    assert!(close(expected, 1.328, 0.01));
    assert!(deviation(&design, &warped, &warp) <= DEFAULT_TOLERANCE_MM + WALK_SLACK_MM);
}

/// Where two curves of the design met without a corner, their warped
/// pieces meet without one, and so do the pieces a curve is cut into.
#[test]
fn smooth_joins_stay_smooth() {
    let circle = art(vec![layer(
        "Circle",
        Operation::FillEngrave,
        vec![shapes::circle(pt(40.0, 50.0), 35.0)],
    )]);
    for warp in [tumbler_warp(Turn::Clockwise), steep_warp()] {
        let warped = warp_art(&circle, &warp, &WarpOptions::default()).unwrap();
        let contour = &warped.layers[0].paths[0].contours[0];
        assert!(contour.segments.len() > 4);
        let mut from = contour.start;
        let mut arriving = Vec::new();
        let mut leaving = Vec::new();
        for segment in &contour.segments {
            let Segment::Cubic { ctrl1, ctrl2, to } = *segment else {
                panic!("a circle warps to curves, not to {segment:?}");
            };
            leaving.push(ctrl1 - from);
            arriving.push(to - ctrl2);
            from = to;
        }
        let count = contour.segments.len();
        for index in 0..count {
            // The end of each piece against the start of the next, round
            // to the first again.
            let (a, b) = (arriving[index], leaving[(index + 1) % count]);
            let turn = a.cross(b) / (a.length() * b.length());
            assert!(turn.abs() < 1e-6, "a corner of {turn} at join {index}");
            assert!(a.dot(b) > 0.0, "the path doubles back at join {index}");
        }
    }
}

/// What ran clockwise still runs clockwise, so a hole is still a hole, and
/// what was closed is closed.
#[test]
fn closed_stays_closed_and_holes_stay_holes() {
    let design = busy_art();
    for (name, warp) in [
        ("tumbler", boxed(tumbler_warp(Turn::Clockwise))),
        ("steep", boxed(steep_warp())),
        ("wave", boxed(Wave)),
    ] {
        let warped = warp_art(&design, warp.as_ref(), &WarpOptions::default()).unwrap();
        for (before, after) in design.layers.iter().zip(&warped.layers) {
            for (path_before, path_after) in before.paths.iter().zip(&after.paths) {
                for (a, b) in path_before.contours.iter().zip(&path_after.contours) {
                    assert_eq!(a.closed, b.closed, "{name}");
                    if a.closed {
                        assert_eq!(
                            a.signed_area() > 0.0,
                            b.signed_area() > 0.0,
                            "{name}: a contour was turned inside out"
                        );
                        // Closed in so many words: it ends where it began,
                        // or a straight line that is truly straight in the
                        // output closes it.
                        assert!(b.signed_area().abs() > 1.0, "{name}");
                    }
                }
            }
        }
        // The badge: an outline running one way and a star cut out of it
        // running the other.
        let badge = &warped.layers[0].paths[0];
        assert!(badge.contours[0].signed_area() > 0.0, "{name}");
        assert!(badge.contours[1].signed_area() < 0.0, "{name}");
    }
}

/// A polygon given as corners is closed by a straight line it does not
/// spell out. On a taper that line bends, so the warped polygon spells it
/// out; on a cylinder it stays straight and stays unspoken.
#[test]
fn a_polygon_closed_by_a_straight_line_is_closed_by_its_warp() {
    let triangle = Contour::polygon(&[pt(10.0, 10.0), pt(70.0, 30.0), pt(25.0, 90.0)]).unwrap();
    assert_eq!(triangle.segments.len(), 2);
    assert_ne!(triangle.end(), triangle.start);
    let design = art(vec![layer(
        "Triangle",
        Operation::FillEngrave,
        vec![triangle],
    )]);

    let tapered = tumbler_warp(Turn::Clockwise);
    let warped = warp_art(&design, &tapered, &WarpOptions::default()).unwrap();
    let outline = &warped.layers[0].paths[0].contours[0];
    assert!(outline.closed);
    assert!(outline.end().distance(outline.start) < 1e-12);
    assert!(outline.segments.len() >= 3);
    assert!(deviation(&design, &warped, &tapered) <= DEFAULT_TOLERANCE_MM + WALK_SLACK_MM);

    let turned = cylinder_warp(Turn::Clockwise);
    let warped = warp_art(&design, &turned, &WarpOptions::default()).unwrap();
    let outline = &warped.layers[0].paths[0].contours[0];
    assert_eq!(outline.segments.len(), 2);
    assert_ne!(outline.end(), outline.start);
    assert!(outline.closed);
}

#[test]
fn layers_names_operations_and_open_strokes_are_kept() {
    let mut design = busy_art();
    design.layers.push(VectorLayer {
        name: "Empty".to_owned(),
        operation: Operation::Score,
        paths: Vec::new(),
    });
    let warped = warp_art(
        &design,
        &tumbler_warp(Turn::Clockwise),
        &WarpOptions::default(),
    )
    .unwrap();
    let names: Vec<&str> = warped
        .layers
        .iter()
        .map(|layer| layer.name.as_str())
        .collect();
    assert_eq!(names, ["Badge", "Lines", "Empty"]);
    assert_eq!(warped.layers[0].operation, Operation::FillEngrave);
    assert_eq!(warped.layers[1].operation, Operation::Score);
    assert!(warped.layers[2].paths.is_empty());
    for (before, after) in design.layers.iter().zip(&warped.layers) {
        assert_eq!(before.paths.len(), after.paths.len());
        for (a, b) in before.paths.iter().zip(&after.paths) {
            assert_eq!(a.contours.len(), b.contours.len());
        }
    }
    // The pen strokes are still open.
    let strokes = &warped.layers[1].paths;
    assert!(
        strokes
            .iter()
            .filter(|path| !path.contours[0].closed)
            .count()
            > 10
    );
}

/// Artwork read from a file can lie a hair outside its page. It is drawn
/// in by that hair first, so that the warp, which may stretch it, cannot
/// push it off the output page.
#[test]
fn artwork_a_hair_outside_its_page_is_still_valid_when_warped() {
    // A frame 0.9 thousandths of a millimetre too large all round: valid,
    // and then stretched by up to 1.08 on the tumbler's narrow rows.
    let hair = 0.0009;
    let frame = Contour::polygon(&[
        pt(-hair, -hair),
        pt(80.0 + hair, -hair),
        pt(80.0 + hair, 100.0 + hair),
        pt(-hair, 100.0 + hair),
    ])
    .unwrap();
    let design = art(vec![
        layer("Frame", Operation::FillEngrave, vec![frame]),
        layer(
            "Circle",
            Operation::Score,
            vec![shapes::circle(pt(40.0, 50.0), 40.0)],
        ),
    ]);
    design.validate().unwrap();
    for warp in [tumbler_warp(Turn::Clockwise), steep_warp()] {
        let warped = warp_art(&design, &warp, &WarpOptions::default()).unwrap();
        warped.validate().unwrap();
        let bounds = warped.bounds().unwrap();
        let page = warp.output_size();
        assert!(bounds.min.x >= -1e-9 && bounds.min.y >= -1e-9, "{bounds:?}");
        assert!(
            bounds.max.x <= page.width.get() + 1e-9 && bounds.max.y <= page.height.get() + 1e-9,
            "{bounds:?} on {page}"
        );
        // Nothing moved by more than the hair it was drawn in by, as the
        // warp stretches and slants it, plus the tolerance. The steeper of
        // the two warps moves a point of the output by at most 2.2 times
        // what its point of the design is moved by.
        let off = deviation(&design, &warped, &warp);
        assert!(off <= hair * 2.5 + DEFAULT_TOLERANCE_MM, "{off}");
    }
    // A coarse tolerance does not excuse leaving the page either.
    let coarse = warp_art(&design, &tumbler_warp(Turn::Clockwise), &options(0.1)).unwrap();
    coarse.validate().unwrap();
}

#[test]
fn what_cannot_be_warped_is_refused() {
    let design = busy_art();
    let warp = tumbler_warp(Turn::Clockwise);

    // A tolerance out of range.
    for tolerance in [0.0, -1.0, f64::NAN, 1e-9, 0.5] {
        let error = warp_art(&design, &warp, &options(tolerance)).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid, "{tolerance}");
        assert_eq!(error.problems()[0].field, "tolerance_mm", "{tolerance}");
    }

    // Artwork on another page than the warp's design.
    let mut other_page = design.clone();
    other_page.size_mm = Size::new(100.0, 100.0);
    let error = warp_art(&other_page, &warp, &WarpOptions::default()).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Invalid);
    assert_eq!(
        error.to_string(),
        "invalid artwork: size_mm: the artwork's page is 100 x 100 mm and the warp is for a \
         design of 80 x 100 mm"
    );
    // A page that differs by a file's rounding is the same page.
    let mut rounded = design.clone();
    rounded.size_mm = Size::new(80.000_04, 99.999_96);
    warp_art(&rounded, &warp, &WarpOptions::default()).unwrap();

    // Artwork that is not valid in itself.
    let mut open_fill = design.clone();
    open_fill.layers[0].paths[1].contours[0].closed = false;
    let error = warp_art(&open_fill, &warp, &WarpOptions::default()).unwrap_err();
    assert!(
        error.to_string().starts_with("invalid vector artwork"),
        "{error}"
    );

    // A warp with no place for part of the design.
    struct Hole;
    impl Warp for Hole {
        fn design_size(&self) -> Size {
            Size::new(80.0, 100.0)
        }
        fn output_size(&self) -> Size {
            Size::new(80.0, 100.0)
        }
        fn design_point(&self, output: Point) -> Point {
            output
        }
        fn output_point(&self, design: Point) -> Point {
            if design.y > 95.0 {
                pt(f64::NAN, f64::NAN)
            } else {
                design
            }
        }
    }
    let error = warp_art(&design, &Hole, &WarpOptions::default()).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Invalid);
    assert!(
        error
            .to_string()
            .contains("the warp has no place for the point"),
        "{error}"
    );
    assert!(error.problems()[0].field.starts_with("layers["), "{error}");

    // A warp that jumps cannot be followed, and says where.
    struct Step;
    impl Warp for Step {
        fn design_size(&self) -> Size {
            Size::new(80.0, 100.0)
        }
        fn output_size(&self) -> Size {
            Size::new(90.0, 100.0)
        }
        fn design_point(&self, output: Point) -> Point {
            output
        }
        fn output_point(&self, design: Point) -> Point {
            if design.x > 41.3 {
                pt(design.x + 10.0, design.y)
            } else {
                design
            }
        }
    }
    let error = warp_art(&design, &Step, &WarpOptions::default()).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Invalid);
    assert!(
        error
            .to_string()
            .contains("the warp is too uneven to follow near (41."),
        "{error}"
    );
}

/// The warped artwork is a file xTool Studio can be given: it passes the
/// export contract and reads back as it was written.
#[test]
fn the_warped_artwork_is_a_valid_file() {
    use ember_export::{svg, weld};
    use ember_fixtures::render::{FillRule, fill_layer};
    let design = busy_art();
    for warp in [
        tumbler_warp(Turn::Clockwise),
        tumbler_warp(Turn::Counterclockwise),
    ] {
        let warped = warp_art(&design, &warp, &WarpOptions::default()).unwrap();
        let text = svg::write(&warped).unwrap();
        let info = svg::inspect(&text).unwrap();
        // The page is the warp's output, to the file's four decimals.
        let page = warp.output_size();
        assert!(close(info.size_mm.width.get(), page.width.get(), 5e-5));
        assert!(close(info.size_mm.height.get(), page.height.get(), 5e-5));
        assert_eq!(info.layers.len(), 2);
        let back = svg::read(&text).unwrap();

        // The badge's blob overlaps its disc, so the filled layer is welded
        // on the way out (`ember_export::weld`) and comes back as other
        // outlines: it must fill what the warped badge filled, with
        // nothing covered twice.
        assert!(weld::has_overlaps(&warped.layers[0]).unwrap());
        assert!(!weld::has_overlaps(&back.layers[0]).unwrap());
        let page = |layer: &VectorLayer| VectorArt {
            size_mm: back.size_mm,
            layers: vec![layer.clone()],
        };
        let pixels_per_mm = 8.0;
        let before = fill_layer(
            &page(&warped.layers[0]),
            0,
            pixels_per_mm,
            FillRule::NonZero,
        );
        let after = fill_layer(&page(&back.layers[0]), 0, pixels_per_mm, FillRule::EvenOdd);
        let worst = before
            .unwrap()
            .as_slice()
            .iter()
            .zip(after.unwrap().as_slice())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f64::max);
        assert!(worst < 0.1, "a pixel of the badge differs by {worst}");

        // The scored lines are never welded: they come back as written,
        // still where the warp puts the design, give or take the file's
        // rounding.
        let lines = |art: &VectorArt| VectorArt {
            size_mm: art.size_mm,
            layers: vec![art.layers[1].clone()],
        };
        assert_eq!(lines(&back).segment_count(), lines(&warped).segment_count());
        let off = deviation(&lines(&design), &lines(&back), &warp);
        assert!(off <= DEFAULT_TOLERANCE_MM + 1e-4, "{off}");
    }
}

/// The same result on every run, to the last bit: a golden file made on one
/// system has to be the same on another.
#[test]
fn warping_is_repeatable() {
    let design = busy_art();
    let warp = tumbler_warp(Turn::Clockwise);
    let first = warp_art(&design, &warp, &WarpOptions::default()).unwrap();
    let second = warp_art(&design, &warp, &WarpOptions::default()).unwrap();
    assert_eq!(first, second);
}
