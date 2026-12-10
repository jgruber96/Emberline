//! `emberline-cli geom`: object geometry from the command line, run against
//! the real binary. The figures are those of the worked examples in
//! `docs/geometry.md`.

mod common;

use common::{TempDir, run, stderr, stdout};

/// The tumbler of worked example 2: 88 mm across the top, 70 mm across the
/// bottom, 150 mm tall.
const TUMBLER: [&str; 6] = [
    "--top-diameter-mm",
    "88",
    "--bottom-diameter-mm",
    "70",
    "--taper-height-mm",
    "150",
];

fn json(output: &std::process::Output) -> serde_json::Value {
    serde_json::from_str(&stdout(output))
        .unwrap_or_else(|error| panic!("not JSON ({error}): {}", stdout(output)))
}

fn close(value: &serde_json::Value, expected: f64) -> bool {
    value
        .as_f64()
        .is_some_and(|value| (value - expected).abs() < 1e-6)
}

/// The tumbler in the chuck with the design of worked example 2.
fn tumbler_in_the_chuck(extra: &[&str]) -> std::process::Output {
    let mut args = vec!["geom", "rotary"];
    args.extend_from_slice(&TUMBLER);
    args.extend_from_slice(&[
        "--mode",
        "chuck",
        "--width-mm",
        "80",
        "--height-mm",
        "100",
        "--offset-from-top-mm",
        "25",
        "--top",
        "right",
    ]);
    args.extend_from_slice(extra);
    run(&args)
}

#[test]
fn geom_lists_what_it_does() {
    let output = run(&["geom", "--help"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let help = stdout(&output);
    for action in ["flat", "rotary", "warp", "fit", "advise"] {
        assert!(
            help.lines()
                .any(|line| line.trim_start().starts_with(&format!("{action} "))),
            "`{action}` is not listed in:\n{help}"
        );
    }
    // By itself it is a usage error, like any command that needs an action.
    let output = run(&["geom"]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("Usage: emberline-cli geom"),
        "{}",
        stderr(&output)
    );
}

/// Section 12 of `docs/geometry.md`.
#[test]
fn flat_places_a_design_and_checks_its_margins() {
    let output = run(&[
        "geom",
        "flat",
        "--width-mm",
        "200",
        "--height-mm",
        "100",
        "--x-mm",
        "20",
        "--y-mm",
        "30",
        "--margin-mm",
        "5",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    let text = stdout(&output);
    assert!(
        text.starts_with("200 x 100 mm at (20, 30) on a bed of 498 x 319 mm: fits\n"),
        "{text}"
    );
    assert!(
        text.contains("left 20 mm, top 30 mm, right 278 mm, bottom 189 mm; asked for 5 mm"),
        "{text}"
    );
    assert!(text.contains("488 x 244 mm is the largest"), "{text}");

    // Centred when no place is given, and as JSON.
    let output = run(&[
        "geom",
        "flat",
        "--width-mm",
        "200",
        "--height-mm",
        "100",
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&output);
    assert_eq!(report["position_mm"]["x"], 149.0);
    assert_eq!(report["position_mm"]["y"], 109.5);
    assert_eq!(report["fits"], true);
    assert_eq!(report["working_area_confirmed"], false);

    // Off the bed: the report is printed, and the command fails.
    let output = run(&[
        "geom",
        "flat",
        "--width-mm",
        "200",
        "--height-mm",
        "100",
        "--x-mm",
        "318",
        "--y-mm",
        "30",
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(stdout(&output).contains(": does not fit\n"));
    assert!(
        stdout(&output).contains("PROBLEM: The design reaches 20 mm past the right edge."),
        "{}",
        stdout(&output)
    );
    assert!(
        stderr(&output).contains("invalid flat placement: off_the_bed"),
        "{}",
        stderr(&output)
    );
    // A place needs both of its figures.
    let output = run(&[
        "geom",
        "flat",
        "--width-mm",
        "200",
        "--height-mm",
        "100",
        "--x-mm",
        "20",
    ]);
    assert_eq!(output.status.code(), Some(2));
}

/// Worked examples 2 and 4: the tumbler in the chuck.
#[test]
fn rotary_reports_the_tumbler_of_the_worked_example() {
    let output = tumbler_in_the_chuck(&[]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    let text = stdout(&output);
    for line in [
        "Tapered tumbler 88 mm across the top, 70 mm across the bottom, 150 mm tall, in the chuck\n",
        "  Shape      its side is 150.27 mm long and leans 3.43° from its axis\n",
        "             bottom 73.03 mm across, drawn 86.56 mm wide (x 1.082)\n",
        "  Reference  79.02 mm across, 248.24 mm round: the diameter to give the control software\n",
        "  Focus      drifts 5.99 mm over the design; the depth of focus is 4 mm\n",
        "  File       99.82 x 86.56 mm, the top of the design pointing right\n",
        "  Warning: The surface under the laser slopes by 3.43°",
    ] {
        assert!(text.contains(line), "no {line:?} in:\n{text}");
    }

    let output = tumbler_in_the_chuck(&["--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let value = json(&output);
    let report = &value["report"];
    assert!(close(
        &report["reference"]["diameter_mm"],
        79.016_156_390_808
    ));
    assert!(close(
        &report["rows"]["top"]["scale"],
        0.929_542_945_542_443
    ));
    assert!(close(
        &report["tilt"]["surface_tilt_deg"],
        3.433_630_362_450_52
    ));
    assert!(close(&report["focus"]["span_mm"], 5.989_229_072_794_67));
    assert!(close(
        &report["output"]["size_mm"]["width"],
        99.820_484_546_577_9
    ));
    assert_eq!(report["output"]["turn"], "clockwise");
    assert_eq!(report["focus"]["exceeds"], true);
    assert_eq!(value["setup"]["turn"], "clockwise");
    assert_eq!(value["setup"]["offset_from_top_mm"], 25.0);
    assert_eq!(value["wrote"].as_array().unwrap().len(), 0);

    // Levelled, the focus no longer drifts; the infrared module's depth of
    // focus is the smaller one.
    let output = tumbler_in_the_chuck(&["--levelled", "--module", "ir-2w", "--json"]);
    let value = json(&output);
    assert_eq!(value["report"]["tilt"]["level"], true);
    assert_eq!(value["report"]["focus"]["depth_of_focus_mm"], 1.0);
    assert_eq!(value["report"]["focus"]["exceeds"], false);
    let output = tumbler_in_the_chuck(&["--module", "co2-55w"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("co2-55w is not a module of xTool S1"),
        "{}",
        stderr(&output)
    );
}

/// Worked example 1, and what stops a job.
#[test]
fn rotary_checks_the_wrap_and_the_handle_of_a_cylinder() {
    let cylinder = |extra: &[&str]| {
        let mut args = vec![
            "geom",
            "rotary",
            "--diameter-mm",
            "88",
            "--mode",
            "roller",
            "--height-mm",
            "60",
            "--top",
            "left",
        ];
        args.extend_from_slice(extra);
        run(&args)
    };
    let output = cylinder(&["--width-mm", "100", "--handle-width-mm", "40"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.starts_with("Cylinder 88 mm across, on the rollers\n"),
        "{text}"
    );
    assert!(
        text.contains("  Wrap       36.2 percent of the way round (130.2°); the limit is 40 percent, 110.58 mm wide\n"),
        "{text}"
    );
    assert!(text.contains("  Handle     clear by 68.23 mm\n"), "{text}");
    assert!(
        text.contains("  File       60 x 100 mm, the top of the design pointing left\n"),
        "{text}"
    );

    // Given by its circumference, it is the same cylinder.
    let output = run(&[
        "geom",
        "rotary",
        "--circumference-mm",
        "276.46015351590177",
        "--mode",
        "roller",
        "--width-mm",
        "100",
        "--height-mm",
        "60",
        "--top",
        "left",
        "--json",
    ]);
    let value = json(&output);
    assert!(close(&value["report"]["rows"]["top"]["diameter_mm"], 88.0));

    // Past the limit: a warning, and the job can still go ahead.
    let output = cylinder(&["--width-mm", "120"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("  Warning: The design covers 43.4 percent of the way round"),
        "{}",
        stdout(&output)
    );
    // All the way round: a problem, and the command fails after its report.
    let output = cylinder(&["--width-mm", "280"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).contains("  PROBLEM: The design is 280 mm wide"));
    assert!(
        stderr(&output).contains("error: invalid rotary setup: wraps_onto_itself:"),
        "{}",
        stderr(&output)
    );
    // Under --json the report is JSON on standard output and the error is
    // JSON on standard error.
    let output = cylinder(&["--width-mm", "280", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(json(&output)["report"]["wrap"]["meets_itself"], true);
    let error: serde_json::Value = serde_json::from_str(stderr(&output).trim()).unwrap();
    assert_eq!(error["kind"], "invalid");
    assert_eq!(error["problems"][0]["field"], "wraps_onto_itself");
}

#[test]
fn rotary_needs_to_be_told_how_the_object_lies() {
    // Which end the top is at is never guessed.
    let output = run(&[
        "geom",
        "rotary",
        "--diameter-mm",
        "88",
        "--mode",
        "roller",
        "--width-mm",
        "100",
        "--height-mm",
        "60",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).contains("--top left or --top right"),
        "{}",
        stderr(&output)
    );
    // Nor the object, nor how it is held.
    let output = run(&[
        "geom",
        "rotary",
        "--mode",
        "roller",
        "--width-mm",
        "100",
        "--height-mm",
        "60",
        "--top",
        "left",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("give the object"),
        "{}",
        stderr(&output)
    );
    let output = run(&[
        "geom",
        "rotary",
        "--diameter-mm",
        "88",
        "--width-mm",
        "100",
        "--height-mm",
        "60",
        "--top",
        "left",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("--mode roller or chuck"),
        "{}",
        stderr(&output)
    );
    // A tumbler needs to be told where the design sits on it.
    let mut args = vec!["geom", "rotary"];
    args.extend_from_slice(&TUMBLER);
    args.extend_from_slice(&[
        "--mode",
        "chuck",
        "--width-mm",
        "80",
        "--height-mm",
        "100",
        "--top",
        "right",
    ]);
    let output = run(&args);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("offset_from_top_mm: is required for a tapered tumbler"),
        "{}",
        stderr(&output)
    );
    // Half a tumbler is a usage error.
    let output = run(&["geom", "rotary", "--top-diameter-mm", "88"]);
    assert_eq!(output.status.code(), Some(2));
}

/// Artwork is redrawn for the tumbler, and the file is one xTool Studio can
/// be given.
#[test]
fn warp_redraws_artwork_for_the_object() {
    let scratch = TempDir::new("geom-warp");
    let folder = scratch.file("cal");
    // A 100 mm square with its corner mark, as artwork to start from.
    let made = run(&["export", "calibration", "--output", &folder]);
    assert_eq!(made.status.code(), Some(0), "{}", stderr(&made));
    let square = format!("{folder}/square-100mm.svg");

    // On a cylinder the artwork is only turned.
    let turned = scratch.file("turned.svg");
    let output = run(&[
        "geom",
        "warp",
        &square,
        "--output",
        &turned,
        "--diameter-mm",
        "88",
        "--mode",
        "roller",
        "--top",
        "right",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("turned.svg: 100 x 100 mm, 1 layer, 2 paths"),
        "{text}"
    );
    assert!(
        text.contains("The top of the design points right; 5 segments became 5."),
        "{text}"
    );

    // On the tumbler it is corrected too, and the setup can be saved and
    // used again.
    let setup = scratch.file("setup.json");
    let mut args = vec!["geom", "rotary"];
    args.extend_from_slice(&TUMBLER);
    args.extend_from_slice(&[
        "--mode",
        "chuck",
        "--width-mm",
        "100",
        "--height-mm",
        "100",
        "--offset-from-top-mm",
        "10",
        "--top",
        "right",
        "--save-setup",
        &setup,
    ]);
    let output = run(&args);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("setup.json: emberline.rotary-setup"),
        "{}",
        stdout(&output)
    );

    let warped = scratch.file("warped.svg");
    let output = run(&[
        "geom", "warp", &square, "-o", &warped, "--setup", &setup, "--json",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let value = json(&output);
    assert_eq!(value["wrote"][0]["kind"], "svg");
    assert_eq!(value["segments_before"], 5);
    assert!(value["segments_after"].as_u64().unwrap() > 5);
    assert_eq!(value["report"]["output"]["top_points"], "right");
    // The file is as wide as the design is tall (shortened by the tilt)
    // and as tall as the widest row is drawn.
    let width = value["wrote"][0]["size_mm"]["width"].as_f64().unwrap();
    let height = value["wrote"][0]["size_mm"]["height"].as_f64().unwrap();
    assert!((width - 99.8205).abs() < 1e-4, "{width}");
    assert!(height > 100.0 && height < 110.0, "{height}");
    // The warning about the focus is said on standard error as a note.
    assert!(stderr(&output).contains("note: "), "{}", stderr(&output));

    // And it passes the check every file for Studio is held to.
    let output = run(&["export", "check", &warped, "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let checked = json(&output);
    assert_eq!(checked["kind"], "svg");
    assert_eq!(checked["layers"][0]["paths"], 2);

    // The same options on the command line give the same file.
    let again = scratch.file("again.svg");
    let mut args = vec!["geom", "warp", &square, "-o", &again];
    args.extend_from_slice(&TUMBLER);
    args.extend_from_slice(&[
        "--mode",
        "chuck",
        "--offset-from-top-mm",
        "10",
        "--top",
        "right",
    ]);
    let output = run(&args);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        std::fs::read(&warped).unwrap(),
        std::fs::read(&again).unwrap()
    );
}

#[test]
fn warp_writes_nothing_it_should_not() {
    let scratch = TempDir::new("geom-warp-refused");
    let folder = scratch.file("cal");
    assert_eq!(
        run(&["export", "calibration", "--output", &folder])
            .status
            .code(),
        Some(0)
    );
    let square = format!("{folder}/square-100mm.svg");
    let before = std::fs::read(&square).unwrap();

    // Never over its own input.
    let output = run(&[
        "geom",
        "warp",
        &square,
        "-o",
        &square,
        "--diameter-mm",
        "88",
        "--mode",
        "roller",
        "--top",
        "right",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("is the input"),
        "{}",
        stderr(&output)
    );
    assert_eq!(std::fs::read(&square).unwrap(), before);

    // A design that would go all the way round a thin cylinder is refused,
    // and no file is written.
    let out = scratch.file("out.svg");
    let output = run(&[
        "geom",
        "warp",
        &square,
        "-o",
        &out,
        "--diameter-mm",
        "30",
        "--mode",
        "roller",
        "--top",
        "right",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).contains("wraps_onto_itself"),
        "{}",
        stderr(&output)
    );
    assert!(!std::path::Path::new(&out).exists());

    // A setup for another size of design is refused by name.
    let setup = scratch.file("setup.json");
    let made = run(&[
        "geom",
        "rotary",
        "--diameter-mm",
        "88",
        "--mode",
        "roller",
        "--width-mm",
        "60",
        "--height-mm",
        "40",
        "--top",
        "right",
        "--save-setup",
        &setup,
    ]);
    assert_eq!(made.status.code(), Some(0), "{}", stderr(&made));
    let output = run(&["geom", "warp", &square, "-o", &out, "--setup", &setup]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output)
            .contains("is for a design of 60 x 40 mm, and the artwork's page is 100 x 100 mm"),
        "{}",
        stderr(&output)
    );
    // A file that is not artwork, and one that is not there.
    let output = run(&[
        "geom",
        "warp",
        &setup,
        "-o",
        &out,
        "--diameter-mm",
        "88",
        "--mode",
        "roller",
        "--top",
        "right",
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let missing = scratch.file("missing.svg");
    let output = run(&[
        "geom",
        "warp",
        &missing,
        "-o",
        &out,
        "--diameter-mm",
        "88",
        "--mode",
        "roller",
        "--top",
        "right",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!std::path::Path::new(&out).exists());
}

/// Worked example 5 of `docs/geometry.md`.
#[test]
fn fit_recommends_a_level_of_the_base_plate() {
    let mut args = vec!["geom", "fit"];
    args.extend_from_slice(&TUMBLER);
    args.extend_from_slice(&["--mode", "chuck"]);
    let output = run(&args);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("its surface is 106.4 mm to 115.4 mm above the base plate\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "  Level C   takes 57.5 to 112.5 mm: too tall by 2.9 mm; not listed by xTool\n"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "  Level D   takes 78.5 to 133.5 mm: fits, with 18.1 mm above and 27.9 mm below; \
             listed by xTool\n"
        ),
        "{text}"
    );
    assert!(text.contains("  Use level D.\n"), "{text}");
    assert!(text.contains("support.xtool.com/article/1592"), "{text}");
    assert!(text.contains("71.4 mm above the base plate"), "{text}");

    // On the rollers, from the measured top of an 80 mm cylinder.
    let mut args = vec!["geom", "fit"];
    args.extend_from_slice(&TUMBLER);
    args.extend_from_slice(&[
        "--mode",
        "roller",
        "--measured-diameter-mm",
        "80",
        "--measured-top-mm",
        "96",
        "--json",
    ]);
    let output = run(&args);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&output);
    assert!(close(&report["lowest_surface_mm"], 86.0));
    assert!(close(&report["highest_surface_mm"], 104.0));
    assert_eq!(report["recommended"], "C");
    assert_eq!(report["stack_source"], "measured");

    // With nothing measured, the rollers go by xTool's table.
    let mut args = vec!["geom", "fit"];
    args.extend_from_slice(&TUMBLER);
    args.extend_from_slice(&["--mode", "roller", "--json"]);
    let report = json(&run(&args));
    assert_eq!(report["recommended"], "D");
    assert!(report["lowest_surface_mm"].is_null());
    assert_eq!(report["notices"][0]["code"], "fit_from_table_only");

    // Measured levels and a measured chuck replace the published figures.
    let output = run(&[
        "geom",
        "fit",
        "--diameter-mm",
        "60",
        "--mode",
        "chuck",
        "--clearances-mm",
        "70,91,112,133",
        "--focus-travel-mm",
        "55",
        "--chuck-axis-height-mm",
        "71",
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&output);
    assert_eq!(report["levels_source"], "measured");
    assert!(close(&report["highest_surface_mm"], 101.0));
    assert_eq!(report["levels"].as_array().unwrap().len(), 4);

    // A flat piece on the honeycomb panel, and one too thin for the riser.
    let output = run(&["geom", "fit", "--thickness-mm", "6", "--underlay-mm", "26"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("  Use level A.\n"),
        "{}",
        stdout(&output)
    );
    let output = run(&["geom", "fit", "--thickness-mm", "6"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stdout(&output).contains("too far from the laser by 9.5 mm"),
        "{}",
        stdout(&output)
    );
    assert!(
        stderr(&output).contains("invalid fit: no_level_fits"),
        "{}",
        stderr(&output)
    );
    // A round object needs its mode.
    let output = run(&["geom", "fit", "--diameter-mm", "60"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("--mode roller or chuck"),
        "{}",
        stderr(&output)
    );
}

/// Section 14 of `docs/geometry.md`.
#[test]
fn advise_recommends_a_rotary_mode() {
    let mut args = vec!["geom", "advise"];
    args.extend_from_slice(&TUMBLER);
    let output = run(&args);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.starts_with("Use the chuck mode.\n"), "{text}");
    assert!(
        text.contains("  roller  possible     It takes 3 mm to 198 mm.\n"),
        "{text}"
    );
    assert!(text.contains("  chuck   recommended  "), "{text}");

    let report = json(&run(&["geom", "advise", "--diameter-mm", "88", "--json"]));
    assert_eq!(report["recommended"], "roller");
    let report = json(&run(&[
        "geom",
        "advise",
        "--diameter-mm",
        "88",
        "--handle",
        "--json",
    ]));
    assert_eq!(report["recommended"], "chuck");

    // A sphere and a ring are named, and no geometry is built for them.
    let output = run(&["geom", "advise", "--sphere-diameter-mm", "60"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(stdout(&output).starts_with("Use the sphere mode.\n"));
    assert!(
        stdout(&output).contains("that is as far as version 1 goes"),
        "{}",
        stdout(&output)
    );
    let report = json(&run(&[
        "geom",
        "advise",
        "--ring-diameter-mm",
        "20",
        "--json",
    ]));
    assert_eq!(report["recommended"], "ring");

    // Nothing holds a cylinder 250 mm across.
    let output = run(&["geom", "advise", "--diameter-mm", "250"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).starts_with("No mode holds it.\n"));
    assert!(
        stderr(&output).contains("No mode of RA2 Pro takes a cylinder 250 mm across."),
        "{}",
        stderr(&output)
    );
    // And the advisor needs to be told what the object is.
    let output = run(&["geom", "advise"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("give the object"),
        "{}",
        stderr(&output)
    );
}

/// The profile in use decides: a machine with no rotary has no mode to
/// offer, and its own working area is the one a flat design is held to.
#[test]
fn geom_goes_by_the_machine_profile_in_use() {
    let scratch = TempDir::new("geom-profile");
    let shown = run(&["profile", "show", "--json"]);
    // `profile show --json` prints the profile as the document that
    // `--profile` reads.
    let mut document: serde_json::Value = serde_json::from_str(&stdout(&shown)).unwrap();
    document["data"]["rotary"] = serde_json::Value::Null;
    document["data"]["working_area_mm"]["width"] = serde_json::json!(300.0);
    let path = scratch.write("small.json", document.to_string().as_bytes());

    let output = run(&["--profile", &path, "geom", "advise", "--diameter-mm", "88"]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("has no rotary"),
        "{}",
        stderr(&output)
    );

    let output = run(&[
        "--profile",
        &path,
        "geom",
        "flat",
        "--width-mm",
        "400",
        "--height-mm",
        "100",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stdout(&output).contains("on a bed of 300 x 319 mm: does not fit"),
        "{}",
        stdout(&output)
    );
}
