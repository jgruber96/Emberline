//! `emberline-cli export`: checking a file made for xTool Studio, and
//! writing the calibration files.
//!
//! The job sheet, and exporting a whole job in one step, arrive in Phase 2
//! with the integration session, which adds its tests here.

mod common;

use common::{TempDir, fixture, names_in, run, stderr, stdout};

/// Writes the calibration files into `folder` and returns the command's
/// output.
fn calibration(folder: &str, extra: &[&str]) -> std::process::Output {
    let mut args = vec!["export", "calibration", "--output", folder];
    args.extend_from_slice(extra);
    run(&args)
}

#[test]
fn calibration_writes_four_files_and_says_what_to_look_for() {
    let scratch = TempDir::new("export-calibration");
    let folder = scratch.file("cal");
    let output = calibration(&folder, &[]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    let text = stdout(&output);
    let wrote: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("wrote "))
        .collect();
    assert_eq!(wrote.len(), 4, "{text}");
    assert!(
        wrote[0].ends_with("square-100mm.svg: 100 x 100 mm, 1 layer, 2 paths"),
        "{text}"
    );
    assert!(
        wrote[1].ends_with("layers-filled.svg: 195 x 20 mm, 8 layers, 8 paths"),
        "{text}"
    );
    assert!(
        wrote[2].ends_with("layers-scored.svg: 195 x 20 mm, 8 layers, 8 paths"),
        "{text}"
    );
    assert!(
        wrote[3].ends_with(
            "square-100mm.png: 1250 x 1250 px, dithered engrave, 125 lines/cm, engraves at \
             100.00 x 100.00 mm"
        ),
        "{text}"
    );
    assert!(
        text.contains("Import each file into xTool Studio and compare:"),
        "{text}"
    );
    assert!(text.contains("should measure 100 x 100 mm"), "{text}");

    assert_eq!(
        names_in(&folder),
        [
            "layers-filled.svg",
            "layers-scored.svg",
            "square-100mm.png",
            "square-100mm.svg"
        ]
    );
}

#[test]
fn every_calibration_file_passes_its_own_check() {
    let scratch = TempDir::new("export-check");
    let folder = scratch.file("cal");
    assert_eq!(calibration(&folder, &[]).status.code(), Some(0));

    let square = format!("{folder}/square-100mm.svg");
    let output = run(&["export", "check", &square]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("square-100mm.svg: vector artwork for xTool Studio, 100 x 100 mm\n"),
        "{text}"
    );
    assert!(
        text.contains("  Square  score, 2 paths, black (#000000)\n"),
        "{text}"
    );

    // Eight layers, each in its own colour, in the order layers take them.
    let filled = format!("{folder}/layers-filled.svg");
    let output = run(&["export", "check", &filled, "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["kind"], "svg");
    assert_eq!(report["size_mm"]["width"], 195.0);
    let layers = report["layers"].as_array().unwrap();
    let colors: Vec<&str> = layers
        .iter()
        .map(|layer| layer["color_name"].as_str().unwrap())
        .collect();
    assert_eq!(
        colors,
        [
            "black", "red", "blue", "green", "yellow", "cyan", "purple", "orange"
        ]
    );
    assert!(
        layers
            .iter()
            .all(|layer| layer["operation"] == "fill_engrave")
    );
    let scored = format!("{folder}/layers-scored.svg");
    let output = run(&["export", "check", &scored, "--json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert!(
        report["layers"]
            .as_array()
            .unwrap()
            .iter()
            .all(|layer| layer["operation"] == "score")
    );

    let raster = format!("{folder}/square-100mm.png");
    let output = run(&["export", "check", &raster]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    let text = stdout(&output);
    assert!(
        text.contains(
            "square-100mm.png: a raster for xTool Studio, 1250 x 1250 px, dithered, 1 bit a \
             pixel\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("  Line interval  0.08 mm (125 lines/cm)\n"),
        "{text}"
    );
    assert!(
        text.contains("  Engraves at    100.00 x 100.00 mm\n"),
        "{text}"
    );

    let output = run(&["--json", "export", "check", &raster]);
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["kind"], "burn_png");
    assert_eq!(report["size_px"]["width"], 1250);
    assert_eq!(report["operation"], "dither_engrave");
    assert_eq!(report["lines_per_cm"], 125.0);
    assert_eq!(report["line_interval_mm"], 0.08);
    assert_eq!(report["offered"], true);
    assert_eq!(report["size_mm"]["height"], 100.0);
}

#[test]
fn the_size_and_the_interval_can_be_chosen() {
    let scratch = TempDir::new("export-sizes");
    let folder = scratch.file("cal");
    let output = calibration(
        &folder,
        &["--size-mm", "50", "--lines-per-cm", "200", "--json"],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    // With --json the result is the list of files and nothing else.
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    let wrote = report["wrote"].as_array().unwrap();
    assert_eq!(wrote.len(), 4);
    assert_eq!(wrote[0]["kind"], "svg");
    assert_eq!(wrote[0]["size_mm"]["width"], 50.0);
    assert!(
        wrote[0]["path"]
            .as_str()
            .unwrap()
            .ends_with("square-50mm.svg")
    );
    assert_eq!(wrote[3]["kind"], "burn_png");
    assert_eq!(wrote[3]["size_px"]["width"], 1000);
    assert_eq!(wrote[3]["lines_per_cm"], 200.0);
    assert_eq!(wrote[3]["operation"], "dither_engrave");
}

#[test]
fn bad_calibration_arguments_are_invalid_input_and_write_nothing() {
    let scratch = TempDir::new("export-bad");
    let folder = scratch.file("cal");
    for (extra, expected) in [
        (
            &["--lines-per-cm", "301"][..],
            "301 is outside the 10 to 300 that Emberline offers",
        ),
        (&["--lines-per-cm", "9"][..], "9 is outside the 10 to 300"),
        (&["--size-mm", "0"][..], "must be greater than zero"),
        (&["--size-mm=-20"][..], "must be greater than zero"),
        // Far more than the bed: refused, not attempted.
        (&["--size-mm", "100000"][..], "more than the 1000 mm"),
        // A square too small to hold the raster's pattern.
        (
            &["--size-mm", "3", "--lines-per-cm", "10"][..],
            "the pattern needs at least 40",
        ),
    ] {
        let output = calibration(&folder, extra);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{extra:?}: {}",
            stderr(&output)
        );
        assert!(
            stderr(&output).contains(expected),
            "{extra:?}: {}",
            stderr(&output)
        );
        assert_eq!(stdout(&output), "");
    }
    // Nothing was written by any of them: the folder was never made.
    assert_eq!(scratch.names(), Vec::<String>::new());

    // Something that is not a number at all is the argument parser's to
    // refuse.
    let output = calibration(&folder, &["--lines-per-cm", "fine"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("invalid value 'fine'"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_file_that_is_not_for_studio_fails_its_check() {
    let scratch = TempDir::new("export-refused");

    // A picture that is not a raster for the laser: it records no size.
    let output = run(&["export", "check", &fixture("shapes/star")]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    let message = stderr(&output);
    assert!(
        message.contains("star.png: it is not a raster for the laser as Emberline writes one"),
        "{message}"
    );
    assert!(
        message.contains("does not record its resolution"),
        "{message}"
    );

    // An SVG with a text object, which Studio does not show.
    let with_text = scratch.write(
        "text.svg",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10mm\" height=\"10mm\" viewBox=\"0 0 \
          10 10\"><text x=\"1\" y=\"5\">Jeff</text></svg>",
    );
    let output = run(&["export", "check", &with_text]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("text.svg: element 1 of the drawing is a <text>; only paths"),
        "{}",
        stderr(&output)
    );

    // An SVG in pixels.
    let in_pixels = scratch.write(
        "pixels.svg",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"100\" viewBox=\"0 0 \
          100 100\"/>",
    );
    let output = run(&["export", "check", &in_pixels, "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let error: serde_json::Value = serde_json::from_str(stderr(&output).trim()).unwrap();
    assert_eq!(error["kind"], "format");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("not a length in millimetres"),
        "{error}"
    );

    // Artwork that runs off its own page is invalid input, not a failure.
    let off_page = scratch.write(
        "off.svg",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10mm\" height=\"10mm\" viewBox=\"0 0 \
          10 10\"><path data-layer=\"A\" fill=\"none\" stroke=\"#000000\" d=\"M 1 1 L 50 \
          50\"/></svg>",
    );
    let output = run(&["export", "check", &off_page]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("off.svg"), "{}", stderr(&output));

    // Neither kind of file, and no file at all.
    let words = scratch.write("words.txt", b"not a file for a laser");
    let output = run(&["export", "check", &words]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("words.txt: it is neither an SVG nor a PNG"),
        "{}",
        stderr(&output)
    );
    let broken = scratch.write("broken.svg", b"<svg><path></svg>");
    let output = run(&["export", "check", &broken]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("broken.svg: it is not well-formed XML"),
        "{}",
        stderr(&output)
    );
    let output = run(&["export", "check", &scratch.file("missing.svg")]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("missing.svg"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_raster_at_an_interval_that_is_not_offered_is_checked_with_a_note() {
    // A raster for the laser is written at a whole number of pixels per
    // metre. Those that are multiples of 100 are whole lines per cm, which
    // is what Emberline offers; 12 345 is 123.45 lines per cm, which it does
    // not. Such a file can come from elsewhere, or from a later version.
    use ember_core::raster::{BitImage, BurnRaster};
    use ember_core::units::LineInterval;
    let scratch = TempDir::new("export-note");
    let pitch = LineInterval::from_mm(1000.0 / 12_345.0).unwrap();
    let raster = BurnRaster::dithered(BitImage::new(8, 8, true).unwrap(), pitch);
    let path = scratch.write("odd.png", &ember_export::png::write_burn(&raster).unwrap());
    let output = run(&["export", "check", &path, "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["offered"], false);
    let note = stderr(&output);
    assert!(note.starts_with("note: "), "{note}");
    assert!(
        note.contains("is not a whole number of lines per cm from 10 to 300"),
        "{note}"
    );
}

#[test]
fn export_needs_to_be_told_what_to_do() {
    let output = run(&["export"]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("Usage: emberline-cli export"),
        "{}",
        stderr(&output)
    );

    let output = run(&["export", "--help"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let help = stdout(&output);
    for action in ["check", "calibration"] {
        assert!(
            help.lines()
                .any(|line| line.trim_start().starts_with(&format!("{action} "))),
            "`{action}` is not listed in:\n{help}"
        );
    }
}

/// A failure part of the way through says which files were already written.
#[test]
fn a_failure_part_of_the_way_names_what_was_written() {
    let scratch = TempDir::new("export-partial");
    let folder = scratch.file("cal");
    // A folder where the third file should go.
    std::fs::create_dir_all(std::path::Path::new(&folder).join("layers-scored.svg")).unwrap();
    let output = calibration(&folder, &[]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    let said = stderr(&output);
    assert!(said.contains("layers-scored.svg is a folder"), "{said}");
    let note = said
        .lines()
        .find(|line| line.starts_with("note: written before the failure: "))
        .unwrap_or_else(|| panic!("no note in: {said}"));
    assert!(note.contains("square-100mm.svg"), "{note}");
    assert!(note.contains("layers-filled.svg"), "{note}");
    assert!(!note.contains("square-100mm.png"), "{note}");
    assert_eq!(stdout(&output), "");
}
