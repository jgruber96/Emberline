//! `emberline-cli photo`: the photo pipeline from the command line.

mod common;

use common::{TempDir, fixture, run, stderr, stdout};
use ember_core::geometry::PixelSize;
use ember_core::job::{Job, Operation};
use ember_core::object::ObjectShape;
use ember_core::raster::{BurnPixels, BurnRaster, GrayImage, Picture, Raster};
use ember_core::units::{LineInterval, Mm};
use ember_export::png;

/// The fixtures' synthetic photograph: 512 x 384 pixels.
fn photo() -> String {
    fixture("ramps/photo")
}

/// Reads back a raster that `photo convert` wrote, holding the file to the
/// export contract on the way.
fn raster(path: &str) -> BurnRaster {
    png::inspect_file(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    png::read_burn_file(path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// The share of a dithered raster that is burned.
fn burned(raster: &BurnRaster) -> f64 {
    let BurnPixels::Dithered(dots) = &raster.pixels else {
        panic!("a dithered raster was expected");
    };
    dots.as_slice().iter().filter(|&&on| on).count() as f64 / dots.as_slice().len() as f64
}

/// Writes a grey picture as a PNG in `scratch`.
fn write_gray(scratch: &TempDir, name: &str, image: GrayImage) -> String {
    let bytes = png::write_picture(&Picture::Gray8(image)).unwrap();
    scratch.write(name, &bytes)
}

fn json(output: &std::process::Output) -> serde_json::Value {
    serde_json::from_str(&stdout(output))
        .unwrap_or_else(|error| panic!("{error}: {}", stdout(output)))
}

#[test]
fn a_photo_becomes_a_raster_for_the_laser() {
    let scratch = TempDir::new("photo-convert");
    let out = scratch.file("coaster.png");
    let output = run(&[
        "photo",
        "convert",
        &photo(),
        "-o",
        &out,
        "--width",
        "40",
        "--material",
        "wood",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    let text = stdout(&output);
    assert!(
        text.contains("photo.png: 512 x 384 px, engraved at 40.00 x 30.00 mm\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "  Grid        500 x 375 px, one pixel to a line of 0.08 mm (125 lines/cm)\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("  Material    Wood, burns dark; the photo is not inverted\n"),
        "{text}"
    );
    assert!(
        text.contains("  Output      dots, dithered by Jarvis-Judice-Ninke\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "coaster.png: 500 x 375 px, dithered engrave, 125 lines/cm, engraves at 40.00 x \
             30.00 mm\n"
        ),
        "{text}"
    );

    // The file is what the export contract asks: the machine grid exactly,
    // one bit a pixel, its resolution recorded.
    let info = png::inspect_file(&out).unwrap();
    assert_eq!(info.size_px, PixelSize::new(500, 375));
    assert_eq!(info.bit_depth, 1);
    let raster = raster(&out);
    assert_eq!(raster.pitch, LineInterval::offered(125).unwrap());
    assert_eq!(raster.operation(), Operation::DitherEngrave);
    // And the command line's own check agrees.
    let checked = run(&["export", "check", &out]);
    assert_eq!(checked.status.code(), Some(0), "{}", stderr(&checked));
    assert!(stdout(&checked).contains("dithered, 1 bit a pixel"));
}

#[test]
fn the_material_decides_whether_the_photo_is_inverted() {
    let scratch = TempDir::new("photo-invert");
    let share = |name: &str, options: &[&str]| {
        let out = scratch.file(name);
        let mut args = vec!["photo", "convert", "--json"];
        let photo = photo();
        args.extend([photo.as_str(), "-o", out.as_str(), "--width", "30"]);
        args.extend(options);
        let output = run(&args);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        let report = json(&output);
        let share = burned(&raster(&out));
        assert!((report["burn_share"].as_f64().unwrap() - share).abs() < 1e-12);
        (share, report)
    };
    let (wood, report) = share("wood.png", &["--material", "wood"]);
    assert_eq!(report["inverted"], false);
    assert_eq!(report["burn_result"], "dark");
    assert_eq!(report["material"], "Wood");
    let (slate, report) = share("slate.png", &["--material", "slate"]);
    assert_eq!(report["inverted"], true);
    assert_eq!(report["burn_result"], "light");
    // What is burned on one is left on the other.
    assert!((wood + slate - 1.0).abs() < 0.01, "{wood} and {slate}");
    assert!(wood > slate);

    // A material that is not built in is described by how it burns, and
    // the owner can overrule either.
    let (light, report) = share("light.png", &["--burns", "light"]);
    assert_eq!(light, slate);
    assert_eq!(report["material"], serde_json::Value::Null);
    let (overruled, report) = share("overruled.png", &["--material", "slate", "--invert", "off"]);
    assert_eq!(overruled, wood);
    assert_eq!(report["inverted"], false);
}

#[test]
fn every_dither_method_makes_a_one_bit_raster() {
    let scratch = TempDir::new("photo-methods");
    let listed = run(&["photo", "methods", "--json"]);
    assert_eq!(listed.status.code(), Some(0), "{}", stderr(&listed));
    let methods = json(&listed);
    let methods = methods.as_array().unwrap();
    assert_eq!(methods.len(), 10);
    let mut shares = Vec::new();
    for method in methods {
        let id = method["id"].as_str().unwrap();
        assert!(!method["description"].as_str().unwrap().is_empty());
        let out = scratch.file(&format!("{id}.png"));
        let output = run(&[
            "photo",
            "convert",
            &photo(),
            "-o",
            &out,
            "--width",
            "20",
            "--burns",
            "dark",
            "--dither",
            id,
            "--json",
        ]);
        assert_eq!(output.status.code(), Some(0), "{id}: {}", stderr(&output));
        assert_eq!(json(&output)["dither"], id);
        assert_eq!(png::inspect_file(&out).unwrap().bit_depth, 1, "{id}");
        shares.push((id.to_owned(), burned(&raster(&out))));
    }
    // Every method that keeps tone burns the same share of this photo, to
    // within a hundredth. Atkinson deepens contrast and a plain threshold
    // keeps no tone at all, by design.
    let reference = shares[0].1;
    for (id, share) in &shares {
        if id != "atkinson" && id != "threshold" {
            assert!(
                (share - reference).abs() < 0.01,
                "{id}: {share} against {reference}"
            );
        }
    }
    // The methods are listed for a person too, one to a line.
    let listed = run(&["photo", "methods"]);
    assert_eq!(stdout(&listed).lines().count(), 10);
    assert!(
        stdout(&listed).contains("blue-noise "),
        "{}",
        stdout(&listed)
    );
}

#[test]
fn grayscale_output_is_eight_bits_of_power() {
    let scratch = TempDir::new("photo-grayscale");
    let out = scratch.file("power.png");
    let output = run(&[
        "photo",
        "convert",
        &photo(),
        "-o",
        &out,
        "--height",
        "24",
        "--material",
        "wood",
        "--grayscale",
        "--lines-per-cm",
        "100",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("  Output      power by pixel (grayscale)\n"),
        "{text}"
    );
    assert!(text.contains("engraved at 32.00 x 24.00 mm"), "{text}");
    let info = png::inspect_file(&out).unwrap();
    assert_eq!(info.size_px, PixelSize::new(320, 240));
    assert_eq!(info.bit_depth, 8);
    let raster = raster(&out);
    assert_eq!(raster.operation(), Operation::GrayscaleEngrave);
    assert_eq!(raster.pitch, LineInterval::offered(100).unwrap());
}

#[test]
fn a_job_document_decides_the_size_the_interval_and_the_material() {
    let scratch = TempDir::new("photo-job");
    // The example job: a photo dithered onto a 90 mm wooden coaster at 125
    // lines per cm.
    let mut job = Job::example();
    let job_file = scratch.write("job.json", job.to_json().unwrap().as_bytes());
    let out = scratch.file("job.png");
    let output = run(&[
        "photo",
        "convert",
        &photo(),
        "-o",
        &out,
        "--job",
        &job_file,
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&output);
    assert_eq!(report["grid_px"]["width"], 1125);
    assert_eq!(report["grid_px"]["height"], 1125);
    assert_eq!(report["material"], "Wood");
    assert_eq!(report["operation"], "dither_engrave");
    assert_eq!(report["tone_curve"], "none");
    let whole = raster(&out);
    assert_eq!(whole.size(), PixelSize::new(1125, 1125));
    // The photo is wider than the square page: it is shown whole, with a
    // strip above and below that is not burned.
    let BurnPixels::Dithered(dots) = &whole.pixels else {
        panic!("a dithered raster was expected");
    };
    assert!(dots.row(20).iter().all(|&on| !on));
    assert!(dots.row(1100).iter().all(|&on| !on));
    assert!(dots.row(560).iter().any(|&on| on));

    // The size and the material are the job's: they cannot be given twice.
    let output = run(&[
        "photo",
        "convert",
        &photo(),
        "-o",
        &out,
        "--job",
        &job_file,
        "--width",
        "50",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("--job"), "{}", stderr(&output));

    // A job that is not valid is refused as `job check` refuses it.
    job.layers[0].line_interval_mm = Some(LineInterval::from_mm(0.06).unwrap());
    let bad = scratch.write("bad.json", job.to_json().unwrap().as_bytes());
    let output = run(&["photo", "convert", &photo(), "-o", &out, "--job", &bad]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("layers[0].line_interval_mm"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_job_for_an_object_that_is_not_flat_waits_for_geometry() {
    let scratch = TempDir::new("photo-tumbler");
    let mut job = Job::example();
    job.object = ObjectShape::Cylinder {
        diameter_mm: Mm::new(88.0),
    };
    job.rotary_mode = Some(ember_core::machine::RotaryMode::Roller);
    let job_file = scratch.write("tumbler.json", job.to_json().unwrap().as_bytes());
    let out = scratch.file("tumbler.png");
    let output = run(&["photo", "convert", &photo(), "-o", &out, "--job", &job_file]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("the warp is made by ember-geom"),
        "{}",
        stderr(&output)
    );
    assert!(scratch.names().iter().all(|name| name != "tumbler.png"));
}

#[test]
fn a_picture_already_on_the_grid_comes_out_dot_for_dot() {
    // Black and white art, one pixel to a line: with a plain threshold the
    // black pixels are the burned dots, and no pixel is changed.
    let scratch = TempDir::new("photo-exact");
    let art = Raster::from_fn(
        125,
        75,
        |x, y| if (x * 3 + y * 5) % 7 < 3 { 0u8 } else { 255 },
    );
    let art = art.unwrap();
    let file = write_gray(&scratch, "art.png", art.clone());
    let out = scratch.file("art-out.png");
    // 125 pixels at 125 lines per cm is 10 mm.
    let output = run(&[
        "photo",
        "convert",
        &file,
        "-o",
        &out,
        "--width",
        "10",
        "--burns",
        "dark",
        "--dither",
        "threshold",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let raster = raster(&out);
    assert_eq!(raster.size(), PixelSize::new(125, 75));
    let BurnPixels::Dithered(dots) = &raster.pixels else {
        panic!("a dithered raster was expected");
    };
    for (&on, &value) in dots.as_slice().iter().zip(art.as_slice()) {
        assert_eq!(on, value == 0);
    }
}

#[test]
fn a_mask_a_crop_and_a_turn_frame_the_photo() {
    let scratch = TempDir::new("photo-frame");
    // A black picture, 200 x 100, and a mask that keeps its left half.
    let black = write_gray(&scratch, "black.png", Raster::new(200, 100, 0u8).unwrap());
    let mask = Raster::from_fn(200, 100, |x, _| if x < 100 { 255u8 } else { 0 });
    let mask = write_gray(&scratch, "mask.png", mask.unwrap());
    let dots = |name: &str, options: &[&str]| {
        let out = scratch.file(name);
        let mut args = vec!["photo", "convert", black.as_str(), "-o", out.as_str()];
        args.extend([
            "--burns",
            "dark",
            "--lines-per-cm",
            "100",
            "--dither",
            "threshold",
        ]);
        args.extend(options);
        let output = run(&args);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        let BurnPixels::Dithered(dots) = raster(&out).pixels else {
            panic!("a dithered raster was expected");
        };
        dots
    };
    // Whole: every pixel burned. 20 mm at 100 lines per cm is 200 pixels.
    let whole = dots("whole.png", &["--width", "20"]);
    assert_eq!(whole.size(), PixelSize::new(200, 100));
    assert!(whole.as_slice().iter().all(|&on| on));

    // Masked: the left half is burned and the right is left alone.
    let masked = dots("masked.png", &["--width", "20", "--mask", &mask]);
    for row in masked.rows() {
        assert!(row[..100].iter().all(|&on| on));
        assert!(row[100..].iter().all(|&on| !on));
    }

    // Turned a quarter turn, it is higher than wide.
    let turned = dots("turned.png", &["--width", "10", "--rotate", "90"]);
    assert_eq!(turned.size(), PixelSize::new(100, 200));

    // Cropped to a square of its middle.
    let cropped = dots("cropped.png", &["--width", "10", "--crop", "50,0,100,100"]);
    assert_eq!(cropped.size(), PixelSize::new(100, 100));

    // On a page of another shape it is contained, unless told to cover.
    let contained = dots("contained.png", &["--width", "20", "--height", "20"]);
    assert_eq!(contained.size(), PixelSize::new(200, 200));
    assert!(contained.row(10).iter().all(|&on| !on));
    assert!(contained.row(100).iter().all(|&on| on));
    let covering = dots(
        "covering.png",
        &["--width", "20", "--height", "20", "--fit", "cover"],
    );
    assert!(covering.as_slice().iter().all(|&on| on));
}

#[test]
fn the_adjustments_and_the_dot_gain_change_what_is_burned() {
    let scratch = TempDir::new("photo-tone");
    let share = |name: &str, options: &[&str]| {
        let out = scratch.file(name);
        let photo = photo();
        let mut args = vec!["photo", "convert", photo.as_str(), "-o", out.as_str()];
        args.extend(["--width", "25", "--material", "wood", "--json"]);
        args.extend(options);
        let output = run(&args);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        (json(&output)["burn_share"].as_f64().unwrap(), json(&output))
    };
    let (plain, _) = share("plain.png", &[]);
    // A stop more light: less of the wood is burned.
    let (brighter, _) = share("brighter.png", &["--exposure", "1"]);
    assert!(brighter < plain - 0.05, "{brighter} against {plain}");
    let (darker, _) = share("darker.png", &["--exposure=-1"]);
    assert!(darker > plain + 0.03, "{darker} against {plain}");
    // A material whose half-tones come out too strong is asked for less.
    let (compensated, report) = share("compensated.png", &["--dot-gain", "0.2"]);
    assert!(compensated < plain - 0.05, "{compensated} against {plain}");
    assert_eq!(report["tone_curve"], "dot_gain");
    // Sharpening and contrast move tone about and keep about as much of it.
    let (sharpened, _) = share(
        "sharpened.png",
        &[
            "--sharpen",
            "2",
            "--sharpen-radius",
            "0.2",
            "--local-contrast",
            "0.5",
        ],
    );
    assert!(
        (sharpened - plain).abs() < 0.05,
        "{sharpened} against {plain}"
    );
}

#[test]
fn settings_can_be_kept_in_a_document() {
    let scratch = TempDir::new("photo-settings");
    // `photo settings` prints the document with its defaults...
    let printed = run(&["photo", "settings"]);
    assert_eq!(printed.status.code(), Some(0), "{}", stderr(&printed));
    let document = stdout(&printed);
    assert!(
        document.contains("\"format\": \"emberline.photo-settings\""),
        "{document}"
    );
    assert!(
        document.contains("\"method\": \"jarvis_judice_ninke\""),
        "{document}"
    );
    // ...or writes it to a file.
    let file = scratch.file("settings.json");
    let written = run(&["photo", "settings", "-o", &file]);
    assert_eq!(written.status.code(), Some(0), "{}", stderr(&written));
    assert!(stdout(&written).contains("emberline.photo-settings"));
    assert_eq!(
        std::fs::read_to_string(&file)
            .unwrap()
            .replace("\r\n", "\n"),
        document
    );

    // A document with other settings is used, and an option overrides it.
    let edited = document
        .replace(
            "\"method\": \"jarvis_judice_ninke\"",
            "\"method\": \"bayer\"",
        )
        .replace("\"bayer_size\": 16", "\"bayer_size\": 4");
    let edited = scratch.write("edited.json", edited.as_bytes());
    let out = scratch.file("out.png");
    let convert = |options: &[&str]| {
        let photo = photo();
        let mut args = vec!["photo", "convert", photo.as_str(), "-o", out.as_str()];
        args.extend([
            "--width",
            "20",
            "--burns",
            "dark",
            "--settings",
            &edited,
            "--json",
        ]);
        args.extend(options);
        let output = run(&args);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        json(&output)["dither"].as_str().unwrap().to_owned()
    };
    assert_eq!(convert(&[]), "bayer");
    assert_eq!(convert(&["--dither", "stucki"]), "stucki");

    // A settings document with a key that is not one is refused.
    let wrong = document.replace("\"sharpen\"", "\"sharpness\"");
    let wrong = scratch.write("wrong.json", wrong.as_bytes());
    let output = run(&[
        "photo",
        "convert",
        &photo(),
        "-o",
        &out,
        "--width",
        "20",
        "--burns",
        "dark",
        "--settings",
        &wrong,
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("sharpness"), "{}", stderr(&output));
}

#[test]
fn a_preview_is_the_adjusted_picture_at_screen_size() {
    let scratch = TempDir::new("photo-preview");
    let out = scratch.file("preview.png");
    let output = run(&[
        "photo",
        "preview",
        &photo(),
        "-o",
        &out,
        "--size",
        "256",
        "--width",
        "80",
        "--contrast",
        "0.5",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    assert!(
        stdout(&output).contains("preview.png: 256 x 192 px, 8-bit grey\n"),
        "{}",
        stdout(&output)
    );
    let info = png::inspect_file(&out).unwrap();
    assert_eq!(info.size_px, PixelSize::new(256, 192));
    // It is a picture to look at, not a raster for the laser.
    assert!(png::read_burn_file(&out).is_err());

    // With no size given it says what size it took the piece to be.
    let output = run(&["photo", "preview", &photo(), "-o", &out]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stderr(&output).starts_with("note: no size was given"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn what_cannot_be_done_is_said_plainly_and_nothing_is_written() {
    let scratch = TempDir::new("photo-refused");
    let out = scratch.file("out.png");
    let refused = |options: &[&str], status: i32, message: &str| {
        let photo = photo();
        let mut args = vec!["photo", "convert", photo.as_str(), "-o", out.as_str()];
        args.extend(options);
        let output = run(&args);
        assert_eq!(
            output.status.code(),
            Some(status),
            "{options:?}: {}",
            stderr(&output)
        );
        assert!(
            stderr(&output).contains(message),
            "{options:?}: {}",
            stderr(&output)
        );
        assert_eq!(stdout(&output), "", "{options:?}");
    };
    // No size, no material.
    refused(&["--material", "wood"], 2, "say how large to engrave");
    refused(&["--width", "40"], 2, "say what the photo is for");
    refused(
        &["--width", "40", "--material", "oak"],
        2,
        "is not a built-in material",
    );
    // An interval Emberline does not offer.
    refused(
        &["--width", "40", "--burns", "dark", "--lines-per-cm", "400"],
        2,
        "400 is outside the 10 to 300",
    );
    // A setting out of range, named by where it is.
    refused(
        &["--width", "40", "--burns", "dark", "--sharpen", "9"],
        2,
        "tone.sharpen: must be from 0 to 5",
    );
    // A screen too fine for the interval.
    refused(
        &[
            "--width",
            "40",
            "--burns",
            "dark",
            "--dither",
            "halftone-dot",
            "--halftone-per-cm",
            "90",
        ],
        2,
        "the finest here is 62.5 per cm",
    );
    // A crop that misses the picture.
    refused(
        &["--width", "40", "--burns", "dark", "--crop", "600,0,50,50"],
        2,
        "lies outside the picture",
    );
    refused(
        &["--width", "40", "--burns", "dark", "--dither", "floyd"],
        2,
        "is not a dither method",
    );
    assert!(scratch.names().is_empty(), "{:?}", scratch.names());

    // A file that is not a picture is a failure, not bad input.
    let words = scratch.write("notes.txt", b"not a picture");
    let output = run(&[
        "photo", "convert", &words, "-o", &out, "--width", "40", "--burns", "dark",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("it is not a PNG, JPEG or HEIC file"),
        "{}",
        stderr(&output)
    );

    // The result may not be written over the photo or the mask.
    let copy = scratch.write("photo.png", &std::fs::read(photo()).unwrap());
    let before = std::fs::read(&copy).unwrap();
    for options in [
        vec!["photo", "convert", copy.as_str(), "-o", copy.as_str()],
        vec!["photo", "preview", copy.as_str(), "-o", copy.as_str()],
        vec![
            "photo",
            "convert",
            photo().leak(),
            "-o",
            copy.as_str(),
            "--mask",
            copy.as_str(),
        ],
    ] {
        let mut args = options.clone();
        args.extend(["--width", "40"]);
        if args[1] == "convert" {
            args.extend(["--burns", "dark"]);
        }
        let output = run(&args);
        assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
        assert!(
            stderr(&output).contains("is the input"),
            "{}",
            stderr(&output)
        );
    }
    assert_eq!(std::fs::read(&copy).unwrap(), before);
}

/// A scene with a known subject, written as a PNG in `scratch`.
fn write_scene(scratch: &TempDir, name: &str, scene: &ember_fixtures::subject::Scene) -> String {
    let bytes = png::write_picture(&Picture::Rgb8(scene.picture.clone())).unwrap();
    scratch.write(name, &bytes)
}

/// Reads a grey PNG back.
fn read_gray(path: &str) -> GrayImage {
    let bytes = std::fs::read(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    match ember_import::decode(&bytes).unwrap().picture {
        Picture::Gray8(image) => image,
        other => panic!("{path} is {}", other.label()),
    }
}

#[test]
fn isolate_engraves_the_subject_alone_and_writes_what_it_found() {
    let scratch = TempDir::new("photo-isolate");
    let scene = ember_fixtures::subject::portrait(640, 480, 1).unwrap();
    let photo = write_scene(&scratch, "portrait.png", &scene);
    let [x, y, w, h] = scene.region;
    let given = format!(
        "{},{},{},{}",
        (x * 640.0).round(),
        (y * 480.0).round(),
        (w * 640.0).round(),
        (h * 480.0).round()
    );
    let convert = |name: &str, options: &[&str]| {
        let out = scratch.file(name);
        let mut args = vec!["photo", "convert", photo.as_str(), "-o", out.as_str()];
        args.extend(["--width", "64", "--burns", "dark", "--lines-per-cm", "100"]);
        args.extend(["--json"]);
        args.extend(options);
        let output = run(&args);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        let BurnPixels::Dithered(dots) = raster(&out).pixels else {
            panic!("a dithered raster was expected");
        };
        (dots, json(&output), stderr(&output))
    };
    // The wall behind the head, top left: engraved with the photo whole.
    let wall = |dots: &ember_core::raster::BitImage| {
        (0..100)
            .flat_map(|y| (0..120).map(move |x| (x, y)))
            .filter(|&at| dots[at])
            .count()
    };
    let (whole, report, _) = convert("whole.png", &[]);
    assert_eq!(whole.size(), PixelSize::new(640, 480));
    assert!(wall(&whole) > 500, "{}", wall(&whole));
    assert_eq!(report["subject"], serde_json::Value::Null);

    // With a box: nothing of the wall, and the mask of what was found is
    // written beside the raster and reported.
    let mask_file = scratch.file("found.png");
    let (alone, report, notes) = convert(
        "alone.png",
        &[
            "--isolate",
            "--isolate-box",
            &given,
            "--isolate-mask",
            &mask_file,
        ],
    );
    assert_eq!(wall(&alone), 0);
    assert!(
        burned(&BurnRaster::dithered(
            alone.clone(),
            LineInterval::offered(100).unwrap()
        )) > 0.1
    );
    assert_eq!(report["subject"]["guessed"], false);
    let share = report["subject"]["share"].as_f64().unwrap();
    assert!(share > 0.25 && share < 0.5, "{share}");
    assert_eq!(report["subject"]["box_px"][2], (w * 640.0).round());
    assert_eq!(report["wrote"].as_array().unwrap().len(), 2);
    assert_eq!(report["wrote"][1]["path"], mask_file.as_str());
    assert!(!notes.contains("no box was given"), "{notes}");
    let mask = read_gray(&mask_file);
    assert_eq!((mask.width(), mask.height()), (640, 480));
    let score = scene.score(&mask);
    assert!(score.overlap > 0.97, "{score:?}");

    // The mask it wrote is one --mask reads, and gives the same raster.
    let (masked, _, _) = convert("masked.png", &["--mask", &mask_file]);
    assert_eq!(masked, alone);

    // With no box, the box is guessed, and the person is told so.
    let (guessed, report, notes) = convert("guessed.png", &["--isolate"]);
    assert_eq!(wall(&guessed), 0);
    assert_eq!(report["subject"]["guessed"], true);
    assert!(notes.contains("no box was given"), "{notes}");
    assert!(notes.contains("--isolate-box"), "{notes}");

    // As text, the report says what was found.
    let out = scratch.file("text.png");
    let output = run(&[
        "photo",
        "convert",
        &photo,
        "-o",
        &out,
        "--width",
        "64",
        "--burns",
        "dark",
        "--isolate",
        "--isolate-box",
        &given,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(stdout(&output).contains("Subject"), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("% of the photo, found in the box"),
        "{}",
        stdout(&output)
    );

    // A preview shows the subject alone too, and can write the mask.
    let preview = scratch.file("preview.png");
    let preview_mask = scratch.file("preview-mask.png");
    let output = run(&[
        "photo",
        "preview",
        &photo,
        "-o",
        &preview,
        "--isolate",
        "--isolate-box",
        &given,
        "--isolate-mask",
        &preview_mask,
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(json(&output)["wrote"].as_array().unwrap().len(), 2);
    assert_eq!(read_gray(&preview_mask), mask);
}

#[test]
fn isolate_says_what_it_cannot_do_and_writes_nothing() {
    let scratch = TempDir::new("photo-isolate-refused");
    let scene = ember_fixtures::subject::portrait(320, 240, 1).unwrap();
    let photo = write_scene(&scratch, "portrait.png", &scene);
    let flat = write_gray(&scratch, "flat.png", Raster::new(200, 100, 128u8).unwrap());
    let out = scratch.file("out.png");
    let found = scratch.file("found.png");
    let refused = |file: &str, options: &[&str], status: i32, message: &str| {
        let mut args = vec!["photo", "convert", file, "-o", out.as_str()];
        args.extend(["--width", "40", "--burns", "dark"]);
        args.extend(options);
        let output = run(&args);
        assert_eq!(
            output.status.code(),
            Some(status),
            "{options:?}: {}",
            stderr(&output)
        );
        assert!(
            stderr(&output).contains(message),
            "{options:?}: {}",
            stderr(&output)
        );
        assert_eq!(stdout(&output), "", "{options:?}");
        assert!(!std::path::Path::new(&out).exists(), "{options:?}");
        assert!(!std::path::Path::new(&found).exists(), "{options:?}");
    };
    // Nothing stands out in a picture that is one grey all over.
    refused(
        &flat,
        &["--isolate", "--isolate-mask", &found],
        2,
        "no subject was found",
    );
    refused(
        &flat,
        &["--isolate"],
        2,
        "--isolate-box left,top,width,height",
    );
    refused(
        &flat,
        &["--isolate", "--isolate-box", "50,20,100,60"],
        2,
        "no subject was found",
    );
    // A box that is not one, or not on the photo.
    refused(
        &photo,
        &["--isolate", "--isolate-box", "10,10,50"],
        2,
        "four numbers",
    );
    refused(
        &photo,
        &["--isolate", "--isolate-box", "10,10,0,50"],
        2,
        "no width or no height",
    );
    refused(
        &photo,
        &["--isolate", "--isolate-box", "400,10,50,50"],
        2,
        "the box lies outside the photo",
    );
    // The box and the mask file are for --isolate, and --isolate finds the
    // mask that --mask would give.
    refused(&photo, &["--isolate-box", "10,10,50,50"], 2, "--isolate");
    refused(&photo, &["--isolate-mask", &found], 2, "--isolate");
    refused(
        &photo,
        &["--isolate", "--mask", &photo],
        2,
        "cannot be used with",
    );
    // The mask is never written over the photo or the raster.
    refused(
        &photo,
        &["--isolate", "--isolate-mask", &photo],
        2,
        "portrait.png",
    );
    refused(&photo, &["--isolate", "--isolate-mask", &out], 2, "out.png");
}

#[test]
fn photo_has_help_for_each_of_its_actions() {
    let output = run(&["photo", "--help"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("Usage: emberline-cli photo"), "{text}");
    for action in ["convert", "preview", "methods", "settings"] {
        assert!(text.contains(action), "{action} is not in:\n{text}");
    }
    let output = run(&["photo", "convert", "--help"]);
    assert_eq!(output.status.code(), Some(0));
    for option in [
        "--job",
        "--material",
        "--burns",
        "--lines-per-cm",
        "--grayscale",
        "--dot-gain",
        "--invert",
        "--dither",
        "--rotate",
        "--crop",
        "--mask",
        "--isolate",
        "--isolate-box",
        "--isolate-mask",
        "--exposure",
        "--contrast",
        "--local-contrast",
        "--sharpen",
        "--settings",
        "--seed",
    ] {
        assert!(
            stdout(&output).contains(option),
            "{option} is not in the help"
        );
    }
    // With no action it says what the actions are.
    let output = run(&["photo"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("convert"), "{}", stderr(&output));
}
