//! `emberline-cli trace`: outline and centreline tracing from the command
//! line, on the committed fixtures.

mod common;

use common::{TempDir, fixture, run, stderr, stdout};
use ember_core::raster::Raster;
use ember_fixtures::catalog;
use ember_fixtures::jpeg;
use ember_fixtures::png_io::{self, Pixels};

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or_else(|error| panic!("{error}: {text}"))
}

#[test]
fn a_logo_is_traced_to_filled_shapes() {
    let scratch = TempDir::new("trace-outline");
    let svg = scratch.file("badge.svg");
    let output = run(&[
        "trace",
        &fixture("shapes/badge"),
        "--width-mm",
        "51.2",
        "-o",
        &svg,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    let text = stdout(&output);
    assert!(
        text.contains(
            "badge.png: outline trace, 512 x 512 px to be engraved at 51.20 x 51.20 mm\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("  Ink        dark, divided from the rest at 0.500\n"),
        "{text}"
    );
    assert!(
        text.contains("  Traced     2 shapes with 2 holes, in "),
        "{text}"
    );
    assert!(
        text.contains("badge.svg: 51.2 x 51.2 mm, 1 layer, 2 paths\n"),
        "{text}"
    );
    assert!(text.lines().last().unwrap().starts_with("wrote "), "{text}");

    // The file is one xTool Studio should be given: the export check says
    // what is in it.
    let checked = run(&["export", "check", &svg, "--json"]);
    assert_eq!(checked.status.code(), Some(0), "{}", stderr(&checked));
    let checked = json(&stdout(&checked));
    assert_eq!(checked["kind"], "svg");
    assert_eq!(checked["size_mm"]["width"], 51.2);
    assert_eq!(checked["layers"][0]["name"], "Outline");
    assert_eq!(checked["layers"][0]["operation"], "fill_engrave");
    assert_eq!(checked["layers"][0]["paths"], 2);
}

#[test]
fn a_pen_drawing_is_traced_to_single_strokes() {
    let scratch = TempDir::new("trace-centreline");
    let svg = scratch.file("drawing.svg");
    let output = run(&[
        "--json",
        "trace",
        &fixture("paper/drawing-even"),
        "--mode",
        "centreline",
        "--height-mm",
        "36",
        "--layer",
        "Pen",
        "-o",
        &svg,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&stdout(&output));
    assert_eq!(report["mode"], "centreline");
    // The width follows from the picture's shape: 480 x 360 px.
    assert_eq!(report["size_mm"]["width"], 48.0);
    assert_eq!(report["size_mm"]["height"], 36.0);
    assert_eq!(report["loops"], 2);
    assert_eq!(report["holes"], serde_json::Value::Null);
    assert!(report["paths"].as_u64().unwrap() >= 13, "{report}");
    // The pen was 0.5 mm wide.
    let pen = report["stroke_width_mm"].as_f64().unwrap();
    assert!((pen - 0.5).abs() < 0.1, "{pen}");
    assert_eq!(report["wrote"][0]["kind"], "svg");
    assert_eq!(report["wrote"][0]["path"], svg.as_str());

    let checked = run(&["export", "check", &svg, "--json"]);
    assert_eq!(checked.status.code(), Some(0), "{}", stderr(&checked));
    let checked = json(&stdout(&checked));
    assert_eq!(checked["layers"][0]["name"], "Pen");
    assert_eq!(checked["layers"][0]["operation"], "score");
    // The American spelling is taken too.
    let output = run(&[
        "trace",
        &fixture("text/block-caps"),
        "--mode",
        "centerline",
        "--width-mm",
        "64",
        "-o",
        &scratch.file("caps.svg"),
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("  Pen        1.20 mm wide, as measured\n"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn clip_art_saved_as_a_jpeg_is_traced_with_its_preview() {
    let scratch = TempDir::new("trace-jpeg");
    let logo = catalog::build("shapes/logo-on-colour").unwrap();
    let file = jpeg::encode(&logo.pixels, &jpeg::Options::default()).unwrap();
    let picture = scratch.write("logo.jpg", &file);
    let (svg, preview) = (scratch.file("logo.svg"), scratch.file("ink.png"));
    let output = run(&[
        "trace",
        &picture,
        "--width-mm",
        "25.6",
        "--ink",
        "auto",
        "--module",
        "blue-20w",
        "--preview",
        &preview,
        "-o",
        &svg,
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&stdout(&output));
    // Navy on cream: the edge of the picture is cream, so the ink is dark.
    assert_eq!(report["ink"], "dark");
    assert_eq!(report["paths"], 2);
    assert_eq!(report["holes"], 1);
    assert_eq!(report["wrote"][0]["kind"], "svg");
    assert_eq!(report["wrote"][1]["kind"], "picture");
    assert_eq!(report["wrote"][1]["size_px"]["width"], 256);
    assert_eq!(scratch.names(), ["ink.png", "logo.jpg", "logo.svg"]);

    // The preview is a picture in black and white, and reads back as one.
    let again = run(&["import", &preview, "--json"]);
    assert_eq!(again.status.code(), Some(0), "{}", stderr(&again));
    assert_eq!(json(&stdout(&again))["layout"], "8-bit grey");
}

#[test]
fn a_level_and_light_ink_are_taken_as_given() {
    let scratch = TempDir::new("trace-level");
    let svg = scratch.file("star.svg");
    // The star is black on white. Taken as light ink, the artwork is the
    // white around it: one shape, the page, with the star as a hole.
    let output = run(&[
        "trace",
        &fixture("shapes/star"),
        "--width-mm",
        "25.6",
        "--ink",
        "light",
        "--threshold",
        "0.4",
        "-o",
        &svg,
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&stdout(&output));
    assert_eq!(report["ink"], "light");
    assert_eq!(report["level"], 0.4);
    assert_eq!(report["paths"], 1);
    assert_eq!(report["holes"], 1);

    // Pixel by pixel, there is no one level to report.
    let output = run(&[
        "trace",
        &fixture("paper/drawing-even"),
        "--mode",
        "centreline",
        "--width-mm",
        "48",
        "--threshold",
        "adaptive",
        "-o",
        &svg,
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(json(&stdout(&output))["level"], serde_json::Value::Null);
}

#[test]
fn a_picture_with_nothing_in_it_is_traced_with_a_note() {
    let scratch = TempDir::new("trace-blank");
    let white = Raster::new(32, 24, u8::MAX).unwrap();
    let blank = scratch.write("blank.png", &png_io::encode(&Pixels::Gray(white)).unwrap());
    let svg = scratch.file("blank.svg");
    let output = run(&["trace", &blank, "--width-mm", "32", "-o", &svg]);
    // An empty drawing is still a drawing: it is written, and said.
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let note = stderr(&output);
    assert!(note.starts_with("note: "), "{note}");
    assert!(
        note.contains("blank.png: nothing was traced; the picture has no dark artwork"),
        "{note}"
    );
    assert!(
        stdout(&output).contains("blank.svg: 32 x 24 mm, 0 layers, 0 paths\n"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn the_size_to_engrave_at_is_needed_and_checked() {
    let scratch = TempDir::new("trace-size");
    let svg = scratch.file("out.svg");
    let star = fixture("shapes/star");
    let refused = |extra: &[&str], expected: &str| {
        let mut args = vec!["trace", star.as_str(), "-o", svg.as_str()];
        args.extend_from_slice(extra);
        let output = run(&args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{extra:?}: {}",
            stderr(&output)
        );
        assert_eq!(stdout(&output), "", "{extra:?}");
        assert!(
            stderr(&output).contains(expected),
            "{extra:?}: {}",
            stderr(&output)
        );
    };
    refused(&[], "give --width-mm or --height-mm");
    refused(&["--width-mm", "20", "--height-mm", "20"], "not both");
    refused(&["--width-mm", "0"], "width-mm: must be greater than zero");
    refused(
        &["--height-mm", "-3"],
        "height-mm: must be greater than zero",
    );
    refused(
        &["--width-mm", "20", "--threshold", "2"],
        "a level between 0",
    );
    refused(
        &["--width-mm", "20", "--module", "green-9w"],
        "green-9w is not a module of xTool S1",
    );
    refused(
        &["--width-mm", "20", "--min-feature-mm", "-1"],
        "min-feature-mm: must be zero or greater",
    );
    refused(
        &["--width-mm", "20", "--tolerance-px", "0"],
        "tolerance_px: must be greater than zero",
    );
    refused(
        &["--width-mm", "20", "--preview", svg.as_str()],
        "the preview and the SVG cannot be one file",
    );
    // Nothing was written by any of them.
    assert!(scratch.names().is_empty(), "{:?}", scratch.names());
}

#[test]
fn what_is_not_a_picture_is_a_failure_and_the_input_is_never_replaced() {
    let scratch = TempDir::new("trace-refused");
    let words = scratch.write("notes.txt", b"not a picture");
    let output = run(&[
        "trace",
        &words,
        "--width-mm",
        "20",
        "-o",
        &scratch.file("out.svg"),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("notes.txt: it is not a PNG, JPEG or HEIC file"),
        "{}",
        stderr(&output)
    );

    let star = catalog::build("shapes/star").unwrap();
    let file = jpeg::encode(&star.pixels, &jpeg::Options::default()).unwrap();
    let picture = scratch.write("star.jpg", &file);
    let output = run(&["trace", &picture, "--width-mm", "20", "-o", &picture]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("is the input; writing the result there would replace it"),
        "{}",
        stderr(&output)
    );
    assert_eq!(std::fs::read(&picture).unwrap(), file);
    assert_eq!(scratch.names(), ["notes.txt", "star.jpg"]);
}

#[test]
fn trace_has_help_that_names_both_modes() {
    let output = run(&["trace", "--help"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let help = stdout(&output);
    assert!(help.contains("Usage: emberline-cli trace"), "{help}");
    for word in ["outline", "centreline", "--width-mm", "--preview"] {
        assert!(help.contains(word), "{word} is not in:\n{help}");
    }
    let output = run(&["trace"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("<FILE>"), "{}", stderr(&output));
}

#[test]
fn a_drawing_in_shadow_is_flattened_before_it_is_traced() {
    let scratch = TempDir::new("trace-flatten");
    let (svg, prepared) = (scratch.file("drawing.svg"), scratch.file("flat.png"));
    let traced = |extra: &[&str]| {
        let shadow = fixture("paper/drawing-shadow");
        let mut args = vec![
            "trace",
            shadow.as_str(),
            "--mode",
            "centreline",
            "--width-mm",
            "48",
            "-o",
            svg.as_str(),
            "--json",
        ];
        args.extend_from_slice(extra);
        let output = run(&args);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        json(&stdout(&output))
    };
    // As it is, the automatic threshold traces the shadow.
    let shadow = traced(&[]);
    assert_eq!(shadow["flattened"], serde_json::Value::Null);
    assert!(shadow["segments"].as_u64().unwrap() > 1000, "{shadow}");

    // Flattened, it traces the drawing: the strokes of the drawing in even
    // light, the sun and the letter O closed.
    let flat = traced(&["--flatten", "--prepared", &prepared]);
    assert_eq!(flat["loops"], 2);
    assert!(flat["segments"].as_u64().unwrap() < 70, "{flat}");
    let pen = flat["stroke_width_mm"].as_f64().unwrap();
    assert!((pen - 0.5).abs() < 0.1, "{pen}");
    // The far corner of the page had a quarter of the light of the near one
    // or less.
    let report = &flat["flattened"];
    assert_eq!(report["tile_px"], 45);
    let (brightest, darkest) = (
        report["brightest"].as_f64().unwrap(),
        report["darkest"].as_f64().unwrap(),
    );
    assert!(darkest / brightest < 0.35, "{report}");
    assert_eq!(flat["wrote"][1]["kind"], "picture");
    assert_eq!(flat["wrote"][1]["path"], prepared.as_str());

    // The prepared picture is the page in even light: its corners, bare
    // paper in the photograph at anything from 120 to 235, are white.
    let picture = png_io::decode(&std::fs::read(&prepared).unwrap()).unwrap();
    let Pixels::Gray(page) = picture else {
        panic!("the prepared picture is grey");
    };
    assert_eq!((page.width(), page.height()), (480, 360));
    for (x, y) in [(4u32, 4u32), (475, 4), (4, 355), (475, 355)] {
        assert!(page[(x, y)] > 235, "({x}, {y}) is {}", page[(x, y)]);
    }

    // In words, for a person.
    let output = run(&[
        "trace",
        &fixture("paper/pencil-faint"),
        "--mode",
        "centreline",
        "--width-mm",
        "48",
        "--flatten",
        "-o",
        &svg,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("  Light      evened out; "), "{text}");
    assert!(text.contains("its grain was blurred by 1.1 px"), "{text}");
}

#[test]
fn the_prepared_picture_needs_something_done_and_a_file_of_its_own() {
    let scratch = TempDir::new("trace-prepared");
    let svg = scratch.file("out.svg");
    let star = fixture("shapes/star");
    let refused = |extra: &[&str], expected: &str| {
        let mut args = vec![
            "trace",
            star.as_str(),
            "--width-mm",
            "20",
            "-o",
            svg.as_str(),
        ];
        args.extend_from_slice(extra);
        let output = run(&args);
        assert_eq!(output.status.code(), Some(2), "{extra:?}");
        assert!(
            stderr(&output).contains(expected),
            "{extra:?}: {}",
            stderr(&output)
        );
    };
    let other = scratch.file("other.png");
    refused(
        &["--prepared", &other],
        "give --flatten or --straighten as well",
    );
    refused(
        &["--flatten", "--prepared", &svg],
        "the prepared picture and the SVG cannot be one file",
    );
    refused(
        &["--flatten", "--preview", &other, "--prepared", &other],
        "the prepared picture and the preview cannot be one file",
    );
    refused(
        &["--flatten", "--prepared", &star],
        "is the input; writing the result there would replace it",
    );
    assert!(scratch.names().is_empty(), "{:?}", scratch.names());
}

#[test]
fn a_page_photographed_at_an_angle_is_found_and_straightened() {
    let scratch = TempDir::new("trace-straighten");
    let (svg, prepared) = (scratch.file("drawing.svg"), scratch.file("page.png"));
    let slanted = fixture("paper/drawing-perspective");
    // The page is 48 x 36 mm; with both sides given it is redrawn in that
    // shape.
    let output = run(&[
        "trace",
        &slanted,
        "--mode",
        "centreline",
        "--width-mm",
        "48",
        "--height-mm",
        "36",
        "--straighten",
        "auto",
        "--flatten",
        "--prepared",
        &prepared,
        "-o",
        &svg,
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&stdout(&output));
    // The corners the fixture's page was photographed at.
    let page = &report["page"];
    assert_eq!(page["found"], true);
    let truth = [[70.0, 40.0], [420.0, 62.0], [446.0, 318.0], [38.0, 300.0]];
    for (corner, [x, y]) in truth.iter().enumerate() {
        let found = &page["corners"][corner];
        let (dx, dy) = (
            found[0].as_f64().unwrap() - x,
            found[1].as_f64().unwrap() - y,
        );
        assert!(dx.abs() < 0.1 && dy.abs() < 0.1, "corner {corner}: {found}");
    }
    // As wide as its longer side appears, and three quarters as high.
    assert_eq!(page["size_px"]["width"], 408);
    assert_eq!(page["size_px"]["height"], 306);
    assert_eq!(report["size_px"]["width"], 408);
    assert_eq!(report["size_mm"]["width"], 48.0);
    assert_eq!(report["size_mm"]["height"], 36.0);
    // The drawing: the strokes of the drawing in even light, its two loops,
    // its pen.
    assert_eq!(report["loops"], 2);
    assert_eq!(report["paths"], 19);
    let pen = report["stroke_width_mm"].as_f64().unwrap();
    assert!((pen - 0.5).abs() < 0.1, "{pen}");
    assert_eq!(report["wrote"][1]["size_px"]["width"], 408);

    let checked = run(&["export", "check", &svg, "--json"]);
    assert_eq!(checked.status.code(), Some(0), "{}", stderr(&checked));
    assert_eq!(json(&stdout(&checked))["size_mm"]["height"], 36.0);

    // The corners given, and one side: the page's shape is then as its
    // sides appear, a little wider than it was.
    let output = run(&[
        "trace",
        &slanted,
        "--mode",
        "centreline",
        "--width-mm",
        "48",
        "--straighten",
        "70,40,420,62,446,318,38,300",
        "--flatten",
        "--ink",
        "auto",
        "-o",
        &svg,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("drawing-perspective.png: centreline trace, 408 x 262 px to be engraved at"),
        "{text}"
    );
    assert!(
        text.contains(
            "  Page       given at (70.0, 40.0), (420.0, 62.0), (446.0, 318.0), (38.0, 300.0); \
             redrawn square\n"
        ),
        "{text}"
    );
    // The desk is dark and so is the pen: guessed from the page, not from
    // the photograph's edge, the ink is the pen.
    assert!(text.contains("  Ink        dark, "), "{text}");
}

#[test]
fn a_page_that_cannot_be_straightened_is_refused() {
    let scratch = TempDir::new("trace-no-page");
    let svg = scratch.file("out.svg");
    let refused = |picture: &str, straighten: &str, expected: &str| {
        let output = run(&[
            "trace",
            picture,
            "--width-mm",
            "48",
            "--straighten",
            straighten,
            "-o",
            &svg,
        ]);
        assert_eq!(output.status.code(), Some(2), "{straighten}");
        assert!(
            stderr(&output).contains(expected),
            "{straighten}: {}",
            stderr(&output)
        );
    };
    // The page fills this photograph: there is none to find.
    let even = fixture("paper/drawing-even");
    refused(&even, "auto", "no page was found in the picture");
    refused(&even, "1,2,3", "four corners are eight numbers");
    refused(&even, "here", "give `auto`, or the page's four corners");
    // The wrong way round.
    refused(
        &even,
        "38,300,446,318,420,62,70,40",
        "in the order top-left, top-right, bottom-right, bottom-left",
    );
    assert!(scratch.names().is_empty(), "{:?}", scratch.names());
}

#[test]
fn strokes_and_gaps_too_thin_for_the_laser_are_reported_and_thickened() {
    let scratch = TempDir::new("trace-features");
    let (svg, marked) = (scratch.file("bars.svg"), scratch.file("marked.png"));
    let bars = fixture("shapes/thin-lines");
    // Bars and gaps from 0.8 mm down, for a laser that holds 0.3 mm.
    let output = run(&[
        "trace",
        &bars,
        "--width-mm",
        "38.4",
        "--min-feature-mm",
        "0.3",
        "--highlight",
        &marked,
        "-o",
        &svg,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains(
            "  Features   2 strokes thinner than 0.30 mm (the thinnest 0.10 mm) and 3 gaps \
             narrower (the narrowest 0.10 mm)\n"
        ),
        "{text}"
    );
    assert!(!text.contains("Thickened"), "{text}");
    assert!(
        stderr(&output).contains("too fine for the laser to hold; --highlight FILE shows where"),
        "{}",
        stderr(&output)
    );
    assert!(text.contains("marked.png"), "{text}");

    // Thickened, nothing is left, and nothing more is said about it.
    let output = run(&[
        "trace",
        &bars,
        "--width-mm",
        "38.4",
        "--min-feature-mm",
        "0.3",
        "--thicken",
        "both",
        "-o",
        &svg,
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    let report = json(&stdout(&output));
    assert_eq!(report["min_feature_mm"], 0.3);
    assert_eq!(report["features"]["thin_strokes"], 2);
    assert_eq!(report["features"]["narrow_gaps"], 3);
    assert_eq!(report["thickened"]["what"], "both");
    assert_eq!(report["thickened"]["left"]["thin_strokes"], 0);
    assert_eq!(report["thickened"]["left"]["narrow_gaps"], 0);
    // Four bars above and five pairs below, the closest pair apart again.
    assert_eq!(report["paths"], 14);

    // Strokes alone leaves the gaps, and says so.
    let output = run(&[
        "trace",
        &bars,
        "--width-mm",
        "38.4",
        "--min-feature-mm",
        "0.3",
        "--thicken",
        "strokes",
        "-o",
        &svg,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains(
            "  Thickened  strokes; left: 3 gaps narrower than 0.30 mm (the narrowest 0.10 mm)\n"
        ),
        "{}",
        stdout(&output)
    );

    // A board with nothing thin in it. By a module's spot, 0.08 mm, this
    // picture is too coarse to say, and that is what is said.
    let board = fixture("shapes/checkerboard");
    for (how, size, expected) in [
        (
            "--min-feature-mm",
            "0.3",
            "  Features   nothing thinner than 0.30 mm\n",
        ),
        (
            "--module",
            "blue-20w",
            "  Features   not checked: 0.08 mm is under a pixel and a half of this picture\n",
        ),
    ] {
        let output = run(&["trace", &board, "--width-mm", "32", how, size, "-o", &svg]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        assert_eq!(stderr(&output), "");
        assert!(stdout(&output).contains(expected), "{}", stdout(&output));
    }
}

#[test]
fn thickening_needs_an_outline_trace_and_a_minimum_feature() {
    let scratch = TempDir::new("trace-thicken-refused");
    let svg = scratch.file("out.svg");
    let bars = fixture("shapes/thin-lines");
    let refused = |extra: &[&str], expected: &str| {
        let mut arguments = vec!["trace", bars.as_str(), "--width-mm", "38.4", "-o", &svg];
        arguments.extend_from_slice(extra);
        let output = run(&arguments);
        assert_eq!(output.status.code(), Some(2), "{extra:?}");
        assert!(
            stderr(&output).contains(expected),
            "{extra:?}: {}",
            stderr(&output)
        );
    };
    refused(&["--thicken", "both"], "give --min-feature-mm or --module");
    let marked = scratch.file("marked.png");
    refused(
        &["--highlight", &marked],
        "give --min-feature-mm or --module",
    );
    refused(
        &[
            "--mode",
            "centreline",
            "--min-feature-mm",
            "0.3",
            "--thicken",
            "strokes",
        ],
        "the minimum-feature check is for an outline trace",
    );
    refused(
        &["--min-feature-mm", "0.3", "--highlight", &svg],
        "the marked picture and the SVG cannot be one file",
    );
    assert!(scratch.names().is_empty(), "{:?}", scratch.names());
}

#[test]
fn artwork_in_flat_tones_is_traced_to_a_layer_for_each() {
    let scratch = TempDir::new("trace-tones");
    let svg = scratch.file("wedge.svg");
    // A step wedge of 16 flat bands from black to white, in four tones and
    // the paper: each tone is a block of bands.
    let wedge = fixture("ramps/steps-16");
    let output = run(&[
        "trace",
        &wedge,
        "--mode",
        "tones",
        "--tones",
        "4",
        "--width-mm",
        "40",
        "-o",
        &svg,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    let text = stdout(&output);
    assert!(
        text.contains("steps-16.png: multi-tone trace, 512 x 64 px to be engraved at"),
        "{text}"
    );
    assert!(
        text.contains("  Ink        dark, in tones divided at 0.167, 0.367, 0.567, 0.767\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "  Tone 1     lightness 0.07, 19% of the picture: 1 shape with 0 holes, in 4 lines \
             and curves\n"
        ),
        "{text}"
    );
    assert!(text.contains("  Tone 4     lightness 0.67, "), "{text}");
    assert!(
        text.contains("  Traced     4 shapes with 0 holes, in 16 lines and curves\n"),
        "{text}"
    );
    assert!(text.contains("4 layers, 4 paths"), "{text}");

    // The SVG reads back with its four layers.
    let checked = run(&["export", "check", &svg, "--json"]);
    assert_eq!(checked.status.code(), Some(0), "{}", stderr(&checked));
    let read = json(&stdout(&checked));
    assert_eq!(read["layers"].as_array().unwrap().len(), 4, "{read}");

    // Three tones unless told, the layers named as asked, as JSON.
    let output = run(&[
        "trace",
        &fixture("ramps/patches"),
        "--mode",
        "tones",
        "--width-mm",
        "40",
        "--layer",
        "Grey",
        "-o",
        &svg,
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&stdout(&output));
    assert_eq!(report["mode"], "tones");
    assert_eq!(report["level"], serde_json::Value::Null);
    assert_eq!(report["levels"].as_array().unwrap().len(), 3);
    let tones = report["tones"].as_array().unwrap();
    assert_eq!(tones.len(), 3);
    assert_eq!(tones[0]["name"], "Grey 1");
    assert_eq!(tones[2]["name"], "Grey 3");
    assert_eq!(tones[1]["shapes"], 1);
    let lightness = tones[1]["lightness"].as_f64().unwrap();
    assert!((lightness - 0.5).abs() < 0.01, "{lightness}");
    assert_eq!(report["paths"], 3);
}

#[test]
fn a_multi_tone_trace_refuses_what_it_has_no_use_for() {
    let scratch = TempDir::new("trace-tones-refused");
    let svg = scratch.file("out.svg");
    let wedge = fixture("ramps/steps-16");
    let refused = |extra: &[&str], expected: &str| {
        let mut arguments = vec!["trace", wedge.as_str(), "--width-mm", "40", "-o", &svg];
        arguments.extend_from_slice(extra);
        let output = run(&arguments);
        assert_eq!(output.status.code(), Some(2), "{extra:?}");
        assert!(
            stderr(&output).contains(expected),
            "{extra:?}: {}",
            stderr(&output)
        );
    };
    refused(&["--tones", "3"], "give --mode tones as well");
    refused(&["--mode", "tones", "--tones", "5"], "must be from 2 to 4");
    refused(&["--mode", "tones", "--tones", "1"], "must be from 2 to 4");
    refused(
        &["--mode", "tones", "--threshold", "0.5"],
        "the levels of a multi-tone trace are found from the picture",
    );
    let preview = scratch.file("preview.png");
    refused(
        &["--mode", "tones", "--preview", &preview],
        "a multi-tone trace has several",
    );
    refused(
        &[
            "--mode",
            "tones",
            "--min-feature-mm",
            "0.3",
            "--thicken",
            "both",
        ],
        "the minimum-feature check is for an outline trace",
    );
    assert!(scratch.names().is_empty(), "{:?}", scratch.names());
}

#[test]
fn the_ink_of_a_straightened_page_is_guessed_from_the_page() {
    // The perspective fixture in the negative: chalk on a slate, lying on
    // a light table. The photograph's edge is light table, the page is
    // dark, and the artwork is the light side of the page.
    let scratch = TempDir::new("trace-slate");
    let svg = scratch.file("slate.svg");
    let fixture = catalog::build("paper/drawing-perspective").unwrap();
    let Pixels::Gray(photo) = &fixture.pixels else {
        panic!("the fixture is grey");
    };
    let negative = photo.map(|&value| u8::MAX - value);
    let slate = scratch.write(
        "slate.png",
        &png_io::encode(&Pixels::Gray(negative)).unwrap(),
    );
    let output = run(&[
        "trace",
        &slate,
        "--mode",
        "centreline",
        "--width-mm",
        "48",
        "--height-mm",
        "36",
        "--straighten",
        "auto",
        "--flatten",
        "--ink",
        "auto",
        "-o",
        &svg,
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&stdout(&output));
    assert_eq!(report["ink"], "light");
    assert_eq!(report["page"]["found"], true);
    // The drawing, and no frame round it.
    assert_eq!(report["paths"], 19);
    assert_eq!(report["loops"], 2);
}
