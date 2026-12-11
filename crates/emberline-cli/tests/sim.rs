//! `emberline-cli sim`: the burn preview, the cards, reading a card back and
//! the logbook, from the command line.

mod common;

use std::process::Output;

use common::{TempDir, run, stderr, stdout};
use ember_core::color;
use ember_core::job::{Job, Operation};
use ember_core::material::Material;
use ember_core::raster::{BitImage, BurnRaster, Picture};
use ember_core::units::LineInterval;
use ember_export::{png, svg};
use ember_sim::card::ramp::RampTicket;
use ember_sim::logbook::LogbookEntry;
use ember_sim::preview::Appearance;
use ember_sim::readback::Reading;

fn ok(output: &Output) {
    assert_eq!(output.status.code(), Some(0), "{}", stderr(output));
}

fn json(output: &Output) -> serde_json::Value {
    ok(output);
    serde_json::from_str(&stdout(output))
        .unwrap_or_else(|error| panic!("{error}: {}", stdout(output)))
}

fn document<T: ember_core::json::Document>(path: &str) -> T {
    let text = std::fs::read_to_string(path).unwrap();
    ember_core::json::from_json(&text).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn picture(path: &str) -> Picture {
    ember_import::read(path)
        .unwrap_or_else(|error| panic!("{path}: {error}"))
        .picture
}

/// The mean luminance of a picture, in linear light.
fn mean_luminance(picture: &Picture) -> f64 {
    let luminance = picture.luminance();
    let values = luminance.as_slice();
    values.iter().map(|&value| f64::from(value)).sum::<f64>() / values.len() as f64
}

fn luminance_of(rgb: [u8; 3]) -> f64 {
    color::luminance(rgb)
}

fn wood() -> Material {
    Material::builtin()
        .into_iter()
        .find(|material| material.id.as_str() == "wood")
        .unwrap()
}

/// Writes a grey ramp card at `lines` lines per cm into `folder`, and
/// returns the card's file and its ticket.
fn ramp(scratch: &TempDir, folder: &str, lines: u32, extra: &[&str]) -> (String, String) {
    let folder = scratch.file(folder);
    let lines_text = lines.to_string();
    let mut args = vec![
        "sim",
        "card",
        "ramp",
        "-o",
        &folder,
        "--lines-per-cm",
        &lines_text,
    ];
    args.extend_from_slice(extra);
    ok(&run(&args));
    let kind = if extra.contains(&"--grayscale") {
        "power"
    } else {
        "dots"
    };
    let stem = format!("{folder}/ramp-{kind}-{lines}");
    (format!("{stem}.png"), format!("{stem}.json"))
}

#[test]
fn sim_and_each_of_its_commands_have_help() {
    for args in [
        &["sim", "--help"][..],
        &["sim", "preview", "--help"],
        &["sim", "compare", "--help"],
        &["sim", "card", "--help"],
        &["sim", "card", "ramp", "--help"],
        &["sim", "card", "dither", "--help"],
        &["sim", "card", "intervals", "--help"],
        &["sim", "card", "legibility", "--help"],
        &["sim", "read", "--help"],
        &["sim", "logbook", "--help"],
        &["sim", "logbook", "record", "--help"],
        &["sim", "logbook", "show", "--help"],
        &["sim", "logbook", "list", "--help"],
        &["sim", "logbook", "apply", "--help"],
    ] {
        let output = run(args);
        ok(&output);
        assert!(
            stdout(&output).contains("Usage: emberline-cli sim"),
            "{args:?}"
        );
    }
    // The preview says once, plainly, that it is a model.
    let help = stdout(&run(&["sim", "preview", "--help"]));
    assert!(
        help.contains("The preview is a model, not a promise"),
        "{help}"
    );
}

#[test]
fn a_ramp_card_is_written_with_its_ticket_and_its_steps() {
    let scratch = TempDir::new("sim-card-ramp");
    let folder = scratch.file("card");
    let output = run(&[
        "--json",
        "sim",
        "card",
        "ramp",
        "-o",
        &folder,
        "--steps",
        "11",
        "--note",
        "Wood 60% 150 mm/s",
    ]);
    let report = json(&output);
    assert_eq!(stderr(&output), "");
    // Left out, the line interval matches the blue laser's spot.
    assert_eq!(
        common::names_in(&folder),
        ["ramp-dots-125.json", "ramp-dots-125.png"]
    );
    let card = format!("{folder}/ramp-dots-125.png");
    png::inspect_file(&card).unwrap();
    let raster = png::read_burn_file(&card).unwrap();
    assert_eq!(raster.operation(), Operation::DitherEngrave);
    assert_eq!(raster.pitch, LineInterval::offered(125).unwrap());
    let ticket: RampTicket = document(&format!("{folder}/ramp-dots-125.json"));
    ticket.validate().unwrap();
    assert_eq!(ticket.steps.len(), 11);
    assert_eq!(ticket.line_interval_mm, raster.pitch);
    assert_eq!(report["wrote"].as_array().unwrap().len(), 2);
    assert!(
        report["sheets"][0]["how"]
            .as_str()
            .unwrap()
            .contains("Passthrough, 125 lines per cm")
    );
    assert!(report["steps"].as_array().unwrap().len() >= 3);

    // In power, and as text.
    let output = run(&[
        "sim",
        "card",
        "ramp",
        "-o",
        &folder,
        "--grayscale",
        "--lines-per-cm",
        "100",
    ]);
    ok(&output);
    let text = stdout(&output);
    assert!(text.starts_with("Grey ramp in power"), "{text}");
    assert!(text.contains("engrave it: bitmap mode Grayscale, 100 lines per cm"));
    assert!(text.contains("then:\n  1. "), "{text}");
    let raster = png::read_burn_file(format!("{folder}/ramp-power-100.png")).unwrap();
    assert_eq!(raster.operation(), Operation::GrayscaleEngrave);

    // What does not make a card is refused before anything is written.
    for (args, says) in [
        (&["--steps", "1"][..], "steps"),
        (&["--patch-mm", "50"], "patch_mm"),
        (&["--lines-per-cm", "301"], "lines"),
        (
            &["--note", "a note far too long to be lettered on a card"],
            "note",
        ),
    ] {
        let elsewhere = scratch.file("refused");
        let mut all = vec!["sim", "card", "ramp", "-o", &elsewhere];
        all.extend_from_slice(args);
        let output = run(&all);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?}: {}",
            stderr(&output)
        );
        assert!(
            stderr(&output).contains(says),
            "{args:?}: {}",
            stderr(&output)
        );
        assert!(!std::path::Path::new(&elsewhere).exists(), "{args:?}");
    }
}

#[test]
fn a_burned_ramp_read_back_yields_the_tone_curve_the_preview_predicts() {
    let scratch = TempDir::new("sim-roundtrip");
    // At the interval that matches the spot, dots neither overlap nor leave
    // gaps: what is asked is what marks.
    let (card, ticket) = ramp(&scratch, "matched", 125, &[]);
    let photo = scratch.file("matched.png");
    ok(&run(&[
        "sim",
        "preview",
        &card,
        "-o",
        &photo,
        "--material",
        "wood",
        "--width",
        "900",
    ]));
    let out = scratch.file("matched-reading.json");
    let report = json(&run(&[
        "--json", "sim", "read", &photo, "--ticket", &ticket, "-o", &out,
    ]));
    let reading: Reading = document(&out);
    assert!(reading.dot_gain().abs() < 0.02, "{}", reading.dot_gain());
    assert_eq!(report["dot_gain"], reading.dot_gain());
    assert_eq!(reading.operation, Operation::DitherEngrave);
    assert_eq!(
        reading.line_interval_mm,
        LineInterval::offered(125).unwrap()
    );
    // The material's colours are read off the photo.
    let look = reading.appearance.unwrap();
    let wood_look = Appearance::of(&wood());
    for (read, drawn) in [
        (look.untouched, wood_look.untouched),
        (look.marked, wood_look.marked),
    ] {
        for channel in 0..3 {
            assert!(
                read[channel].abs_diff(drawn[channel]) <= 3,
                "{read:?} {drawn:?}"
            );
        }
    }

    // Finer than the spot, the passes overlap and mid-tones come out
    // darker: the reading says so, as dot gain.
    let (card, ticket) = ramp(&scratch, "fine", 250, &[]);
    let photo = scratch.file("fine.png");
    ok(&run(&[
        "sim",
        "preview",
        &card,
        "-o",
        &photo,
        "--material",
        "wood",
        "--width",
        "900",
    ]));
    let out = scratch.file("fine-reading.json");
    let output = run(&["sim", "read", &photo, "--ticket", &ticket, "-o", &out]);
    ok(&output);
    let reading: Reading = document(&out);
    assert!(reading.dot_gain() > 0.1, "{}", reading.dot_gain());
    let text = stdout(&output);
    assert!(
        text.starts_with("the tone curve of a dithered engrave at 0.04 mm (250 lines/cm):\n"),
        "{text}"
    );
    assert!(text.contains("dot gain +0."), "{text}");
    assert!(text.contains("emberline.ramp-reading"), "{text}");

    // A photo with the card somewhere in it is read from its corners.
    let source = picture(&photo).to_rgba8();
    let (width, height) = (source.width(), source.height());
    let framed = ember_core::raster::RgbImage::from_fn(width + 100, height + 60, |x, y| {
        if (50..50 + width).contains(&x) && (30..30 + height).contains(&y) {
            let [r, g, b, _] = source[(x - 50, y - 30)];
            [r, g, b]
        } else {
            [128, 128, 128]
        }
    })
    .unwrap();
    let framed_path = scratch.write(
        "framed.png",
        &png::write_picture(&Picture::Rgb8(framed)).unwrap(),
    );
    let corners = format!(
        "50,30,{},30,{},{},50,{}",
        50 + width,
        50 + width,
        30 + height,
        30 + height
    );
    let out = scratch.file("framed-reading.json");
    ok(&run(&[
        "sim",
        "read",
        &framed_path,
        "--ticket",
        &ticket,
        "-o",
        &out,
        "--corners",
        &corners,
    ]));
    let framed_reading: Reading = document(&out);
    assert!((framed_reading.dot_gain() - reading.dot_gain()).abs() < 0.02);

    // Or the card is found in it, by its corner squares.
    let out = scratch.file("found-reading.json");
    let output = run(&[
        "sim",
        "read",
        &framed_path,
        "--ticket",
        &ticket,
        "-o",
        &out,
        "--find-card",
        "--json",
    ]);
    ok(&output);
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    let found = &report["found"];
    assert_eq!(found["measured"], true, "{report}");
    let truth = [
        (50, 30),
        (50 + width, 30),
        (50 + width, 30 + height),
        (50, 30 + height),
    ];
    for (corner, (x, y)) in found["corners"].as_array().unwrap().iter().zip(truth) {
        let (cx, cy) = (corner["x"].as_f64().unwrap(), corner["y"].as_f64().unwrap());
        assert!(
            (cx - f64::from(x)).abs() < 1.0 && (cy - f64::from(y)).abs() < 1.0,
            "{corner} against {x},{y}"
        );
    }
    let found_reading: Reading = document(&out);
    assert!((found_reading.dot_gain() - reading.dot_gain()).abs() < 0.02);
    // In words, it says where.
    let output = run(&[
        "sim",
        "read",
        &framed_path,
        "--ticket",
        &ticket,
        "-o",
        &out,
        "--find-card",
    ]);
    ok(&output);
    assert!(
        stdout(&output).starts_with("the card was found in the photo at 50."),
        "{}",
        stdout(&output)
    );
    // A photo without the card says so, and how to go on.
    let blank = ember_core::raster::RgbImage::from_fn(600, 400, |_, _| [128, 128, 128]).unwrap();
    let blank_path = scratch.write(
        "blank.png",
        &png::write_picture(&Picture::Rgb8(blank)).unwrap(),
    );
    let output = run(&[
        "sim",
        "read",
        &blank_path,
        "--ticket",
        &ticket,
        "-o",
        &out,
        "--find-card",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("--corners"), "{}", stderr(&output));
    // Corners are found or given, not both.
    let output = run(&[
        "sim",
        "read",
        &framed_path,
        "--ticket",
        &ticket,
        "-o",
        &out,
        "--find-card",
        "--corners",
        &corners,
    ]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn a_ramp_counted_by_eye_yields_a_tone_curve() {
    let scratch = TempDir::new("sim-by-eye");
    let (_, ticket) = ramp(&scratch, "card", 125, &["--steps", "11"]);
    let out = scratch.file("reading.json");
    let output = run(&[
        "sim", "read", "--ticket", &ticket, "--first", "3", "--last", "7", "-o", &out,
    ]);
    ok(&output);
    let reading: Reading = document(&out);
    // Nothing up to the patch before the first, everything from the patch
    // after the last: patches 2 and 8, whose shares of dots are what the
    // ticket says (a whole number of a screen tile's dots, about 20% and
    // 80%).
    let card: RampTicket = document(&ticket);
    let (before, after) = (card.steps[2].burn, card.steps[8].burn);
    assert!((before - 0.2).abs() < 0.005 && (after - 0.8).abs() < 0.005);
    assert_eq!(
        reading.tone_curve.points(),
        [(0.0, 0.0), (before, 0.0), (after, 1.0), (1.0, 1.0)]
    );
    assert_eq!(reading.appearance, None);
    // A count that does not fit the card is refused, naming the field.
    let output = run(&[
        "sim", "read", "--ticket", &ticket, "--first", "3", "--last", "10", "-o", &out,
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("last"), "{}", stderr(&output));
    // Neither a photo nor a count: nothing to read.
    let output = run(&["sim", "read", "--ticket", &ticket, "-o", &out]);
    assert_eq!(output.status.code(), Some(2));
    // Both: refused.
    let output = run(&[
        "sim", "read", &ticket, "--ticket", &ticket, "--first", "3", "--last", "7", "-o", &out,
    ]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn the_preview_draws_light_and_dark_burns_the_right_way_round() {
    let scratch = TempDir::new("sim-burn-types");
    let (card, _) = ramp(&scratch, "card", 125, &[]);
    let legibility = scratch.file("legibility");
    ok(&run(&["sim", "card", "legibility", "-o", &legibility]));
    let art = format!("{legibility}/legibility-filled.svg");
    for file in [&card, &art] {
        for (material, burns) in [("wood", "dark"), ("slate", "light")] {
            let out = scratch.file(&format!("{material}.png"));
            let report = json(&run(&[
                "--json",
                "sim",
                "preview",
                file,
                "-o",
                &out,
                "--material",
                material,
            ]));
            let mean_mark = report["mean_mark"].as_f64().unwrap();
            assert!(mean_mark > 0.02 && mean_mark < 0.9, "{file} {mean_mark}");
            let look = Appearance::of(
                &Material::builtin()
                    .into_iter()
                    .find(|m| m.id.as_str() == material)
                    .unwrap(),
            );
            let shown = mean_luminance(&picture(&out));
            let bare = luminance_of(look.untouched);
            if burns == "dark" {
                assert!(shown < bare - 0.01, "{file} on {material}");
            } else {
                assert!(shown > bare + 0.01, "{file} on {material}");
            }
            // And the same with only the burn result given.
            let out_burns = scratch.file(&format!("{material}-burns.png"));
            ok(&run(&[
                "sim", "preview", file, "-o", &out_burns, "--burns", burns,
            ]));
            let shown = mean_luminance(&picture(&out_burns));
            let bare = luminance_of(Appearance::of_burn_result(look.burns()).untouched);
            assert!(
                if burns == "dark" {
                    shown < bare
                } else {
                    shown > bare
                },
                "{file} --burns {burns}"
            );
        }
    }
    // The picture is as wide as asked, and a part of the file can be shown
    // close in.
    let out = scratch.file("close.png");
    ok(&run(&[
        "sim",
        "preview",
        &card,
        "-o",
        &out,
        "--material",
        "wood",
        "--width",
        "300",
        "--area",
        "10,10,5,2",
    ]));
    let close = picture(&out);
    assert_eq!(
        (close.size().width, close.size().height),
        (300, 120),
        "5 by 2 mm at 60 pixels a millimetre"
    );
    // Nothing is said on standard error for a plain preview.
    let output = run(&["sim", "preview", &card, "-o", &out, "--material", "wood"]);
    assert_eq!(stderr(&output), "");
    assert!(stdout(&output).contains("% of the surface shown is marked\n"));
}

#[test]
fn the_preview_is_held_to_a_measured_tone_curve_for_its_own_interval() {
    let scratch = TempDir::new("sim-tone");
    let (card, ticket) = ramp(&scratch, "card", 125, &["--steps", "11"]);
    let strong = scratch.file("strong.json");
    // By eye, everything from the half-way patch looks the same: strong
    // dot gain.
    ok(&run(&[
        "sim", "read", "--ticket", &ticket, "--first", "1", "--last", "4", "-o", &strong,
    ]));
    let plain = json(&run(&[
        "--json",
        "sim",
        "preview",
        &card,
        "-o",
        &scratch.file("plain.png"),
        "--material",
        "wood",
    ]));
    assert_eq!(plain["tone_curve"], serde_json::Value::Null);
    let output = run(&[
        "--json",
        "sim",
        "preview",
        &card,
        "-o",
        &scratch.file("held.png"),
        "--material",
        "wood",
        "--reading",
        &strong,
    ]);
    let held = json(&output);
    assert_eq!(held["tone_curve"], "reading");
    assert!(
        held["mean_mark"].as_f64().unwrap() > plain["mean_mark"].as_f64().unwrap() + 0.03,
        "{held} {plain}"
    );

    // A reading belongs to the interval it was burned at.
    let (other, _) = ramp(&scratch, "other", 100, &[]);
    let output = run(&[
        "--json",
        "sim",
        "preview",
        &other,
        "-o",
        &scratch.file("other.png"),
        "--material",
        "wood",
        "--reading",
        &strong,
    ]);
    let report = json(&output);
    assert_eq!(report["tone_curve"], serde_json::Value::Null);
    assert!(
        stderr(&output).contains("its tone curve is not used"),
        "{}",
        stderr(&output)
    );

    // From a job whose layer holds the curve.
    let reading: Reading = document(&strong);
    let mut job = Job::example();
    job.layers[0].tone_curve = Some(reading.tone_curve);
    let job_path = scratch.write(
        "job.json",
        ember_core::json::to_json(&job).unwrap().as_bytes(),
    );
    let report = json(&run(&[
        "--json",
        "sim",
        "preview",
        &card,
        "-o",
        &scratch.file("job.png"),
        "--job",
        &job_path,
    ]));
    assert_eq!(report["tone_curve"], "job");
    assert_eq!(report["mean_mark"], held["mean_mark"]);
}

#[test]
fn two_rasters_are_compared_side_by_side() {
    let scratch = TempDir::new("sim-compare");
    let folder = scratch.file("card");
    ok(&run(&[
        "sim",
        "card",
        "intervals",
        "-o",
        &folder,
        "--lines-per-cm",
        "125,250",
    ]));
    let (coarse, fine) = (
        format!("{folder}/interval-dots-125.png"),
        format!("{folder}/interval-dots-250.png"),
    );
    let out = scratch.file("compare.png");
    let report = json(&run(&[
        "--json",
        "sim",
        "compare",
        &coarse,
        &fine,
        "-o",
        &out,
        "--material",
        "wood",
        "--width",
        "400",
    ]));
    let side_by_side = picture(&out);
    assert_eq!(side_by_side.size().width, 400 * 2 + 10);
    let [a, b] = [
        report["mean_marks"][0].as_f64().unwrap(),
        report["mean_marks"][1].as_f64().unwrap(),
    ];
    // The same patches, finer: the overlapping passes mark more.
    assert!(b > a + 0.05, "{a} {b}");
    assert!(report["mean_difference"].as_f64().unwrap() > 0.0);
    // A file compared with itself does not differ.
    let report = json(&run(&[
        "--json", "sim", "compare", &coarse, &coarse, "-o", &out, "--burns", "dark",
    ]));
    assert_eq!(report["mean_difference"], 0.0);
    // Only rasters are compared.
    let legibility = scratch.file("legibility");
    ok(&run(&["sim", "card", "legibility", "-o", &legibility]));
    let output = run(&[
        "sim",
        "compare",
        &coarse,
        &format!("{legibility}/legibility-filled.svg"),
        "-o",
        &out,
        "--burns",
        "dark",
    ]);
    assert_ne!(output.status.code(), Some(0));
}

#[test]
fn the_dither_card_dithers_through_the_photo_pipeline() {
    let scratch = TempDir::new("sim-card-dither");
    let folder = scratch.file("card");
    let output = run(&[
        "sim",
        "card",
        "dither",
        "-o",
        &folder,
        "--material",
        "wood",
        "--methods",
        "floyd-steinberg,bayer,halftone-dot",
    ]);
    ok(&output);
    assert!(
        stdout(&output).starts_with("Dither methods, 3 side by side"),
        "{}",
        stdout(&output)
    );
    let wood = png::read_burn_file(format!("{folder}/dither-125.png")).unwrap();
    // On a material that burns light the picture is inverted, so far more
    // of it is burned.
    let slate_folder = scratch.file("slate");
    ok(&run(&[
        "sim",
        "card",
        "dither",
        "-o",
        &slate_folder,
        "--burns",
        "light",
        "--methods",
        "floyd-steinberg,bayer,halftone-dot",
    ]));
    let slate = png::read_burn_file(format!("{slate_folder}/dither-125.png")).unwrap();
    assert_eq!(wood.size(), slate.size());
    let burned = |raster: &BurnRaster| match &raster.pixels {
        ember_core::raster::BurnPixels::Dithered(bits) => {
            bits.as_slice().iter().filter(|&&on| on).count()
        }
        _ => panic!("the card is dithered"),
    };
    assert_ne!(burned(&wood), burned(&slate));
    // Every method, when none is named.
    let all = scratch.file("all");
    let output = run(&["sim", "card", "dither", "-o", &all, "--burns", "dark"]);
    ok(&output);
    assert!(stdout(&output).starts_with("Dither methods, 10 side by side"));
    // Without a material the card cannot know whether to invert.
    let output = run(&["sim", "card", "dither", "-o", &all]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("--burns"), "{}", stderr(&output));
}

#[test]
fn the_interval_and_legibility_cards_are_written() {
    let scratch = TempDir::new("sim-card-others");
    let folder = scratch.file("intervals");
    let output = run(&["--json", "sim", "card", "intervals", "-o", &folder]);
    let report = json(&output);
    // Six intervals around the one that matches the blue laser's spot.
    assert_eq!(
        common::names_in(&folder),
        [
            "interval-dots-100.png",
            "interval-dots-125.png",
            "interval-dots-160.png",
            "interval-dots-200.png",
            "interval-dots-250.png",
            "interval-dots-80.png",
        ]
    );
    assert_eq!(report["sheets"].as_array().unwrap().len(), 6);
    for name in common::names_in(&folder) {
        png::inspect_file(format!("{folder}/{name}")).unwrap();
    }
    let output = run(&[
        "sim",
        "card",
        "intervals",
        "-o",
        &folder,
        "--lines-per-cm",
        "100,400",
    ]);
    assert_eq!(output.status.code(), Some(2));

    let folder = scratch.file("legibility");
    ok(&run(&["sim", "card", "legibility", "-o", &folder]));
    ok(&run(&[
        "sim",
        "card",
        "legibility",
        "-o",
        &folder,
        "--score",
        "--text-mm",
        "2,3",
        "--widths-mm",
        "0.1,0.2",
    ]));
    assert_eq!(
        common::names_in(&folder),
        ["legibility-filled.svg", "legibility-scored.svg"]
    );
    let filled = svg::inspect_file(format!("{folder}/legibility-filled.svg")).unwrap();
    let scored = svg::inspect_file(format!("{folder}/legibility-scored.svg")).unwrap();
    assert_eq!(filled.layers[0].operation, Operation::FillEngrave);
    assert_eq!(scored.layers[0].operation, Operation::Score);
    // Fewer sizes, a smaller card.
    assert!(scored.size_mm.height.get() < filled.size_mm.height.get());
}

#[test]
fn a_preview_is_redrawn_as_it_sits_on_a_tumbler() {
    let scratch = TempDir::new("sim-rotary");
    let setup = scratch.file("setup.json");
    ok(&run(&[
        "geom",
        "rotary",
        "--width-mm",
        "60",
        "--height-mm",
        "50",
        "--top-diameter-mm",
        "90",
        "--bottom-diameter-mm",
        "70",
        "--taper-height-mm",
        "150",
        "--offset-from-top-mm",
        "20",
        "--mode",
        "chuck",
        "--turn",
        "none",
        "--save-setup",
        &setup,
    ]));
    let report = json(&run(&["--json", "geom", "rotary", "--setup", &setup]));
    let output = &report["report"]["output"]["size_mm"];
    let output = ember_core::geometry::Size::new(
        output["width"].as_f64().unwrap(),
        output["height"].as_f64().unwrap(),
    );
    // A solid raster the size of the file the rotary is given: drawn on the
    // object, the whole design is marked, and the picture is the design's
    // shape.
    let pitch = LineInterval::offered(125).unwrap();
    let grid = pitch.grid_size(output).unwrap();
    let solid = BurnRaster::dithered(
        BitImage::from_fn(grid.width, grid.height, |_, _| true).unwrap(),
        pitch,
    );
    let file = scratch.write("solid.png", &png::write_burn(&solid).unwrap());
    let out = scratch.file("on-object.png");
    let report = json(&run(&[
        "--json",
        "sim",
        "preview",
        &file,
        "-o",
        &out,
        "--material",
        "powder-coat",
        "--width",
        "625",
        "--rotary",
        &setup,
    ]));
    assert!(report["mean_mark"].as_f64().unwrap() > 0.97, "{report}");
    let drawn = picture(&out);
    // 625 pixels across the 62.48 mm of the file: 10 a millimetre, so 600
    // by 500 for the 60 by 50 mm design, give or take the pixel a page
    // that is not a whole number of pixels is rounded up to.
    let (width, height) = (drawn.size().width, drawn.size().height);
    assert!(
        (600..=601).contains(&width) && (500..=501).contains(&height),
        "{width} x {height}"
    );

    // A file for another design is refused before anything is drawn.
    let (card, _) = ramp(&scratch, "card", 125, &[]);
    let output = run(&[
        "sim",
        "preview",
        &card,
        "-o",
        &out,
        "--material",
        "powder-coat",
        "--rotary",
        &setup,
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("not for the same design"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_logbook_records_shows_and_starts_a_job() {
    let scratch = TempDir::new("sim-logbook");
    let logbook = scratch.file("logbook");
    let (card, ticket) = ramp(&scratch, "card", 125, &["--steps", "11"]);
    let photo = scratch.file("burned.png");
    ok(&run(&[
        "sim",
        "preview",
        &card,
        "-o",
        &photo,
        "--material",
        "wood",
    ]));
    let reading = scratch.file("reading.json");
    ok(&run(&[
        "sim", "read", &photo, "--ticket", &ticket, "-o", &reading,
    ]));

    let output = run(&[
        "sim",
        "logbook",
        "record",
        "--logbook",
        &logbook,
        "--material",
        "wood",
        "--power",
        "60",
        "--speed",
        "150",
        "--reading",
        &reading,
        "--photo",
        &photo,
        "--notes",
        "Birch plywood, masked.",
        "--date",
        "2026-12-10",
    ]);
    ok(&output);
    assert_eq!(stderr(&output), "");
    assert_eq!(
        common::names_in(&logbook),
        [
            "wood.blue-20w.dither_engrave.json",
            "wood.blue-20w.dither_engrave.png"
        ]
    );
    let entry: LogbookEntry = document(&format!("{logbook}/wood.blue-20w.dither_engrave.json"));
    entry.validate().unwrap();
    let measured: Reading = document(&reading);
    assert_eq!(entry.operation, Operation::DitherEngrave);
    assert_eq!(entry.line_interval_mm, Some(measured.line_interval_mm));
    assert_eq!(entry.tone_curve, Some(measured.tone_curve));
    assert_eq!(entry.appearance, measured.appearance);
    assert_eq!(entry.material, wood());
    assert_eq!(
        entry.photo.as_deref(),
        Some("wood.blue-20w.dither_engrave.png")
    );

    // Shown, as text and as the document.
    let output = run(&[
        "sim",
        "logbook",
        "show",
        "--logbook",
        &logbook,
        "--material",
        "wood",
        "--operation",
        "dither-engrave",
    ]);
    ok(&output);
    let text = stdout(&output);
    assert!(
        text.starts_with("wood.blue-20w.dither_engrave: Wood, blue-20w, dithered engrave\n"),
        "{text}"
    );
    assert!(text.contains("power 60%, speed 150 mm/s, 1 pass, 0.08 mm (125 lines/cm)"));
    assert!(text.contains("recorded on 2026-12-10"));
    assert!(text.contains("notes: Birch plywood, masked."));
    let shown = json(&run(&[
        "--json",
        "sim",
        "logbook",
        "show",
        "--logbook",
        &logbook,
        "--material",
        "wood",
        "--operation",
        "dither-engrave",
    ]));
    assert_eq!(shown["power_percent"], 60.0);

    // Listed, with a second entry beside it, a file of the owner's that is
    // not an entry, and an entry in a file named for another.
    std::fs::copy(
        format!("{logbook}/wood.blue-20w.dither_engrave.json"),
        format!("{logbook}/slate.blue-20w.dither_engrave.json"),
    )
    .unwrap();
    std::fs::write(format!("{logbook}/settings.json"), "{}").unwrap();
    let output = run(&["--json", "sim", "logbook", "list", "--logbook", &logbook]);
    ok(&output);
    let listed = json(&output);
    let entries = listed["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{listed}");
    assert_eq!(entries[0]["power_percent"], 60.0);
    assert_eq!(
        listed["unread"][0]["file"],
        "slate.blue-20w.dither_engrave.json"
    );
    assert!(stderr(&output).contains("slate.blue-20w.dither_engrave.json is left out"));
    std::fs::remove_file(format!("{logbook}/slate.blue-20w.dither_engrave.json")).unwrap();
    let output = run(&["sim", "logbook", "list", "--logbook", &logbook]);
    ok(&output);
    assert_eq!(stderr(&output), "");
    assert!(stdout(&output).starts_with("wood.blue-20w.dither_engrave: Wood"));
    let empty = scratch.file("empty-logbook");
    std::fs::create_dir_all(&empty).unwrap();
    let output = run(&["sim", "logbook", "list", "--logbook", &empty]);
    ok(&output);
    assert!(stdout(&output).ends_with(
        "has no entries
"
    ));

    // A job starts from it: its settings proven, its curve in place.
    let job = scratch.write(
        "job.json",
        ember_core::json::to_json(&Job::example())
            .unwrap()
            .as_bytes(),
    );
    let started = scratch.file("started.json");
    let output = run(&[
        "sim",
        "logbook",
        "apply",
        &job,
        "--logbook",
        &logbook,
        "-o",
        &started,
    ]);
    ok(&output);
    assert!(
        stdout(&output).contains(
            "layer \"Photo\": from wood.blue-20w.dither_engrave.json, its settings proven"
        ),
        "{}",
        stdout(&output)
    );
    let started: Job = document(&started);
    assert!(started.layers[0].settings.is_proven());
    assert_eq!(started.layers[0].tone_curve, entry.tone_curve);

    // The preview finds the curve and the colours in the logbook.
    let report = json(&run(&[
        "--json",
        "sim",
        "preview",
        &card,
        "-o",
        &scratch.file("from-logbook.png"),
        "--material",
        "wood",
        "--logbook",
        &logbook,
    ]));
    assert_eq!(report["tone_curve"], "logbook");

    // Recorded again without a photo: replaced, and the person is told
    // that the old photo stays.
    let output = run(&[
        "sim",
        "logbook",
        "record",
        "--logbook",
        &logbook,
        "--material",
        "wood",
        "--power",
        "55",
        "--speed",
        "150",
        "--reading",
        &reading,
    ]);
    ok(&output);
    let said = stderr(&output);
    assert!(said.contains("it is replaced"), "{said}");
    assert!(said.contains("give --photo to replace it"), "{said}");

    // A layer the logbook knows nothing of is left as it was.
    let mut scored = Job::example();
    scored.layers[0] = ember_core::job::JobLayer::new("Outline", Operation::Score, None);
    let scored = scratch.write(
        "scored.json",
        ember_core::json::to_json(&scored).unwrap().as_bytes(),
    );
    let report = json(&run(&[
        "--json",
        "sim",
        "logbook",
        "apply",
        &scored,
        "--logbook",
        &logbook,
        "-o",
        &scratch.file("scored-out.json"),
    ]));
    assert_eq!(report["layers"][0]["entry"], serde_json::Value::Null);
}

#[test]
fn what_the_logbook_cannot_record_is_refused() {
    let scratch = TempDir::new("sim-logbook-refused");
    let logbook = scratch.file("logbook");
    let (_, ticket) = ramp(&scratch, "card", 125, &["--steps", "11"]);
    let reading = scratch.file("reading.json");
    ok(&run(&[
        "sim", "read", "--ticket", &ticket, "--first", "1", "--last", "9", "-o", &reading,
    ]));
    for (args, says) in [
        // No kind of burn, and no reading to take it from.
        (
            &["--material", "wood", "--power", "60", "--speed", "150"][..],
            "operation",
        ),
        // The reading is of dots.
        (
            &[
                "--material",
                "wood",
                "--power",
                "60",
                "--speed",
                "150",
                "--reading",
                &reading,
                "--operation",
                "grayscale-engrave",
            ],
            "reading",
        ),
        // At another interval than the reading's.
        (
            &[
                "--material",
                "wood",
                "--power",
                "60",
                "--speed",
                "150",
                "--reading",
                &reading,
                "--lines-per-cm",
                "100",
            ],
            "lines_per_cm",
        ),
        // A raster needs its line interval.
        (
            &[
                "--material",
                "wood",
                "--power",
                "60",
                "--speed",
                "150",
                "--operation",
                "fill-engrave",
            ],
            "line_interval_mm",
        ),
        (
            &[
                "--material",
                "wood",
                "--power",
                "120",
                "--speed",
                "150",
                "--operation",
                "score",
                "--date",
                "tomorrow",
            ],
            "power_percent",
        ),
        // A material that is not built in, by its id alone.
        (
            &[
                "--material",
                "cork",
                "--power",
                "60",
                "--speed",
                "150",
                "--operation",
                "score",
            ],
            "not a built-in material",
        ),
    ] {
        let mut all = vec!["sim", "logbook", "record", "--logbook", &logbook];
        all.extend_from_slice(args);
        let output = run(&all);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?}: {}",
            stderr(&output)
        );
        assert!(
            stderr(&output).contains(says),
            "{args:?}: {}",
            stderr(&output)
        );
    }
    assert!(!std::path::Path::new(&logbook).exists());
    // Showing an entry that is not there says which.
    let output = run(&[
        "sim",
        "logbook",
        "show",
        "--logbook",
        &logbook,
        "--material",
        "slate",
        "--operation",
        "score",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("has no entry for slate.blue-20w.score"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn no_input_is_written_over() {
    let scratch = TempDir::new("sim-inputs");
    let (card, ticket) = ramp(&scratch, "card", 125, &[]);
    let before = std::fs::read(&card).unwrap();
    let output = run(&["sim", "preview", &card, "-o", &card, "--material", "wood"]);
    assert_ne!(output.status.code(), Some(0));
    let output = run(&[
        "sim", "read", "--ticket", &ticket, "--first", "1", "--last", "9", "-o", &ticket,
    ]);
    assert_ne!(output.status.code(), Some(0));
    assert_eq!(std::fs::read(&card).unwrap(), before);
    let _: RampTicket = document(&ticket);
}
