//! The warp, held against the machine and not against itself.
//!
//! `RotaryWarp` is two closed formulas that are each other's inverse, so a
//! round trip proves only that they agree with each other. This test asks
//! the other question: does a point of the design, drawn where the warp says
//! and then engraved as the rotary engraves, land on the object where the
//! design meant it to?
//!
//! Both halves are worked out here from first principles, in three
//! dimensions, sharing nothing with the warp's own code
//! (`docs/geometry.md`, sections 5, 6 and 8):
//!
//! - **what the design means**: its rows lie on circles round the object,
//!   and along a row a distance in the design is that distance round the
//!   surface;
//! - **what the machine does**: the head travels level along the object
//!   while the top line of the object slopes by the tilt, and the rotary
//!   turns the object through the canvas distance divided by the reference
//!   radius.

// This file models the machine with the platform's own trigonometry, on
// purpose: it shares nothing with the code it checks, and compares within a
// tolerance far wider than the last bits in which platforms differ.
#![allow(clippy::disallowed_methods)]

use ember_core::geometry::Size;
use ember_core::machine::{LaserKind, MachineProfile, RotaryMode};
use ember_core::object::ObjectShape;
use ember_core::units::Mm;
use ember_core::vector::Point;
use ember_core::warp::Warp;
use ember_geom::rotary::{RotaryPlan, RotarySetup};
use ember_geom::support::RollerCradle;
use ember_geom::surface::Surface;
use ember_geom::turn::Turn;

/// A point in space, in the object's own frame: `z` runs down its axis from
/// the top edge, and the centre line of the design is at the angle 0.
#[derive(Debug, Clone, Copy)]
struct Space {
    x: f64,
    y: f64,
    z: f64,
}

impl Space {
    fn distance(self, other: Space) -> f64 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2) + (self.z - other.z).powi(2))
            .sqrt()
    }
}

/// The object and the job, as the two models need them.
struct Scene {
    surface: Surface,
    /// How far the top row of the design is down the object's side.
    offset: f64,
    design: Size,
    plan: RotaryPlan,
}

impl Scene {
    fn new(setup: &RotarySetup) -> Self {
        let plan = setup
            .plan(&MachineProfile::default(), LaserKind::BlueDiode)
            .unwrap();
        Self {
            surface: Surface::of(&setup.object).unwrap(),
            offset: setup.offset_from_top_mm.map_or(0.0, Mm::get),
            design: setup.design_size_mm,
            plan,
        }
    }

    /// The point of the object's surface `down` its side from the top edge
    /// and `angle` round it from the design's centre line.
    fn on_surface(&self, down: f64, angle: f64) -> Space {
        let radius = self.surface.radius_at(Mm::new(down)).get();
        Space {
            x: radius * angle.cos(),
            y: radius * angle.sin(),
            // Down the side by `down` is down the axis by its cosine.
            z: down * self.surface.cos_half_angle(),
        }
    }

    /// Where the design means the point `(x, y)` to be: on the circle `y`
    /// below its top row, as far round from the centre line as `x` is from
    /// the design's centre, measured on the surface.
    fn meant(&self, design: Point) -> Space {
        let down = self.offset + design.y;
        let radius = self.surface.radius_at(Mm::new(down)).get();
        let round = design.x - self.design.width.get() / 2.0;
        self.on_surface(down, round / radius)
    }

    /// Where the machine engraves the point `output` of the file.
    fn engraved(&self, output: Point) -> Space {
        let report = self.plan.report();
        let page = report.output.size_mm;
        // The file lies along the rotary: its `x` is the head's travel and
        // its `y` is the turning. Which end of the file is the top of the
        // design, and which way round the turning runs, follow from the end
        // of the rotary the object's top is at.
        let (travel, turning) = match report.output.turn {
            // Top at the right: the head moves leftwards from the top row,
            // and what is to the right on the upright object is downwards
            // on the canvas.
            Turn::Clockwise => (
                page.width.get() - output.x,
                output.y - page.height.get() / 2.0,
            ),
            // Top at the left: the other way on both counts.
            Turn::Counterclockwise => (output.x, page.height.get() / 2.0 - output.y),
            other => panic!("the machine model has no rotary lying {other:?}"),
        };
        // The head travels level; the top line of the object slopes by the
        // tilt, so the head covers more of it than it travels.
        let tilt = report.tilt.surface_tilt_deg.to_radians();
        let down = self.offset + travel / tilt.cos();
        // The rotary turns the object through the canvas distance over the
        // reference radius, whatever the object's own radius there.
        let reference = report.reference.diameter_mm.get() / 2.0;
        self.on_surface(down, turning / reference)
    }
}

fn tumbler() -> ObjectShape {
    ObjectShape::Tapered {
        top_diameter_mm: Mm::new(88.0),
        bottom_diameter_mm: Mm::new(70.0),
        height_mm: Mm::new(150.0),
    }
}

fn flared() -> ObjectShape {
    ObjectShape::Tapered {
        top_diameter_mm: Mm::new(60.0),
        bottom_diameter_mm: Mm::new(84.0),
        height_mm: Mm::new(110.0),
    }
}

fn pint() -> ObjectShape {
    // A steep one: 15 degrees of half-angle.
    ObjectShape::Tapered {
        top_diameter_mm: Mm::new(90.0),
        bottom_diameter_mm: Mm::new(46.0),
        height_mm: Mm::new(82.0),
    }
}

/// Every way a tapered object can be set up, on both modes and both ends.
fn setups() -> Vec<(String, RotarySetup)> {
    let cradle = RollerCradle::new(Mm::new(20.0), Mm::new(50.0)).unwrap();
    let mut list = Vec::new();
    for (name, object, size, offset) in [
        ("tumbler", tumbler(), Size::new(80.0, 100.0), 25.0),
        ("flared", flared(), Size::new(70.0, 60.0), 12.0),
        ("pint", pint(), Size::new(40.0, 50.0), 8.0),
    ] {
        for turn in [Turn::Clockwise, Turn::Counterclockwise] {
            let base = |mode| {
                let mut setup = RotarySetup::new(object, mode, size, turn);
                setup.offset_from_top_mm = Some(Mm::new(offset));
                setup
            };
            let mut variants = vec![
                ("chuck", base(RotaryMode::Chuck)),
                ("rollers", base(RotaryMode::Roller)),
            ];
            let mut levelled = base(RotaryMode::Chuck);
            levelled.levelled = true;
            variants.push(("chuck, levelled", levelled));
            let mut given = base(RotaryMode::Chuck);
            given.reference_diameter_mm = Some(Mm::new(75.0));
            variants.push(("chuck, 75 mm typed in", given));
            let mut measured = base(RotaryMode::Roller);
            measured.roller_cradle = Some(cradle);
            variants.push(("rollers, measured", measured));
            let mut raised = base(RotaryMode::Roller);
            raised.levelled = true;
            variants.push(("rollers, levelled", raised));
            for (how, setup) in variants {
                list.push((format!("{name}, {how}, {turn:?}"), setup));
            }
        }
    }
    // And cylinders, which the machine engraves without any correction.
    for mode in [RotaryMode::Chuck, RotaryMode::Roller] {
        for turn in [Turn::Clockwise, Turn::Counterclockwise] {
            let cylinder = ObjectShape::Cylinder {
                diameter_mm: Mm::new(88.0),
            };
            list.push((
                format!("cylinder, {mode}, {turn:?}"),
                RotarySetup::new(cylinder, mode, Size::new(100.0, 60.0), turn),
            ));
        }
    }
    list
}

fn grid(size: Size, steps: u32) -> impl Iterator<Item = Point> {
    let (w, h) = (size.width.get(), size.height.get());
    (0..=steps).flat_map(move |row| {
        (0..=steps).map(move |column| {
            Point::new(
                w * f64::from(column) / f64::from(steps),
                h * f64::from(row) / f64::from(steps),
            )
        })
    })
}

/// Vector artwork goes from the design to the file: every point of the
/// design, drawn where the warp says, is engraved where the design meant.
#[test]
fn what_is_drawn_is_engraved_where_the_design_meant_it() {
    let setups = setups();
    assert_eq!(setups.len(), 40);
    for (name, setup) in &setups {
        let scene = Scene::new(setup);
        let warp = scene.plan.warp();
        let mut worst: f64 = 0.0;
        for point in grid(scene.design, 24) {
            let drawn = warp.output_point(point);
            worst = worst.max(scene.meant(point).distance(scene.engraved(drawn)));
        }
        assert!(worst < 1e-9, "{name}: off by {worst} mm on the object");
    }
}

/// A raster goes the other way: for every pixel of the file, the point of
/// the design the warp says to sample is the point that pixel engraves.
#[test]
fn what_a_pixel_samples_is_what_it_engraves() {
    for (name, setup) in &setups() {
        let scene = Scene::new(setup);
        let warp = scene.plan.warp();
        let mut worst: f64 = 0.0;
        for pixel in grid(warp.output_size(), 24) {
            let sampled = warp.design_point(pixel);
            worst = worst.max(scene.meant(sampled).distance(scene.engraved(pixel)));
        }
        assert!(worst < 1e-9, "{name}: off by {worst} mm on the object");
    }
}

/// The check has teeth: engraved without the correction, the same design
/// misses by millimetres, and by the amount `docs/geometry.md` works out.
#[test]
fn without_the_correction_the_engraving_is_off_by_what_the_derivation_says() {
    let mut setup = RotarySetup::new(
        tumbler(),
        RotaryMode::Chuck,
        Size::new(80.0, 100.0),
        Turn::Clockwise,
    );
    setup.offset_from_top_mm = Some(Mm::new(25.0));
    let scene = Scene::new(&setup);
    let page = scene.plan.report().output.size_mm;

    // The design turned onto its side and nothing else: its top-left
    // corner goes to the top-right of the file, centred in its height.
    let uncorrected = |design: Point| {
        Point::new(
            page.width.get() - design.y,
            page.height.get() / 2.0 + (design.x - 40.0),
        )
    };
    // The top-left corner of the design: 40 mm from the centre line, on the
    // top row, whose diameter is 85.0054 mm against the 79.0162 mm typed
    // in. The rotary turns it as if it were on the narrower circle, so it
    // lands 40 x 85.0054 / 79.0162 = 43.032 mm round from the centre line:
    // 3.03 mm too far.
    let corner = Point::new(0.0, 0.0);
    let miss = scene
        .meant(corner)
        .distance(scene.engraved(uncorrected(corner)));
    assert!((miss - 3.03).abs() < 0.01, "{miss}");
    // The bottom row is stretched the other way and also shifted, because
    // the head covers 100 / cos(3.43 degrees) = 100.18 mm of the side in
    // 100 mm of travel.
    let bottom = Point::new(0.0, 100.0);
    let miss = scene
        .meant(bottom)
        .distance(scene.engraved(uncorrected(bottom)));
    assert!(miss > 3.0, "{miss}");
    // With the correction, both are where they were meant to be.
    let warp = scene.plan.warp();
    for point in [corner, bottom] {
        let miss = scene
            .meant(point)
            .distance(scene.engraved(warp.output_point(point)));
        assert!(miss < 1e-9, "{miss}");
    }
}

/// The correction keeps what brief section 4.4 asks it to keep: every row
/// of the design engraves at its true width, and the design's centre line
/// at its true length.
#[test]
fn widths_are_true_on_every_row_and_lengths_on_the_centre_line() {
    for (name, setup) in &setups() {
        let scene = Scene::new(setup);
        let warp = scene.plan.warp();
        let (w, h) = (scene.design.width.get(), scene.design.height.get());
        // Walk along rows and down the centre line in small steps, summing
        // the distances between the engraved points.
        let walk = |from: Point, to: Point| -> f64 {
            let steps = 4000;
            let mut length = 0.0;
            let mut previous = scene.engraved(warp.output_point(from));
            for step in 1..=steps {
                let t = f64::from(step) / f64::from(steps);
                let next = scene.engraved(warp.output_point(from.lerp(to, t)));
                length += previous.distance(next);
                previous = next;
            }
            length
        };
        for row in [0.0, h / 3.0, h] {
            let engraved = walk(Point::new(0.0, row), Point::new(w, row));
            // A chord of each small arc is shorter than the arc by a hair.
            assert!(
                (engraved - w).abs() < 1e-4,
                "{name}: the row {row} mm down engraves {engraved} mm wide, not {w}"
            );
        }
        let centre = walk(Point::new(w / 2.0, 0.0), Point::new(w / 2.0, h));
        assert!(
            (centre - h).abs() < 1e-6,
            "{name}: the centre line engraves {centre} mm long, not {h}"
        );
    }
}
