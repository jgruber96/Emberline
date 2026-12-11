//! `emberline-cli import`: the reader crate from the command line.

mod common;

use common::{TempDir, fixture, fixture_file, run, stderr, stdout};
use ember_core::raster::RgbImage;
use ember_fixtures::jpeg::{self, Options};
use ember_fixtures::png_io::Pixels;
use ember_fixtures::ramps;

/// A colour photograph as a phone held upright stores it: on its side, with
/// the tag that says to turn it a quarter turn clockwise.
fn phone_photo(width: u32, height: u32, options: Options) -> Vec<u8> {
    let grey = ramps::synthetic_photo(width, height, 3).unwrap();
    let color = RgbImage::from_fn(width, height, |x, y| {
        let value = grey[(x, y)];
        [value, value / 2 + 60, 255 - value]
    })
    .unwrap();
    jpeg::encode(&Pixels::Rgb(color), &options).unwrap()
}

/// An Exif block that says the camera's colour space is Adobe RGB: a first
/// directory that points to the Exif directory, which holds the ColorSpace
/// tag with the value 2.
fn exif_adobe_rgb() -> Vec<u8> {
    let mut exif = b"II*\0".to_vec();
    exif.extend_from_slice(&8u32.to_le_bytes());
    // First directory: one entry, the pointer to the Exif directory at 26.
    exif.extend_from_slice(&1u16.to_le_bytes());
    exif.extend_from_slice(&0x8769u16.to_le_bytes());
    exif.extend_from_slice(&4u16.to_le_bytes());
    exif.extend_from_slice(&1u32.to_le_bytes());
    exif.extend_from_slice(&26u32.to_le_bytes());
    exif.extend_from_slice(&0u32.to_le_bytes());
    // Exif directory: one entry, ColorSpace = 2.
    exif.extend_from_slice(&1u16.to_le_bytes());
    exif.extend_from_slice(&0xA001u16.to_le_bytes());
    exif.extend_from_slice(&3u16.to_le_bytes());
    exif.extend_from_slice(&1u32.to_le_bytes());
    exif.extend_from_slice(&[2, 0, 0, 0]);
    exif.extend_from_slice(&0u32.to_le_bytes());
    exif
}

#[test]
fn a_fixture_png_is_described() {
    let path = fixture("shapes/star");
    let output = run(&["import", &path]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    let text = stdout(&output);
    assert!(
        text.contains("star.png: PNG, 256 x 256 px (0.1 megapixels), 8-bit grey\n"),
        "{text}"
    );
    assert!(
        text.contains("  Orientation     stored upright\n"),
        "{text}"
    );
    assert!(
        text.contains("  Colour profile  none declared; read as sRGB\n"),
        "{text}"
    );
}

#[test]
fn a_photo_stored_on_its_side_arrives_upright() {
    let scratch = TempDir::new("import-upright");
    let options = Options {
        exif: Some(jpeg::exif_with_orientation(6)),
        ..Options::default()
    };
    // Stored 96 wide and 64 high; upright it is 64 wide and 96 high.
    let photo = scratch.write("IMG_0001.JPG", &phone_photo(96, 64, options));
    let copy = scratch.file("upright.png");

    let output = run(&["import", &photo, "--output", &copy]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("IMG_0001.JPG: JPEG, 64 x 96 px (0.0 megapixels), 8-bit RGB\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "  Orientation     turned a quarter turn clockwise, as the file's orientation tag \
             asks\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("upright.png: 64 x 96 px, 8-bit RGB\n"),
        "{text}"
    );
    assert!(text.lines().last().unwrap().starts_with("wrote "), "{text}");

    // The copy is a PNG of the upright picture, and reads back as one.
    let again = run(&["import", &copy, "--json"]);
    assert_eq!(again.status.code(), Some(0), "{}", stderr(&again));
    let report: serde_json::Value = serde_json::from_str(&stdout(&again)).unwrap();
    assert_eq!(report["format"], "png");
    assert_eq!(report["size_px"]["width"], 64);
    assert_eq!(report["size_px"]["height"], 96);
    assert_eq!(report["orientation"], "upright");
    // A picture written by Emberline says it is sRGB.
    assert_eq!(report["color_profile"]["profile"], "srgb");
    assert_eq!(report["wrote"].as_array().unwrap().len(), 0);
}

/// An iPhone's photo, as the iPhone writes it: stored on its side, in
/// tiles, with the turn that stands it up among the file's properties.
#[test]
fn an_iphone_photo_is_read_upright() {
    let scratch = TempDir::new("import-heic");
    let photo = fixture_file("phone/photo.heic");
    let copy = scratch.file("upright.png");
    let output = run(&["import", &photo, "--output", &copy]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    // Display P3, as an iPhone's photos are: read as sRGB, and said so, as
    // for an iPhone's JPEG.
    let note = stderr(&output);
    assert!(note.starts_with("note: "), "{note}");
    assert!(note.contains("its colour profile is Display P3"), "{note}");
    let text = stdout(&output);
    assert!(
        text.contains("photo.heic: HEIC, 288 x 384 px (0.1 megapixels), 8-bit RGB\n"),
        "{text}"
    );
    assert!(
        text.contains("  Orientation     turned a quarter turn clockwise, as the file asks\n"),
        "{text}"
    );
    // What the fixture says of its colour is what an iPhone's own says
    // without its ICC profile: Display P3's primaries, with sRGB's curve.
    assert!(
        text.contains("  Colour profile  Display P3; read as sRGB, not converted\n"),
        "{text}"
    );
    assert!(
        text.contains("upright.png: 288 x 384 px, 8-bit RGB\n"),
        "{text}"
    );

    let output = run(&["import", &photo, "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["format"], "heic");
    assert_eq!(report["orientation"], "quarter_turn_right");
    assert_eq!(report["size_px"]["width"], 288);
    assert_eq!(report["size_px"]["height"], 384);
}

#[test]
fn the_report_as_json_has_every_fact() {
    let scratch = TempDir::new("import-json");
    let options = Options {
        exif: Some(jpeg::exif_with_orientation(3)),
        ..Options::default()
    };
    let photo = scratch.write("photo.jpg", &phone_photo(40, 24, options));
    let copy = scratch.file("copy.png");
    let output = run(&["--json", "import", &photo, "-o", &copy]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["file"], photo.as_str());
    assert_eq!(report["format"], "jpeg");
    assert_eq!(report["size_px"]["width"], 40);
    assert_eq!(report["megapixels"], 0.00096);
    assert_eq!(report["layout"], "8-bit RGB");
    assert_eq!(report["bit_depth"], 8);
    assert_eq!(report["color"], true);
    assert_eq!(report["alpha"], false);
    assert_eq!(report["opaque"], true);
    assert_eq!(report["orientation"], "half_turn");
    assert_eq!(report["color_profile"]["profile"], "none");
    assert_eq!(report["wrote"][0]["kind"], "picture");
    assert_eq!(report["wrote"][0]["path"], copy.as_str());
    assert_eq!(report["wrote"][0]["size_px"]["height"], 24);
}

#[test]
fn a_photo_in_another_colour_space_is_read_with_a_note() {
    let scratch = TempDir::new("import-colour");
    let options = Options {
        exif: Some(exif_adobe_rgb()),
        ..Options::default()
    };
    let photo = scratch.write("camera.jpg", &phone_photo(32, 32, options));
    let output = run(&["import", &photo]);
    // It is read all the same: a note, not an error.
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("  Colour profile  Adobe RGB; read as sRGB, not converted\n"),
        "{text}"
    );
    let note = stderr(&output);
    assert!(note.starts_with("note: "), "{note}");
    assert!(
        note.contains("camera.jpg: its colour profile is Adobe RGB, and Emberline reads every"),
        "{note}"
    );
    assert_eq!(note.lines().count(), 1, "{note}");

    // With --json the note still goes to standard error, and standard
    // output is the report alone.
    let output = run(&["import", &photo, "--json"]);
    assert_eq!(output.status.code(), Some(0));
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["color_profile"]["name"], "Adobe RGB");
    assert!(stderr(&output).starts_with("note: "));
}

#[test]
fn a_file_that_is_not_a_picture_is_a_failure_that_says_what_it_is() {
    let scratch = TempDir::new("import-refused");
    let words = scratch.write("notes.txt", b"not a picture");
    let output = run(&["import", &words]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    let message = stderr(&output);
    assert!(
        message.starts_with("error: cannot read image: "),
        "{message}"
    );
    assert!(
        message.contains("notes.txt: it is not a PNG, JPEG or HEIC file"),
        "{message}"
    );

    // A format that is named, but not read.
    let avif = scratch.write("IMG_0002.AVIF", b"\0\0\0\x18ftypavif\0\0\0\0mif1avif");
    let output = run(&["import", &avif]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("IMG_0002.AVIF: it is an AVIF image"),
        "{}",
        stderr(&output)
    );

    // An iPhone's photo cut short.
    let heic = std::fs::read(fixture_file("phone/photo.heic")).unwrap();
    let cut = scratch.write("IMG_0003.HEIC", &heic[..heic.len() / 3]);
    let output = run(&["import", &cut]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("IMG_0003.HEIC: it is a damaged or incomplete HEIC file"),
        "{}",
        stderr(&output)
    );

    // A photo cut short in transfer.
    let whole = phone_photo(64, 64, Options::default());
    let cut = scratch.write("cut.jpg", &whole[..whole.len() / 2]);
    let output = run(&["import", &cut, "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let error: serde_json::Value = serde_json::from_str(stderr(&output).trim()).unwrap();
    assert_eq!(error["kind"], "format");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("cut.jpg: it is a damaged or incomplete JPEG file"),
        "{error}"
    );

    // A file that is not there.
    let output = run(&["import", &scratch.file("missing.jpg")]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("missing.jpg"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_output_may_not_be_the_input() {
    let scratch = TempDir::new("import-same");
    let photo = scratch.write("photo.jpg", &phone_photo(16, 16, Options::default()));
    let before = std::fs::read(&photo).unwrap();
    let output = run(&["import", &photo, "--output", &photo]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("is the input; writing the result there would replace it"),
        "{}",
        stderr(&output)
    );
    // And the photo is untouched.
    assert_eq!(std::fs::read(&photo).unwrap(), before);
    assert_eq!(scratch.names(), ["photo.jpg"]);
}

#[test]
fn import_needs_a_file() {
    let output = run(&["import"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("<FILE>"), "{}", stderr(&output));
}
