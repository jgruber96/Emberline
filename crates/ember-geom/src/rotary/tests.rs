//! Tests of the rotary plan, against the worked examples of
//! `docs/geometry.md`.

use super::*;
use ember_core::error::ErrorKind;
use ember_core::vector::Point;
use ember_core::warp::Warp;

use crate::notice::Severity;

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

/// The tumbler of worked examples 2, 4 and 5.
fn tumbler() -> ObjectShape {
    ObjectShape::Tapered {
        top_diameter_mm: Mm::new(88.0),
        bottom_diameter_mm: Mm::new(70.0),
        height_mm: Mm::new(150.0),
    }
}

/// The cup of worked example 3, whose figures are exact.
fn cup() -> ObjectShape {
    ObjectShape::Tapered {
        top_diameter_mm: Mm::new(87.0),
        bottom_diameter_mm: Mm::new(70.0),
        height_mm: Mm::new(72.0),
    }
}

fn cylinder(diameter: f64) -> ObjectShape {
    ObjectShape::Cylinder {
        diameter_mm: Mm::new(diameter),
    }
}

/// The design of worked example 2: 80 by 100 mm, 25 mm below the top of
/// the tumbler, its top towards the right of the rotary.
fn on_the_tumbler(mode: RotaryMode) -> RotarySetup {
    let mut setup = RotarySetup::new(tumbler(), mode, Size::new(80.0, 100.0), Turn::Clockwise);
    setup.offset_from_top_mm = Some(Mm::new(25.0));
    setup
}

fn on_a_cylinder(mode: RotaryMode, width: f64, height: f64) -> RotarySetup {
    RotarySetup::new(
        cylinder(88.0),
        mode,
        Size::new(width, height),
        Turn::Clockwise,
    )
}

fn plan(setup: &RotarySetup) -> RotaryPlan {
    setup
        .plan(&MachineProfile::default(), LaserKind::BlueDiode)
        .unwrap()
}

fn codes(report: &RotaryReport) -> Vec<&'static str> {
    report.notices.iter().map(|notice| notice.code).collect()
}

fn find<'a>(report: &'a RotaryReport, code: &str) -> &'a Notice {
    report
        .notices
        .iter()
        .find(|notice| notice.code == code)
        .unwrap_or_else(|| panic!("no `{code}` among {:?}", codes(report)))
}

fn invalid_fields(setup: &RotarySetup) -> Vec<String> {
    let error = setup
        .plan(&MachineProfile::default(), LaserKind::BlueDiode)
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Invalid, "{error}");
    assert!(
        error.to_string().starts_with("invalid rotary setup: "),
        "{error}"
    );
    error
        .problems()
        .iter()
        .map(|problem| problem.field.clone())
        .collect()
}

/// Worked examples 2 and 4 of `docs/geometry.md`, figure for figure.
#[test]
fn the_tumbler_in_the_chuck() {
    let plan = plan(&on_the_tumbler(RotaryMode::Chuck));
    let report = plan.report();
    assert!(report.is_ok());
    report.require_ok().unwrap();
    assert_eq!(report.mode, RotaryMode::Chuck);

    assert!(report.shape.tapered);
    assert!(close(
        report.shape.half_angle_deg,
        3.433_630_362_450_52,
        1e-9
    ));
    assert!(close(
        report.shape.side_length_mm.unwrap().get(),
        150.269_757_436_418,
        1e-9
    ));

    // The three rows: how far down the side, the diameter there, the
    // scale, the width drawn, and the spacing of the laser's lines.
    let rows = [
        (
            &report.rows.top,
            25.0,
            85.005_385_463_602_7,
            0.929_542_945_542_443,
            74.363_435_643_395_4,
            1.075_797_524_789_39,
        ),
        (
            &report.rows.middle,
            75.0,
            79.016_156_390_808_0,
            1.0,
            80.0,
            1.0,
        ),
        (
            &report.rows.bottom,
            125.0,
            73.026_927_318_013_3,
            1.082_013_981_592_20,
            86.561_118_527_376_2,
            0.924_202_475_210_609,
        ),
    ];
    for (row, down, diameter, scale, drawn, spacing) in rows {
        assert_eq!(row.distance_from_top_mm, Some(Mm::new(down)));
        assert!(close(row.diameter_mm.get(), diameter, 1e-9), "{row:?}");
        assert!(close(row.scale, scale, 1e-12), "{row:?}");
        assert!(close(row.drawn_width_mm.get(), drawn, 1e-9), "{row:?}");
        assert!(close(row.line_spacing, spacing, 1e-12), "{row:?}");
    }
    // The middle row is the reference, exactly.
    assert_eq!(report.rows.middle.scale, 1.0);

    // The figure to type into the control software.
    assert!(close(
        report.reference.diameter_mm.get(),
        79.016_156_390_808_0,
        1e-9
    ));
    assert!(close(
        report.reference.circumference_mm.get(),
        248.236_576_432_265,
        1e-9
    ));
    assert_eq!(report.reference.basis, ReferenceBasis::DesignMiddle);
    assert!(report.reference.enter_in_software);

    // Most of the way round on the bottom row, the narrowest.
    assert!(close(report.wrap.most.percent, 34.870_412_640_820_4, 1e-9));
    assert!(close(report.wrap.most.degrees, 125.533_485_506_953, 1e-9));
    assert!(close(report.wrap.least.percent, 29.956_679_516_036_9, 1e-9));
    assert!(!report.wrap.over_limit && !report.wrap.meets_itself);
    assert_eq!(report.handle, None);

    // In the chuck the axis is level and the surface leans by the
    // half-angle; over the tapered section it drops by the difference of
    // the radii.
    assert_eq!(report.tilt.basis, TiltBasis::ChuckAxisLevel);
    assert!(!report.tilt.level);
    assert_eq!(report.tilt.axis_tilt_deg, 0.0);
    assert!(close(
        report.tilt.surface_tilt_deg,
        3.433_630_362_450_52,
        1e-9
    ));
    assert!(close(report.tilt.drop_mm.get(), 9.0, 1e-9));
    assert!(close(
        report.tilt.level_underside_rise_mm.get(),
        17.967_687_218_384_0,
        1e-9
    ));
    assert!(close(report.tilt.along_scale, 0.998_204_845_465_779, 1e-12));

    // The focus drifts by 5.99 mm over the design: more than 4 mm.
    assert!(close(
        report.focus.span_mm.get(),
        5.989_229_072_794_67,
        1e-9
    ));
    assert!(close(
        report.focus.error_mm.get(),
        2.994_614_536_397_34,
        1e-9
    ));
    assert_eq!(report.focus.depth_of_focus_mm, Mm::new(4.0));
    assert!(report.focus.depth_of_focus_source.contains("455 nm"));
    assert!(report.focus.exceeds);

    // The file: the design on its side, its top to the right.
    let output = &report.output;
    assert!(close(
        output.size_mm.width.get(),
        99.820_484_546_577_9,
        1e-9
    ));
    assert!(close(
        output.size_mm.height.get(),
        86.561_118_527_376_2,
        1e-9
    ));
    assert!(close(
        output.upright_size_mm.width.get(),
        86.561_118_527_376_2,
        1e-9
    ));
    assert!(close(
        output.upright_size_mm.height.get(),
        99.820_484_546_577_9,
        1e-9
    ));
    assert_eq!(output.turn, Turn::Clockwise);
    assert_eq!(output.top_points, Heading::Right);
    assert_eq!(output.around, Axis::Y);

    // And the warp is the one of the worked example.
    let warp = plan.warp();
    assert_eq!(warp.output_size(), output.size_mm);
    assert_eq!(warp.design_size(), Size::new(80.0, 100.0));
    let point = warp.output_point(Point::new(10.0, 30.0));
    assert!(
        point.distance(Point::new(69.874_339_182_604_5, 14.163_363_801_621_5)) < 1e-9,
        "{point:?}"
    );

    assert_eq!(
        codes(report),
        [
            "enter_diameter",
            "focus_exceeds",
            "line_spacing_varies",
            "canvas_axis_inferred"
        ]
    );
    let enter = find(report, "enter_diameter");
    assert_eq!(enter.severity, Severity::Note);
    assert!(
        enter.message.contains("79.02 mm (perimeter 248.24 mm)"),
        "{}",
        enter.message
    );
    let focus = find(report, "focus_exceeds");
    assert_eq!(focus.severity, Severity::Warning);
    assert!(
        focus.message.contains("slopes by 3.43°"),
        "{}",
        focus.message
    );
    assert!(focus.message.contains("5.99 mm"), "{}", focus.message);
    assert!(
        focus.message.contains("tilt the chuck by 3.43°"),
        "{}",
        focus.message
    );
    let spacing = find(report, "line_spacing_varies");
    assert!(
        spacing.message.contains("from 0.924 to 1.076 times"),
        "{}",
        spacing.message
    );
    let canvas = find(report, "canvas_axis_inferred");
    assert!(
        canvas.message.contains("top of the design to the right"),
        "{}",
        canvas.message
    );
}

/// Section 9: the same tumbler with a design 50 mm tall keeps its focus,
/// and is told where to set it.
#[test]
fn a_shorter_design_keeps_its_focus() {
    let mut setup = on_the_tumbler(RotaryMode::Chuck);
    setup.design_size_mm = Size::new(80.0, 50.0);
    let plan = plan(&setup);
    let report = plan.report();
    assert!(close(
        report.focus.span_mm.get(),
        2.994_614_536_397_34,
        1e-9
    ));
    assert!(!report.focus.exceeds);
    assert_eq!(
        codes(report),
        [
            "enter_diameter",
            "not_level",
            "line_spacing_varies",
            "canvas_axis_inferred"
        ]
    );
    let level = find(report, "not_level");
    assert_eq!(level.severity, Severity::Note);
    assert!(
        level.message.contains("Set the focus at the middle"),
        "{}",
        level.message
    );
    // The reference has moved up with the middle of the design.
    assert!(close(
        report.reference.diameter_mm.get(),
        82.010_770_927_205_3,
        1e-9
    ));
}

/// Worked example 3: every figure comes out exactly.
#[test]
fn the_cup_whose_figures_are_exact() {
    let mut setup = RotarySetup::new(cup(), RotaryMode::Chuck, Size::new(60.0, 29.0), Turn::None);
    setup.offset_from_top_mm = Some(Mm::new(14.5));
    let plan = plan(&setup);
    let report = plan.report();
    assert!(close(
        report.shape.side_length_mm.unwrap().get(),
        72.5,
        1e-12
    ));
    for (row, diameter, scale) in [
        (&report.rows.top, 83.6, 401.0 / 418.0),
        (&report.rows.middle, 80.2, 1.0),
        (&report.rows.bottom, 76.8, 401.0 / 384.0),
    ] {
        assert!(close(row.diameter_mm.get(), diameter, 1e-12), "{row:?}");
        assert!(close(row.scale, scale, 1e-14), "{row:?}");
    }
    assert!(close(report.reference.diameter_mm.get(), 80.2, 1e-12));
    assert!(close(
        report.rows.top.drawn_width_mm.get(),
        57.559_808_612_440_2,
        1e-11
    ));
    let upright = report.output.upright_size_mm;
    assert!(close(upright.width.get(), 62.656_25, 1e-11));
    assert!(close(upright.height.get(), 28.8, 1e-12));
    // The focus drifts by 29 x 17/145 = 3.4 mm: within the blue module's
    // 4 mm, beyond the infrared module's 1 mm.
    assert!(close(report.focus.span_mm.get(), 3.4, 1e-12));
    assert!(!report.focus.exceeds);
    let infrared = setup
        .plan(&MachineProfile::default(), LaserKind::Infrared)
        .unwrap();
    assert_eq!(infrared.report().focus.depth_of_focus_mm, Mm::new(1.0));
    assert!(infrared.report().focus.exceeds);
    // The top-left corner of the design.
    let corner = plan.warp().output_point(Point::new(0.0, 0.0));
    assert!(close(corner.x, 2.548_220_693_779_9, 1e-11), "{corner:?}");
    assert_eq!(corner.y, 0.0);
}

#[test]
fn a_levelled_tumbler_has_no_tilt_and_keeps_its_focus() {
    let mut setup = on_the_tumbler(RotaryMode::Chuck);
    setup.levelled = true;
    let plan = plan(&setup);
    let report = plan.report();
    assert_eq!(report.tilt.basis, TiltBasis::Levelled);
    assert!(report.tilt.level);
    assert_eq!(report.tilt.surface_tilt_deg, 0.0);
    assert_eq!(report.tilt.drop_mm, Mm::ZERO);
    assert_eq!(report.tilt.along_scale, 1.0);
    assert_eq!(report.focus.span_mm, Mm::ZERO);
    assert!(!report.focus.exceeds);
    // The length along the object is drawn at its full size; the width is
    // corrected as before.
    assert_eq!(report.output.upright_size_mm.height, Mm::new(100.0));
    assert!(close(
        report.output.upright_size_mm.width.get(),
        86.561_118_527_376_2,
        1e-9
    ));
    assert_eq!(
        codes(report),
        [
            "enter_diameter",
            "line_spacing_varies",
            "canvas_axis_inferred"
        ]
    );
    // Levelling does not change which diameter is typed in.
    assert_eq!(report.reference.basis, ReferenceBasis::DesignMiddle);
}

/// Worked example 4: the tumbler on rollers that have not been measured is
/// reckoned as on a flat surface, the least it can tilt.
#[test]
fn the_tumbler_on_unmeasured_rollers() {
    let plan = plan(&on_the_tumbler(RotaryMode::Roller));
    let report = plan.report();
    assert!(report.is_ok());
    assert_eq!(report.tilt.basis, TiltBasis::FlatSurface);
    assert!(close(report.tilt.axis_tilt_deg, 3.433_630_362_450_52, 1e-9));
    assert!(close(
        report.tilt.surface_tilt_deg,
        6.867_260_724_901_04,
        1e-9
    ));
    assert!(close(report.tilt.drop_mm.get(), 17.967_687_218_384_0, 1e-9));
    assert!(close(
        report.output.upright_size_mm.height.get(),
        99.282_582_702_271_8,
        1e-9
    ));
    assert!(close(
        report.focus.span_mm.get(),
        11.956_954_962_136_3,
        1e-9
    ));
    assert!(report.focus.exceeds);

    // Driven where an even pressure along its side would balance: the root
    // mean square of 44 and 35.
    assert_eq!(report.reference.basis, ReferenceBasis::RestingLength);
    assert!(close(
        report.reference.diameter_mm.get(),
        2.0 * 39.755_502_763_768_4,
        1e-9
    ));
    assert!(!report.reference.enter_in_software);
    let reference = report.reference.diameter_mm.get();
    assert!(close(
        report.rows.top.scale,
        reference / 85.005_385_463_602_7,
        1e-12
    ));

    assert_eq!(
        codes(report),
        [
            "roller_drive_estimated",
            "tilt_is_least",
            "focus_exceeds",
            "line_spacing_varies",
            "canvas_axis_inferred"
        ]
    );
    assert_eq!(
        find(report, "roller_drive_estimated").severity,
        Severity::Warning
    );
    let focus = find(report, "focus_exceeds");
    assert!(
        focus
            .message
            .contains("raise the narrow end by about 17.97 mm"),
        "{}",
        focus.message
    );
}

/// Worked example 4, with rollers 20 mm across and 50 mm apart.
#[test]
fn the_tumbler_on_measured_rollers() {
    let mut setup = on_the_tumbler(RotaryMode::Roller);
    setup.roller_cradle = Some(RollerCradle::new(Mm::new(20.0), Mm::new(50.0)).unwrap());
    let plan = plan(&setup);
    let report = plan.report();
    assert_eq!(report.tilt.basis, TiltBasis::Rollers);
    assert!(close(report.tilt.axis_tilt_deg, 3.994_006_357_143_11, 1e-9));
    assert!(close(
        report.tilt.surface_tilt_deg,
        7.427_636_719_593_63,
        1e-9
    ));
    assert!(close(report.tilt.drop_mm.get(), 19.425_959_984_843_0, 1e-9));
    assert!(close(
        report.tilt.level_underside_rise_mm.get(),
        17.967_687_218_384_0,
        1e-9
    ));
    // Measured rollers: no word about the figure being the least.
    assert_eq!(
        codes(report),
        [
            "roller_drive_estimated",
            "focus_exceeds",
            "line_spacing_varies",
            "canvas_axis_inferred"
        ]
    );
}

#[test]
fn a_levelled_tumbler_on_rollers_is_driven_at_its_wide_end() {
    let mut setup = on_the_tumbler(RotaryMode::Roller);
    setup.levelled = true;
    let plan = plan(&setup);
    let report = plan.report();
    assert_eq!(report.reference.basis, ReferenceBasis::WideEnd);
    assert_eq!(report.reference.diameter_mm, Mm::new(88.0));
    assert!(!report.reference.enter_in_software);
    assert!(report.tilt.level);
    // Every row under the design is narrower than the drive, so every row
    // is drawn wider than it engraves.
    assert!(report.rows.top.scale > 1.0 && report.rows.bottom.scale > report.rows.top.scale);
    assert_eq!(
        codes(report),
        [
            "roller_drive_wide_end",
            "line_spacing_varies",
            "canvas_axis_inferred"
        ]
    );
    assert_eq!(
        find(report, "roller_drive_wide_end").severity,
        Severity::Note
    );
}

/// A flared tumbler, wider at its bottom, is the same sum the other way
/// up: its widest row is the bottom one.
#[test]
fn a_flared_tumbler_is_widest_at_its_bottom() {
    let mut setup = RotarySetup::new(
        ObjectShape::Tapered {
            top_diameter_mm: Mm::new(70.0),
            bottom_diameter_mm: Mm::new(88.0),
            height_mm: Mm::new(150.0),
        },
        RotaryMode::Chuck,
        Size::new(80.0, 100.0),
        Turn::Counterclockwise,
    );
    // The same rows of the same cone as worked example 2, counted from its
    // other end.
    setup.offset_from_top_mm = Some(Mm::new(150.269_757_436_418 - 125.0));
    let plan = plan(&setup);
    let report = plan.report();
    assert!(close(
        report.rows.top.diameter_mm.get(),
        73.026_927_318_013_3,
        1e-9
    ));
    assert!(close(
        report.rows.bottom.diameter_mm.get(),
        85.005_385_463_602_7,
        1e-9
    ));
    assert!(close(
        report.reference.diameter_mm.get(),
        79.016_156_390_808_0,
        1e-9
    ));
    assert!(close(report.rows.top.scale, 1.082_013_981_592_20, 1e-11));
    assert!(close(report.wrap.most.percent, 34.870_412_640_820_4, 1e-9));
    assert!(close(
        report.output.upright_size_mm.width.get(),
        86.561_118_527_376_2,
        1e-9
    ));
    assert_eq!(report.output.top_points, Heading::Left);
    assert!(close(
        report.tilt.surface_tilt_deg,
        3.433_630_362_450_52,
        1e-9
    ));
}

#[test]
fn a_cylinder_in_the_chuck_is_only_turned() {
    let setup = on_a_cylinder(RotaryMode::Chuck, 100.0, 60.0);
    let plan = plan(&setup);
    let report = plan.report();
    assert!(report.is_ok());
    assert!(!report.shape.tapered);
    assert_eq!(report.shape.half_angle_deg, 0.0);
    assert_eq!(report.shape.side_length_mm, None);
    for row in [&report.rows.top, &report.rows.middle, &report.rows.bottom] {
        assert_eq!(row.distance_from_top_mm, None);
        assert_eq!(row.diameter_mm, Mm::new(88.0));
        assert_eq!(row.scale, 1.0);
        assert_eq!(row.drawn_width_mm, Mm::new(100.0));
        assert_eq!(row.line_spacing, 1.0);
    }
    assert_eq!(report.reference.basis, ReferenceBasis::Cylinder);
    assert_eq!(report.reference.diameter_mm, Mm::new(88.0));
    assert!(report.reference.enter_in_software);
    // Worked example 1.
    assert!(close(report.wrap.most.percent, 36.171_577_975_430_8, 1e-9));
    assert!(close(report.wrap.most.degrees, 130.217_680_711_551, 1e-9));
    assert_eq!(report.tilt.basis, TiltBasis::Cylinder);
    assert!(report.tilt.level);
    assert_eq!(report.focus.span_mm, Mm::ZERO);
    assert_eq!(report.output.size_mm, Size::new(60.0, 100.0));
    assert_eq!(report.output.upright_size_mm, Size::new(100.0, 60.0));
    assert_eq!(codes(report), ["enter_diameter", "canvas_axis_inferred"]);
    assert!(
        find(report, "enter_diameter")
            .message
            .contains("88 mm (perimeter 276.46 mm): the cylinder's diameter"),
    );

    // Nothing is corrected: every point is turned and nothing else.
    let warp = plan.warp();
    let page = Size::new(100.0, 60.0);
    for point in [
        Point::new(0.1, 0.2),
        Point::new(33.3, 59.99),
        Point::new(100.0, 60.0),
    ] {
        assert_eq!(warp.output_point(point), Turn::Clockwise.apply(point, page));
    }
}

#[test]
fn a_cylinder_on_the_rollers_needs_no_diameter() {
    let rollers = plan(&on_a_cylinder(RotaryMode::Roller, 100.0, 60.0));
    let report = rollers.report();
    assert!(!report.reference.enter_in_software);
    assert_eq!(report.reference.basis, ReferenceBasis::Cylinder);
    assert_eq!(codes(report), ["canvas_axis_inferred"]);
    assert!(report.tilt.level);
    // Levelled or not is all one to a cylinder.
    let mut levelled = on_a_cylinder(RotaryMode::Roller, 100.0, 60.0);
    levelled.levelled = true;
    let levelled = plan(&levelled);
    assert_eq!(levelled.report().tilt.basis, TiltBasis::Cylinder);
    assert_eq!(levelled.warp(), rollers.warp());
}

/// Worked example 1: 120 mm on an 88 mm cylinder is 43.4 percent of the
/// way round, past the limit of 40.
#[test]
fn a_wide_design_is_warned_of_and_one_that_meets_itself_is_refused() {
    let wide = plan(&on_a_cylinder(RotaryMode::Roller, 120.0, 60.0));
    let report = wide.report();
    assert!(report.wrap.over_limit);
    assert!(report.is_ok(), "a warning does not stop the job");
    assert_eq!(codes(report), ["wrap_over_limit", "canvas_axis_inferred"]);
    let warning = find(report, "wrap_over_limit");
    assert_eq!(warning.severity, Severity::Warning);
    assert!(
        warning
            .message
            .contains("covers 43.4 percent of the way round (156.26°)"),
        "{}",
        warning.message
    );
    assert!(
        warning.message.contains("within the limit is 110.58 mm"),
        "{}",
        warning.message
    );

    // With the limit raised, the same design passes.
    let mut allowed = on_a_cylinder(RotaryMode::Roller, 120.0, 60.0);
    allowed.max_wrap_percent = 50.0;
    assert_eq!(codes(plan(&allowed).report()), ["canvas_axis_inferred"]);

    // 280 mm is more than the 276.46 mm round the cylinder.
    let round = plan(&on_a_cylinder(RotaryMode::Roller, 280.0, 60.0));
    let report = round.report();
    assert!(report.wrap.meets_itself);
    assert!(!report.is_ok());
    assert_eq!(codes(report), ["wraps_onto_itself", "canvas_axis_inferred"]);
    let error = report.require_ok().unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Invalid);
    assert_eq!(error.problems().len(), 1);
    assert_eq!(error.problems()[0].field, "wraps_onto_itself");
}

#[test]
fn a_design_that_reaches_the_handle_is_refused() {
    let mut setup = on_a_cylinder(RotaryMode::Chuck, 100.0, 60.0);
    setup.handle = Some(HandleZone::opposite(Mm::new(40.0)).unwrap());
    let clear = plan(&setup);
    let handle = clear.report().handle.unwrap();
    assert!(handle.clear);
    assert!(close(handle.clearance_mm.get(), 68.230_076_757_950_9, 1e-9));
    assert!(clear.report().is_ok());

    // 240 mm is wider than the 236.46 mm that stays off the strip.
    setup.design_size_mm = Size::new(240.0, 60.0);
    setup.max_wrap_percent = 100.0;
    let overlapping = plan(&setup);
    let report = overlapping.report();
    assert!(!report.handle.unwrap().clear);
    assert!(!report.is_ok());
    assert_eq!(
        codes(report),
        ["handle_overlap", "enter_diameter", "canvas_axis_inferred"]
    );
    let problem = find(report, "handle_overlap");
    assert_eq!(problem.severity, Severity::Problem);
    assert!(
        problem.message.contains("reaches 1.77 mm into the strip"),
        "{}",
        problem.message
    );
    assert!(
        problem.message.contains("stays off it is 236.46 mm"),
        "{}",
        problem.message
    );
}

/// On a taper the handle is checked on the narrowest row, where the same
/// width is the largest angle.
#[test]
fn a_handle_on_a_tumbler_is_checked_on_its_narrowest_row() {
    let mut setup = on_the_tumbler(RotaryMode::Chuck);
    setup.handle = Some(HandleZone::opposite(Mm::new(40.0)).unwrap());
    let plan = plan(&setup);
    let handle = plan.report().handle.unwrap();
    // Half-way round the bottom row, less half the design and half the
    // strip.
    assert!(close(
        handle.clearance_mm.get(),
        229.420_858_376_506 / 2.0 - 40.0 - 20.0,
        1e-9
    ));
}

#[test]
fn a_diameter_the_mode_does_not_take_is_refused() {
    let mut setup = RotarySetup::new(
        cylinder(120.0),
        RotaryMode::Chuck,
        Size::new(60.0, 40.0),
        Turn::Clockwise,
    );
    let chuck = plan(&setup);
    assert!(!chuck.report().is_ok());
    let problem = find(chuck.report(), "diameter_out_of_range");
    assert_eq!(problem.severity, Severity::Problem);
    assert_eq!(
        problem.message,
        "The chuck mode of RA2 Pro takes 0 mm to 100 mm; the object is 120 mm across."
    );
    // The rollers take up to 198 mm.
    setup.mode = RotaryMode::Roller;
    assert!(plan(&setup).report().is_ok());

    // A taper is held to the range at both ends: 2 mm is below the
    // rollers' 3 mm.
    let mut pointed = RotarySetup::new(
        ObjectShape::Tapered {
            top_diameter_mm: Mm::new(30.0),
            bottom_diameter_mm: Mm::new(2.0),
            height_mm: Mm::new(100.0),
        },
        RotaryMode::Roller,
        Size::new(5.0, 20.0),
        Turn::Clockwise,
    );
    pointed.offset_from_top_mm = Some(Mm::new(5.0));
    let pointed = plan(&pointed);
    let problem = find(pointed.report(), "diameter_out_of_range");
    assert!(
        problem
            .message
            .ends_with("takes 3 mm to 198 mm; the object is 2 mm to 30 mm across."),
        "{}",
        problem.message
    );
}

#[test]
fn a_machine_without_the_rotary_or_the_mode_is_a_problem() {
    let setup = on_a_cylinder(RotaryMode::Chuck, 100.0, 60.0);
    let mut profile = MachineProfile::default();
    profile.rotary.as_mut().unwrap().modes.remove(1);
    let without_chuck = setup.plan(&profile, LaserKind::BlueDiode).unwrap();
    assert!(!without_chuck.report().is_ok());
    assert_eq!(
        find(without_chuck.report(), "mode_not_offered").message,
        "RA2 Pro has no chuck mode."
    );

    profile.rotary = None;
    let without_rotary = setup.plan(&profile, LaserKind::BlueDiode).unwrap();
    assert_eq!(
        find(without_rotary.report(), "no_rotary").message,
        "The machine profile of xTool S1 has no rotary."
    );
    // The geometry is worked out all the same.
    assert!(close(
        without_rotary.report().wrap.most.percent,
        36.171_577_975_430_8,
        1e-9
    ));
}

#[test]
fn a_design_that_hangs_over_the_taper_is_warned_of() {
    let mut above = on_the_tumbler(RotaryMode::Chuck);
    above.offset_from_top_mm = Some(Mm::new(-5.0));
    let above = plan(&above);
    let warning = find(above.report(), "off_the_taper");
    assert_eq!(warning.severity, Severity::Warning);
    assert!(
        warning.message.contains("reaches 5 mm above its top edge."),
        "{}",
        warning.message
    );
    // The taper is carried on: above the top edge it is wider still.
    assert!(above.report().rows.top.diameter_mm.get() > 88.0);

    let mut below = on_the_tumbler(RotaryMode::Chuck);
    below.offset_from_top_mm = Some(Mm::new(100.0));
    let below = plan(&below);
    let warning = find(below.report(), "off_the_taper");
    assert!(
        warning
            .message
            .contains("reaches 49.73 mm below its bottom edge."),
        "{}",
        warning.message
    );
    assert!(
        warning.message.contains("150.27 mm long down its side"),
        "{}",
        warning.message
    );

    let mut both = on_the_tumbler(RotaryMode::Chuck);
    both.offset_from_top_mm = Some(Mm::new(-10.0));
    both.design_size_mm = Size::new(80.0, 170.0);
    let both = plan(&both);
    assert!(
        find(both.report(), "off_the_taper")
            .message
            .contains("10 mm above its top edge and 9.73 mm below its bottom edge"),
    );

    // A design that fits the side exactly hangs over neither end.
    let mut exact = on_the_tumbler(RotaryMode::Chuck);
    exact.offset_from_top_mm = Some(Mm::ZERO);
    exact.design_size_mm = Size::new(80.0, 150.269_757_436_418);
    assert!(!notice::has(
        &plan(&exact).report().notices,
        "off_the_taper"
    ));
}

#[test]
fn an_object_that_drops_between_the_rollers_is_a_problem() {
    // Rollers 20 mm across and 50 mm apart leave 30 mm between them.
    let cradle = RollerCradle::new(Mm::new(20.0), Mm::new(50.0)).unwrap();
    let mut thin = RotarySetup::new(
        cylinder(25.0),
        RotaryMode::Roller,
        Size::new(20.0, 30.0),
        Turn::Clockwise,
    );
    thin.roller_cradle = Some(cradle);
    let thin = plan(&thin);
    let problem = find(thin.report(), "falls_between_rollers");
    assert_eq!(problem.severity, Severity::Problem);
    assert!(
        problem
            .message
            .contains("50 mm apart with 30 mm between the rollers, and the object is 25 mm"),
        "{}",
        problem.message
    );

    // A cone whose narrow end would drop through rests on them once that
    // end is raised.
    let mut cone = RotarySetup::new(
        ObjectShape::Tapered {
            top_diameter_mm: Mm::new(60.0),
            bottom_diameter_mm: Mm::new(25.0),
            height_mm: Mm::new(120.0),
        },
        RotaryMode::Roller,
        Size::new(20.0, 30.0),
        Turn::Clockwise,
    );
    cone.offset_from_top_mm = Some(Mm::new(10.0));
    cone.roller_cradle = Some(cradle);
    let lying = plan(&cone);
    assert!(notice::has(
        &lying.report().notices,
        "falls_between_rollers"
    ));
    // Its tilt is then given as the least it could be.
    assert_eq!(lying.report().tilt.basis, TiltBasis::FlatSurface);
    cone.levelled = true;
    assert!(!notice::has(
        &plan(&cone).report().notices,
        "falls_between_rollers"
    ));
}

#[test]
fn a_reference_given_outright_is_used_as_it_is() {
    let mut setup = on_the_tumbler(RotaryMode::Chuck);
    setup.reference_diameter_mm = Some(Mm::new(88.0));
    let given = plan(&setup);
    let report = given.report();
    assert_eq!(report.reference.basis, ReferenceBasis::Given);
    assert_eq!(report.reference.diameter_mm, Mm::new(88.0));
    assert!(close(
        report.rows.top.scale,
        88.0 / 85.005_385_463_602_7,
        1e-12
    ));
    assert!(close(
        report.rows.bottom.scale,
        88.0 / 73.026_927_318_013_3,
        1e-12
    ));
    assert!(
        find(report, "enter_diameter")
            .message
            .contains("88 mm (perimeter 276.46 mm): the diameter given with the setup"),
    );
    // On the rollers too, with no word about a guess.
    let mut rollers = on_the_tumbler(RotaryMode::Roller);
    rollers.reference_diameter_mm = Some(Mm::new(80.0));
    let rollers = plan(&rollers);
    assert_eq!(rollers.report().reference.basis, ReferenceBasis::Given);
    assert!(!notice::has(
        &rollers.report().notices,
        "roller_drive_estimated"
    ));
}

#[test]
fn the_depth_of_focus_is_the_published_one_unless_given() {
    let blue = published_depth_of_focus(LaserKind::BlueDiode);
    assert_eq!(blue.depth_mm, Mm::new(4.0));
    assert!(blue.source.contains("support.xtool.com/article/270"));
    let infrared = published_depth_of_focus(LaserKind::Infrared);
    assert_eq!(infrared.depth_mm, Mm::new(1.0));
    assert!(infrared.source.contains("3.6 mm"));

    let mut setup = on_the_tumbler(RotaryMode::Chuck);
    setup.depth_of_focus_mm = Some(Mm::new(10.0));
    let plan = plan(&setup);
    let focus = &plan.report().focus;
    assert_eq!(focus.depth_of_focus_mm, Mm::new(10.0));
    assert_eq!(focus.depth_of_focus_source, "given with the setup");
    assert!(!focus.exceeds);
}

#[test]
fn an_output_that_is_not_turned_is_warned_of() {
    let mut setup = on_the_tumbler(RotaryMode::Chuck);
    setup.turn = Turn::None;
    let upright = plan(&setup);
    let report = upright.report();
    assert_eq!(report.output.around, Axis::X);
    assert_eq!(report.output.top_points, Heading::Up);
    assert_eq!(report.output.size_mm, report.output.upright_size_mm);
    assert_eq!(
        find(report, "turn_not_along_rotary").severity,
        Severity::Warning
    );
    assert!(!notice::has(&report.notices, "canvas_axis_inferred"));
    setup.turn = Turn::Half;
    assert!(notice::has(
        &plan(&setup).report().notices,
        "turn_not_along_rotary"
    ));
    setup.turn = Turn::Counterclockwise;
    let left = plan(&setup);
    assert!(
        find(left.report(), "canvas_axis_inferred")
            .message
            .contains("top of the design to the left"),
    );
}

#[test]
fn a_design_longer_than_the_head_travels_is_refused() {
    let plan = plan(&on_a_cylinder(RotaryMode::Roller, 100.0, 600.0));
    let problem = find(plan.report(), "longer_than_the_bed");
    assert_eq!(problem.severity, Severity::Problem);
    assert_eq!(
        problem.message,
        "The design is 600 mm long along the object, and the laser's head travels 498 mm at most."
    );
}

#[test]
fn a_setup_that_makes_no_sense_is_invalid_and_every_problem_is_listed() {
    let good = on_the_tumbler(RotaryMode::Chuck);
    good.validate().unwrap();

    let mut flat = good.clone();
    flat.object = ObjectShape::Flat;
    assert_eq!(invalid_fields(&flat), ["object.shape"]);

    let mut cylinder_with_offset = on_a_cylinder(RotaryMode::Chuck, 100.0, 60.0);
    cylinder_with_offset.offset_from_top_mm = Some(Mm::new(10.0));
    assert_eq!(
        invalid_fields(&cylinder_with_offset),
        ["offset_from_top_mm"]
    );

    let mut no_offset = good.clone();
    no_offset.offset_from_top_mm = None;
    assert_eq!(invalid_fields(&no_offset), ["offset_from_top_mm"]);
    let mut bad_offset = good.clone();
    bad_offset.offset_from_top_mm = Some(Mm::new(f64::NAN));
    assert_eq!(invalid_fields(&bad_offset), ["offset_from_top_mm"]);

    // The tumbler's taper would close 734.65 mm down its side.
    let mut past_the_point = good.clone();
    past_the_point.offset_from_top_mm = Some(Mm::new(700.0));
    assert_eq!(invalid_fields(&past_the_point), ["design_size_mm.height"]);
    let mut just_short = good.clone();
    just_short.offset_from_top_mm = Some(Mm::new(600.0));
    just_short.validate().unwrap();

    let mut everything = good.clone();
    everything.object = ObjectShape::Tapered {
        top_diameter_mm: Mm::new(0.0),
        bottom_diameter_mm: Mm::new(70.0),
        height_mm: Mm::new(f64::INFINITY),
    };
    everything.design_size_mm = Size::new(0.0, -1.0);
    everything.reference_diameter_mm = Some(Mm::new(0.0));
    everything.roller_cradle = Some(RollerCradle {
        roller_diameter_mm: Mm::new(20.0),
        roller_spacing_mm: Mm::new(10.0),
    });
    everything.handle = Some(HandleZone {
        angle_from_design_deg: 180.0,
        width_mm: Mm::new(0.0),
    });
    everything.max_wrap_percent = 101.0;
    everything.depth_of_focus_mm = Some(Mm::new(-1.0));
    assert_eq!(
        invalid_fields(&everything),
        [
            "object.top_diameter_mm",
            "object.height_mm",
            "design_size_mm.width",
            "design_size_mm.height",
            "reference_diameter_mm",
            "roller_cradle",
            "roller_cradle.roller_spacing_mm",
            "handle.width_mm",
            "max_wrap_percent",
            "depth_of_focus_mm"
        ]
    );

    for limit in [0.0, -5.0, f64::NAN, 100.000_1] {
        let mut bad = good.clone();
        bad.max_wrap_percent = limit;
        assert_eq!(invalid_fields(&bad), ["max_wrap_percent"], "{limit}");
    }
    let mut whole = good.clone();
    whole.max_wrap_percent = 100.0;
    whole.validate().unwrap();
}

/// Spheres and rings are not in version 1 (the owner, 2026-12-08): the
/// modes exist on the machine, and no geometry is built for them.
#[test]
fn the_sphere_and_ring_modes_are_not_built() {
    for mode in [RotaryMode::Sphere, RotaryMode::Ring] {
        let setup = on_a_cylinder(mode, 40.0, 40.0);
        let error = setup
            .plan(&MachineProfile::default(), LaserKind::BlueDiode)
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Unsupported, "{error}");
        assert!(
            error
                .to_string()
                .contains(&format!("geometry for the {mode} mode")),
            "{error}"
        );
    }
}

/// A cone so blunt that, lying on its side, its top line would stand near
/// upright cannot be engraved as it lies.
#[test]
fn a_surface_too_steep_to_engrave_is_refused() {
    let mut blunt = RotarySetup::new(
        ObjectShape::Tapered {
            top_diameter_mm: Mm::new(190.0),
            bottom_diameter_mm: Mm::new(20.0),
            height_mm: Mm::new(30.0),
        },
        RotaryMode::Roller,
        Size::new(10.0, 10.0),
        Turn::Clockwise,
    );
    blunt.offset_from_top_mm = Some(Mm::new(5.0));
    let error = blunt
        .plan(&MachineProfile::default(), LaserKind::BlueDiode)
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Invalid);
    assert!(
        error.to_string().contains("too steep to engrave"),
        "{error}"
    );
    // Levelled, it can be.
    blunt.levelled = true;
    blunt
        .plan(&MachineProfile::default(), LaserKind::BlueDiode)
        .unwrap();
}

#[test]
fn a_setup_is_made_from_a_job() {
    let mut job = Job::example();
    // The example job is a photo on a flat piece of wood.
    let error = RotarySetup::for_job(&job, Turn::Clockwise).unwrap_err();
    assert!(
        error.to_string().contains("it is for a flat object"),
        "{error}"
    );

    job.object = tumbler();
    job.rotary_mode = Some(RotaryMode::Chuck);
    job.design_size_mm = Size::new(80.0, 100.0);
    let mut setup = RotarySetup::for_job(&job, Turn::Clockwise).unwrap();
    assert_eq!(setup.object, tumbler());
    assert_eq!(setup.mode, RotaryMode::Chuck);
    assert_eq!(setup.design_size_mm, Size::new(80.0, 100.0));
    assert_eq!(setup.turn, Turn::Clockwise);
    // A tumbler still needs to be told where the design sits.
    assert_eq!(invalid_fields(&setup), ["offset_from_top_mm"]);
    setup.offset_from_top_mm = Some(Mm::new(25.0));
    assert_eq!(setup, on_the_tumbler(RotaryMode::Chuck));
}

/// Pins the shape of the setup as a file and for the app.
#[test]
fn the_setup_json_shape_is_stable() {
    let mut setup = on_the_tumbler(RotaryMode::Roller);
    setup.levelled = true;
    setup.reference_diameter_mm = Some(Mm::new(88.0));
    setup.roller_cradle = Some(RollerCradle::new(Mm::new(20.0), Mm::new(50.0)).unwrap());
    setup.handle = Some(HandleZone::opposite(Mm::new(40.0)).unwrap());
    setup.depth_of_focus_mm = Some(Mm::new(3.0));
    let value = serde_json::to_value(&setup).unwrap();
    assert_eq!(
        value,
        serde_json::json!({
            "object": {
                "shape": "tapered",
                "top_diameter_mm": 88.0,
                "bottom_diameter_mm": 70.0,
                "height_mm": 150.0
            },
            "mode": "roller",
            "design_size_mm": { "width": 80.0, "height": 100.0 },
            "offset_from_top_mm": 25.0,
            "turn": "clockwise",
            "levelled": true,
            "reference_diameter_mm": 88.0,
            "roller_cradle": { "roller_diameter_mm": 20.0, "roller_spacing_mm": 50.0 },
            "handle": { "angle_from_design_deg": 180.0, "width_mm": 40.0 },
            "max_wrap_percent": 40.0,
            "depth_of_focus_mm": 3.0
        })
    );
    assert_eq!(serde_json::from_value::<RotarySetup>(value).unwrap(), setup);

    // What is left out takes its usual value.
    let least: RotarySetup = serde_json::from_value(serde_json::json!({
        "object": { "shape": "cylinder", "diameter_mm": 88.0 },
        "mode": "chuck",
        "design_size_mm": { "width": 100.0, "height": 60.0 },
        "turn": "clockwise"
    }))
    .unwrap();
    assert_eq!(least, on_a_cylinder(RotaryMode::Chuck, 100.0, 60.0));

    // A key that is not one of these is an error, not ignored.
    let error = serde_json::from_value::<RotarySetup>(serde_json::json!({
        "object": { "shape": "cylinder", "diameter_mm": 88.0 },
        "mode": "chuck",
        "design_size_mm": { "width": 100.0, "height": 60.0 },
        "turn": "clockwise",
        "leveled": true
    }))
    .unwrap_err();
    assert!(
        error.to_string().contains("unknown field `leveled`"),
        "{error}"
    );
    // And so is a setup with no turn: which way the object lies is never
    // guessed.
    let error = serde_json::from_value::<RotarySetup>(serde_json::json!({
        "object": { "shape": "cylinder", "diameter_mm": 88.0 },
        "mode": "chuck",
        "design_size_mm": { "width": 100.0, "height": 60.0 }
    }))
    .unwrap_err();
    assert!(
        error.to_string().contains("missing field `turn`"),
        "{error}"
    );
}

#[test]
fn the_setup_is_a_document() {
    let setup = on_the_tumbler(RotaryMode::Chuck);
    let text = ember_core::json::to_json(&setup).unwrap();
    assert!(
        text.contains(r#""format": "emberline.rotary-setup""#),
        "{text}"
    );
    assert!(text.contains(r#""version": 1"#), "{text}");
    let back: RotarySetup = ember_core::json::from_json(&text).unwrap();
    assert_eq!(back, setup);
    // A job is another kind of document.
    let job = Job::example().to_json().unwrap();
    let error = ember_core::json::from_json::<RotarySetup>(&job).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Format);
}

/// Pins the names the command line and the app read the report by.
#[test]
fn the_report_json_shape_is_stable() {
    let mut setup = on_the_tumbler(RotaryMode::Chuck);
    setup.handle = Some(HandleZone::opposite(Mm::new(40.0)).unwrap());
    let tumbler = plan(&setup);
    let value = serde_json::to_value(tumbler.report()).unwrap();
    // The keys of an object, and the names expected, both in order of the
    // alphabet: a JSON object's keys have no order of their own.
    let keys = |value: &serde_json::Value| -> Vec<String> {
        let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    let sorted = |names: &[&str]| -> Vec<String> {
        let mut names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        names.sort();
        names
    };
    assert_eq!(
        keys(&value),
        sorted(&[
            "mode",
            "shape",
            "rows",
            "wrap",
            "handle",
            "reference",
            "tilt",
            "focus",
            "output",
            "notices"
        ])
    );
    assert_eq!(value["mode"], "chuck");
    assert_eq!(
        keys(&value["shape"]),
        sorted(&["tapered", "half_angle_deg", "side_length_mm"])
    );
    assert_eq!(keys(&value["rows"]), sorted(&["top", "middle", "bottom"]));
    assert_eq!(
        keys(&value["rows"]["top"]),
        sorted(&[
            "distance_from_top_mm",
            "diameter_mm",
            "scale",
            "drawn_width_mm",
            "line_spacing"
        ])
    );
    assert_eq!(value["rows"]["top"]["distance_from_top_mm"], 25.0);
    assert_eq!(
        keys(&value["wrap"]),
        sorted(&[
            "most",
            "least",
            "limit_percent",
            "widest_within_limit_mm",
            "over_limit",
            "meets_itself"
        ])
    );
    assert_eq!(
        keys(&value["wrap"]["most"]),
        sorted(&["diameter_mm", "circumference_mm", "percent", "degrees"])
    );
    assert_eq!(
        keys(&value["handle"]),
        sorted(&[
            "angle_from_design_deg",
            "width_mm",
            "clearance_mm",
            "widest_design_mm",
            "clear"
        ])
    );
    assert_eq!(
        keys(&value["reference"]),
        sorted(&[
            "diameter_mm",
            "circumference_mm",
            "basis",
            "enter_in_software"
        ])
    );
    assert_eq!(value["reference"]["basis"], "design_middle");
    assert_eq!(
        keys(&value["tilt"]),
        sorted(&[
            "basis",
            "level",
            "axis_tilt_deg",
            "surface_tilt_deg",
            "drop_mm",
            "level_underside_rise_mm",
            "along_scale"
        ])
    );
    assert_eq!(value["tilt"]["basis"], "chuck_axis_level");
    assert_eq!(
        keys(&value["focus"]),
        sorted(&[
            "span_mm",
            "error_mm",
            "depth_of_focus_mm",
            "depth_of_focus_source",
            "exceeds"
        ])
    );
    assert_eq!(
        keys(&value["output"]),
        sorted(&["size_mm", "upright_size_mm", "turn", "top_points", "around"])
    );
    assert_eq!(value["output"]["turn"], "clockwise");
    assert_eq!(value["output"]["top_points"], "right");
    assert_eq!(value["output"]["around"], "y");
    assert_eq!(
        keys(&value["notices"][0]),
        sorted(&["severity", "code", "message"])
    );

    // A cylinder has no distance down its side and no handle unless one is
    // given: both are written as null, not left out.
    let cylinder = plan(&on_a_cylinder(RotaryMode::Roller, 100.0, 60.0));
    let value = serde_json::to_value(cylinder.report()).unwrap();
    assert!(value["handle"].is_null());
    assert!(value["rows"]["top"]["distance_from_top_mm"].is_null());
    assert!(value["shape"]["side_length_mm"].is_null());
    assert_eq!(value["tilt"]["basis"], "cylinder");
    assert_eq!(value["reference"]["basis"], "cylinder");
}

/// The names of the footings, as they are written.
#[test]
fn the_footings_have_stable_names() {
    let name = |value: serde_json::Value| value.as_str().unwrap().to_owned();
    assert_eq!(
        [
            ReferenceBasis::Given,
            ReferenceBasis::Cylinder,
            ReferenceBasis::DesignMiddle,
            ReferenceBasis::WideEnd,
            ReferenceBasis::RestingLength
        ]
        .map(|basis| name(serde_json::to_value(basis).unwrap())),
        [
            "given",
            "cylinder",
            "design_middle",
            "wide_end",
            "resting_length"
        ]
    );
    assert_eq!(
        [
            TiltBasis::Cylinder,
            TiltBasis::Levelled,
            TiltBasis::ChuckAxisLevel,
            TiltBasis::Rollers,
            TiltBasis::FlatSurface
        ]
        .map(|basis| name(serde_json::to_value(basis).unwrap())),
        [
            "cylinder",
            "levelled",
            "chuck_axis_level",
            "rollers",
            "flat_surface"
        ]
    );
}

/// Until an engraving has confirmed which way the canvas lies on the
/// rotary, every plan whose output lies along it says that this is
/// inferred. When the owner has made the test of `docs/geometry.md`,
/// section 15, the constant changes and the note goes.
#[test]
fn a_plan_says_the_canvas_axis_is_inferred_until_it_is_confirmed() {
    let cylinder = plan(&on_a_cylinder(RotaryMode::Roller, 100.0, 60.0));
    assert_eq!(
        notice::has(&cylinder.report().notices, "canvas_axis_inferred"),
        !AXIS_CONFIRMED
    );
}
