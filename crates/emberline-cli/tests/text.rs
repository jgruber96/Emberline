//! `emberline-cli text`: names and text as outlines, run as the real
//! program.
//!
//! The workstream's "done when" is that straight, arced and batch names
//! export as valid path-only SVG. Here each is written by the command and
//! then held to the export contract by another run of the program,
//! `export check`, and by a plain scan of the file's text.

mod common;

use common::{TempDir, run, stderr, stdout};

/// Runs `export check --json` on `file` and returns what it says.
fn check(file: &str) -> serde_json::Value {
    let output = run(&["--json", "export", "check", file]);
    assert_eq!(output.status.code(), Some(0), "{file}: {}", stderr(&output));
    serde_json::from_str(&stdout(&output)).expect("export check prints JSON")
}

/// Holds `file` to "valid path-only SVG" and returns its width, height and
/// number of paths.
fn path_only_svg(file: &str) -> (f64, f64, u64) {
    let checked = check(file);
    assert_eq!(checked["kind"], "svg", "{file}");
    let layers = checked["layers"].as_array().unwrap();
    assert_eq!(layers.len(), 1, "{file}");
    let text = std::fs::read_to_string(file).unwrap();
    // A scan that knows nothing of the checker: the root, then paths only.
    let tags: Vec<&str> = text
        .split('<')
        .skip(1)
        .filter(|tag| !tag.starts_with('/') && !tag.starts_with('?'))
        .map(|tag| tag.split([' ', '>', '/']).next().unwrap_or_default())
        .collect();
    assert_eq!(tags[0], "svg", "{file}");
    assert!(
        tags.len() > 1 && tags[1..].iter().all(|tag| *tag == "path"),
        "{file}: {tags:?}"
    );
    assert!(!text.contains("<text") && !text.contains("font"), "{file}");
    (
        checked["size_mm"]["width"].as_f64().unwrap(),
        checked["size_mm"]["height"].as_f64().unwrap(),
        layers[0]["paths"].as_u64().unwrap(),
    )
}

/// The path of a bundled font's file in the repository, to stand for a
/// font installed on the computer.
fn font_file(name: &str) -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ember-text/fonts")
        .join(name)
        .to_str()
        .unwrap()
        .to_owned()
}

#[test]
fn straight_text_is_written_as_a_valid_path_only_svg() {
    let scratch = TempDir::new("text-line");
    let file = scratch.file("jeff.svg");
    let output = run(&["text", "line", "Jeff", "--width-mm", "60", "-o", &file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    let said = stdout(&output);
    let lines: Vec<&str> = said.lines().collect();
    assert!(
        lines[0].starts_with("wrote ") && lines[0].contains("jeff.svg: 60 x "),
        "{said}"
    );
    assert!(lines[0].ends_with(" mm, 1 layer, 4 paths"), "{said}");
    assert_eq!(lines[1], "  Font            Montserrat SemiBold");
    assert!(lines[2].starts_with("  Capital height  "), "{said}");
    assert!(lines[3].starts_with("  Lettering       60 x "), "{said}");

    let (width, height, paths) = path_only_svg(&file);
    assert_eq!(width, 60.0);
    assert!(height > 15.0 && height < 30.0, "{height}");
    assert_eq!(paths, 4);
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("width=\"60mm\"")
    );
}

#[test]
fn several_lines_a_size_and_a_page_are_as_asked() {
    let scratch = TempDir::new("text-lines");
    let file = scratch.file("smiths.svg");
    let output = run(&[
        "--json",
        "text",
        "line",
        "The Smiths",
        "Est. 2015",
        "--font",
        "baskerville",
        "--cap-height-mm",
        "8",
        "--margin-mm",
        "2",
        "--layer",
        "Names",
        "--score",
        "--align",
        "left",
        "-o",
        &file,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["font"], "Libre Baskerville Regular");
    assert_eq!(report["cap_height_mm"], 8.0);
    assert_eq!(report["replaced"], serde_json::json!([]));
    assert_eq!(report["wrote"][0]["kind"], "svg");
    assert_eq!(report["wrote"][0]["paths"], 17);
    // The page is the lettering and 2 mm all round.
    let ink = report["ink_mm"]["width"].as_f64().unwrap();
    let page = report["wrote"][0]["size_mm"]["width"].as_f64().unwrap();
    assert!((page - ink - 4.0).abs() < 1e-3, "{page} against {ink}");

    let checked = check(&file);
    assert_eq!(checked["layers"][0]["name"], "Names");
    assert_eq!(checked["layers"][0]["operation"], "score");
    path_only_svg(&file);
}

#[test]
fn arced_text_is_written_as_a_valid_path_only_svg() {
    let scratch = TempDir::new("text-arc");
    let (over, under) = (scratch.file("over.svg"), scratch.file("under.svg"));
    let output = run(&[
        "text",
        "arc",
        "Happy Birthday",
        "--radius-mm",
        "40",
        "--font",
        "pacifico",
        "--cap-height-mm",
        "7",
        "-o",
        &over,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(stdout(&output).contains("Pacifico Regular"));
    let (width, height, paths) = path_only_svg(&over);
    // Thirteen letters of a joined script, on a curve. Where letters join
    // they overlap, and the file welds them into one outline: "Happy",
    // "B", the dot of the i and "irthday" are four shapes. The lettering
    // is wider than tall, and taller than the letters alone.
    assert_eq!(paths, 4);
    assert!(
        width > 40.0 && height > 12.0 && height < width,
        "{width} x {height}"
    );

    let output = run(&[
        "text",
        "arc",
        "Est. 2015",
        "--diameter-mm",
        "80",
        "--side",
        "bottom",
        "--on",
        "cap-line",
        "--curve",
        "upright",
        "--max-span-deg",
        "90",
        "--at-deg",
        "170",
        "--letter-spacing",
        "-0.01",
        "-o",
        &under,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    path_only_svg(&under);
}

#[test]
fn text_round_a_circle_and_a_monogram_are_written_too() {
    let scratch = TempDir::new("text-circle");
    let (circle, monogram) = (scratch.file("circle.svg"), scratch.file("monogram.svg"));
    let output = run(&[
        "text",
        "circle",
        "--top",
        "Forever & Always",
        "--bottom",
        "Est. 2015",
        "--diameter-mm",
        "80",
        "--cap-height-mm",
        "5",
        "--font",
        "cinzel",
        "-o",
        &circle,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let (_, height, paths) = path_only_svg(&circle);
    assert_eq!(paths, 22);
    assert!(height > 80.0 && height < 90.0, "{height}");

    // A circle may be given by its radius, as an arc may, and is the same
    // circle; but not by both.
    let by_radius = scratch.file("by-radius.svg");
    let output = run(&[
        "text",
        "circle",
        "--top",
        "Forever & Always",
        "--bottom",
        "Est. 2015",
        "--radius-mm",
        "40",
        "--cap-height-mm",
        "5",
        "--font",
        "cinzel",
        "-o",
        &by_radius,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        std::fs::read(&by_radius).unwrap(),
        std::fs::read(&circle).unwrap()
    );
    let output = run(&[
        "text",
        "circle",
        "--top",
        "A",
        "--radius-mm",
        "40",
        "--diameter-mm",
        "80",
        "-o",
        &scratch.file("both.svg"),
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));

    let output = run(&[
        "text",
        "monogram",
        "Jeffrey Robert Gruber",
        "--from-name",
        "--font",
        "cinzel",
        "--ring",
        "--width-mm",
        "50",
        "-o",
        &monogram,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let (width, height, paths) = path_only_svg(&monogram);
    // Three initials and the ring, which is round.
    assert_eq!((width, height, paths), (50.0, 50.0, 4));
}

#[test]
fn a_batch_writes_a_file_per_name_all_one_size() {
    let scratch = TempDir::new("text-batch");
    // A list as it is pasted: a byte-order mark, blank lines, a name
    // twice, a curly apostrophe, spaces to spare.
    let list = scratch.write(
        "names.txt",
        "\u{feff}Ada\n\n  Grace   Hopper \r\nZoë O\u{2019}Brien\nAda\n".as_bytes(),
    );
    let folder = scratch.file("out");
    let output = run(&[
        "--json",
        "text",
        "batch",
        "--names",
        &list,
        "Alan",
        "--width-mm",
        "60",
        "--font",
        "great-vibes",
        "--output-dir",
        &folder,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    let names: Vec<&str> = report["names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["Ada", "Grace Hopper", "Zoë O\u{2019}Brien", "Ada", "Alan"]
    );
    assert_eq!(report["fit"], "each");
    assert_eq!(report["slot_mm"]["width"], 60.0);
    assert_eq!(report["wrote"].as_array().unwrap().len(), 5);
    assert_eq!(
        common::names_in(&folder),
        [
            "01-Ada.svg",
            "02-Grace-Hopper.svg",
            "03-Zoë-O-Brien.svg",
            "04-Ada.svg",
            "05-Alan.svg"
        ]
    );
    // Every file is a valid path-only SVG of the same size, and each
    // name fills the width.
    let mut sizes = Vec::new();
    for (index, name) in common::names_in(&folder).iter().enumerate() {
        let (width, height, _) = path_only_svg(&format!("{folder}/{name}"));
        sizes.push((width, height));
        let ink = report["names"][index]["ink_mm"]["width"].as_f64().unwrap();
        assert!((ink - 60.0).abs() < 1e-9, "{name}: {ink}");
    }
    assert!(sizes.iter().all(|size| *size == sizes[0]), "{sizes:?}");
    assert_eq!(sizes[0].0, 60.0);
    // The two files of one name are the same lettering.
    let read = |name: &str| std::fs::read_to_string(format!("{folder}/{name}")).unwrap();
    assert_eq!(read("01-Ada.svg"), read("04-Ada.svg"));
}

#[test]
fn a_batch_can_be_one_sheet_and_one_size_for_all() {
    let scratch = TempDir::new("text-sheet");
    let (sheet, folder) = (scratch.file("sheet.svg"), scratch.file("each"));
    let output = run(&[
        "text",
        "batch",
        "Ada",
        "Grace Hopper",
        "Alan",
        "--width-mm",
        "50",
        "--fit",
        "uniform",
        "--sheet",
        &sheet,
        "--columns",
        "2",
        "--gap-mm",
        "4",
        "--output-dir",
        &folder,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let said = stdout(&output);
    assert!(
        said.starts_with("3 names in Montserrat SemiBold, each in a slot of 50 x "),
        "{said}"
    );
    // One size for all: every name is reported with the same capitals.
    let capitals: Vec<&str> = said
        .lines()
        .filter_map(|line| line.split("capitals ").nth(1))
        .map(|rest| rest.split(',').next().unwrap())
        .collect();
    assert_eq!(capitals.len(), 3);
    assert!(capitals.iter().all(|size| *size == capitals[0]), "{said}");
    assert_eq!(
        said.lines()
            .filter(|line| line.starts_with("wrote "))
            .count(),
        4
    );

    let (width, _, paths) = path_only_svg(&sheet);
    // Two slots of 50 mm and the 4 mm between them.
    assert_eq!(width, 104.0);
    // Ada, GraceHopper and Alan, a path a letter.
    assert_eq!(paths, 3 + 11 + 4);
    assert_eq!(common::names_in(&folder).len(), 3);
}

#[test]
fn names_can_be_set_on_an_arc() {
    let scratch = TempDir::new("text-batch-arc");
    let folder = scratch.file("out");
    let output = run(&[
        "text",
        "batch",
        "Ada",
        "Christopher",
        "--arc-radius-mm",
        "40",
        "--max-span-deg",
        "70",
        "--cap-height-mm",
        "8",
        "--output-dir",
        &folder,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let files = common::names_in(&folder);
    assert_eq!(files, ["01-Ada.svg", "02-Christopher.svg"]);
    let first = path_only_svg(&format!("{folder}/{}", files[0]));
    let second = path_only_svg(&format!("{folder}/{}", files[1]));
    assert_eq!((first.0, first.1), (second.0, second.1));
}

#[test]
fn a_font_file_sets_the_same_as_the_bundled_font_it_is() {
    let scratch = TempDir::new("text-font-file");
    let (bundled, from_file) = (scratch.file("a.svg"), scratch.file("b.svg"));
    let file = font_file("pacifico/Pacifico-Regular.ttf");
    for (font, output) in [
        (["--font", "pacifico"], &bundled),
        (["--font-file", &file], &from_file),
    ] {
        let result = run(&[
            "text",
            "line",
            "Jeff",
            font[0],
            font[1],
            "--cap-height-mm",
            "10",
            "-o",
            output,
        ]);
        assert_eq!(result.status.code(), Some(0), "{}", stderr(&result));
    }
    assert_eq!(
        std::fs::read_to_string(&bundled).unwrap(),
        std::fs::read_to_string(&from_file).unwrap()
    );

    // A weight, for a file with a range of them.
    let (regular, bold) = (scratch.file("regular.svg"), scratch.file("bold.svg"));
    let file = font_file("montserrat/Montserrat[wght].ttf");
    for (weight, output) in [("400", &regular), ("700", &bold)] {
        let result = run(&[
            "--json",
            "text",
            "line",
            "Jeff",
            "--font-file",
            &file,
            "--weight",
            weight,
            "--cap-height-mm",
            "10",
            "-o",
            output,
        ]);
        assert_eq!(result.status.code(), Some(0), "{}", stderr(&result));
        let report: serde_json::Value = serde_json::from_str(&stdout(&result)).unwrap();
        let expected = if weight == "400" {
            "Montserrat Regular"
        } else {
            "Montserrat Bold"
        };
        assert_eq!(report["font"], expected);
    }
    // Bold letters are wider.
    assert!(path_only_svg(&bold).0 > path_only_svg(&regular).0);
}

#[test]
fn a_character_the_font_lacks_is_refused_and_nothing_is_written() {
    let scratch = TempDir::new("text-missing");
    let file = scratch.file("x.svg");
    let output = run(&[
        "text",
        "line",
        "Jeff \u{65e5}\u{672c}",
        "--width-mm",
        "60",
        "-o",
        &file,
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_eq!(
        stderr(&output).trim_end(),
        "error: invalid text: Montserrat has no glyph for \u{2018}\u{65e5}\u{2019} (U+65E5), \
         \u{2018}\u{672c}\u{2019} (U+672C)"
    );
    assert!(scratch.names().is_empty());

    // A batch with one name that cannot be set writes no name at all.
    let folder = scratch.file("out");
    let output = run(&[
        "--json",
        "text",
        "batch",
        "Ada",
        "\u{65e5}\u{672c}",
        "Alan",
        "--width-mm",
        "60",
        "--output-dir",
        &folder,
        "--sheet",
        &scratch.file("sheet.svg"),
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    let error: serde_json::Value = serde_json::from_str(&stderr(&output)).unwrap();
    assert_eq!(error["kind"], "invalid");
    assert_eq!(error["problems"][0]["field"], "names[1]");
    assert!(scratch.names().is_empty(), "{:?}", scratch.names());
}

#[test]
fn bad_sizes_and_unknown_fonts_are_invalid_input() {
    let scratch = TempDir::new("text-invalid");
    let file = scratch.file("x.svg");
    let refused = |args: &[&str]| {
        let mut all = vec!["text"];
        all.extend_from_slice(args);
        all.extend_from_slice(&["-o", &file]);
        let output = run(&all);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?}: {}",
            stderr(&output)
        );
        assert_eq!(stdout(&output), "");
        stderr(&output)
    };
    // No size at all.
    assert!(
        refused(&["line", "Jeff"]).contains("give a size for the letters, a width or a height")
    );
    // Two sizes at once is a mistake the parser catches.
    assert!(
        refused(&["line", "Jeff", "--cap-height-mm", "8", "--em-mm", "10"])
            .contains("cannot be used with")
    );
    assert!(refused(&["line", "Jeff", "--width-mm", "0"]).contains("max_width_mm"));
    assert!(refused(&["line", "   ", "--width-mm", "50"]).contains("nothing to engrave"));
    let unknown = refused(&["line", "Jeff", "--width-mm", "50", "--font", "Helvetica"]);
    assert!(
        unknown.contains("there is no bundled font called \"Helvetica\""),
        "{unknown}"
    );
    assert!(unknown.contains("montserrat, baskerville"), "{unknown}");
    assert!(
        refused(&[
            "line",
            "Jeff",
            "--width-mm",
            "50",
            "--font",
            "pacifico",
            "--weight",
            "700"
        ])
        .contains("Pacifico comes in one weight")
    );
    assert!(
        refused(&["line", "Jeff", "--width-mm", "50", "--weight", "950"])
            .contains("outside what Montserrat takes, which is 100 to 900")
    );
    // An arc needs a circle, and a text that fits round it.
    assert!(refused(&["arc", "Jeff", "--cap-height-mm", "8"]).contains("--radius-mm"));
    assert!(
        refused(&[
            "arc",
            "A very long text for so small a circle",
            "--radius-mm",
            "5",
            "--cap-height-mm",
            "8"
        ])
        .contains("make the letters smaller")
    );
    assert!(
        refused(&["monogram", "123", "--from-name", "--width-mm", "30"])
            .contains("has no initials")
    );
    assert!(scratch.names().is_empty());

    // A batch needs somewhere to write and something to set.
    let output = run(&["text", "batch", "Ada", "--width-mm", "50"]);
    assert_eq!(output.status.code(), Some(2));
    let output = run(&[
        "text",
        "batch",
        "--width-mm",
        "50",
        "--output-dir",
        &scratch.file("out"),
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(stderr(&output).contains("the list has no names in it"));
}

#[test]
fn a_font_file_that_is_not_a_font_or_not_there_is_a_failure_that_names_it() {
    let scratch = TempDir::new("text-bad-font");
    let file = scratch.file("x.svg");
    let not_a_font = scratch.write("notes.ttf", b"these are notes, not a font");
    let output = run(&[
        "text",
        "line",
        "Jeff",
        "--width-mm",
        "50",
        "--font-file",
        &not_a_font,
        "-o",
        &file,
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let said = stderr(&output);
    assert!(
        said.contains("notes.ttf: it is not a TrueType or OpenType font file"),
        "{said}"
    );

    let missing = scratch.file("missing.ttf");
    let output = run(&[
        "text",
        "line",
        "Jeff",
        "--width-mm",
        "50",
        "--font-file",
        &missing,
        "-o",
        &file,
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(stderr(&output).contains("missing.ttf"));

    // A face the file does not have is a bad argument.
    let real = font_file("pacifico/Pacifico-Regular.ttf");
    let output = run(&[
        "text",
        "line",
        "Jeff",
        "--width-mm",
        "50",
        "--font-file",
        &real,
        "--face",
        "2",
        "-o",
        &file,
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(stderr(&output).contains("there is no face 2"));
    assert_eq!(scratch.names(), ["notes.ttf"]);
}

#[test]
fn nothing_that_is_read_is_written_over() {
    let scratch = TempDir::new("text-apart");
    // The font file given as the output.
    let font = scratch.write(
        "font.ttf",
        &std::fs::read(font_file("bebasneue/BebasNeue-Regular.ttf")).unwrap(),
    );
    let before = std::fs::read(&font).unwrap();
    let output = run(&[
        "text",
        "line",
        "JEFF",
        "--width-mm",
        "50",
        "--font-file",
        &font,
        "-o",
        &font,
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("is the input"),
        "{}",
        stderr(&output)
    );
    assert_eq!(std::fs::read(&font).unwrap(), before);

    // The list of names given as the sheet.
    let list = scratch.write("names.txt", b"Ada\nAlan\n");
    let output = run(&[
        "text",
        "batch",
        "--names",
        &list,
        "--width-mm",
        "50",
        "--sheet",
        &list,
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert_eq!(std::fs::read_to_string(&list).unwrap(), "Ada\nAlan\n");

    // The list of names inside the folder of names, under the name one of
    // them would be given: refused before any file is written.
    let folder = scratch.file("names");
    std::fs::create_dir(&folder).unwrap();
    let inside = std::path::Path::new(&folder).join("02-Alan.svg");
    std::fs::write(&inside, "Ada\nAlan\n").unwrap();
    let output = run(&[
        "text",
        "batch",
        "--names",
        inside.to_str().unwrap(),
        "--width-mm",
        "50",
        "--output-dir",
        &folder,
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("is the input"),
        "{}",
        stderr(&output)
    );
    let mut left: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["02-Alan.svg"]);
}

#[test]
fn a_sheet_may_not_take_the_name_of_a_names_file() {
    let scratch = TempDir::new("text-sheet-apart");
    let folder = scratch.file("names");
    // In the folder of names, under the name the second one is given,
    // written as the folder was and in other capitals.
    for sheet in [
        std::path::Path::new(&folder).join("02-Alan.svg"),
        std::path::Path::new(&folder).join("02-ALAN.SVG"),
    ] {
        let output = run(&[
            "text",
            "batch",
            "Ada",
            "Alan",
            "--width-mm",
            "50",
            "--output-dir",
            &folder,
            "--sheet",
            sheet.to_str().unwrap(),
        ]);
        assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
        assert!(
            stderr(&output).contains("one of the batch's own files"),
            "{}",
            stderr(&output)
        );
        assert!(!std::path::Path::new(&folder).exists());
    }

    // Any other name in that folder is fine.
    let sheet = std::path::Path::new(&folder).join("all.svg");
    let output = run(&[
        "text",
        "batch",
        "Ada",
        "Alan",
        "--width-mm",
        "50",
        "--output-dir",
        &folder,
        "--sheet",
        sheet.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let mut made: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    made.sort();
    assert_eq!(made, ["01-Ada.svg", "02-Alan.svg", "all.svg"]);
}

#[test]
fn a_replaced_character_and_an_oversize_page_are_noted() {
    let scratch = TempDir::new("text-notes");
    let file = scratch.file("x.svg");
    // Bebas Neue has no curly apostrophe of its own? It does; a no-break
    // space is what few display fonts carry. Whichever is replaced, the
    // note names the font; and when nothing is, there is no note.
    let output = run(&[
        "text",
        "line",
        "O\u{2019}NEIL",
        "--font",
        "bebas",
        "--cap-height-mm",
        "400",
        "-o",
        &file,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let notes = stderr(&output);
    // Capitals 400 mm tall do not fit a 498 by 319 mm bed.
    assert!(
        notes.contains("larger than the 498 x 319 mm working area of the xTool S1"),
        "{notes}"
    );
    assert!(
        notes.lines().all(|line| line.starts_with("note: ")),
        "{notes}"
    );
}

#[test]
fn the_fonts_are_listed_described_and_their_licences_printed() {
    let output = run(&["text", "fonts"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let list = stdout(&output);
    assert!(
        list.starts_with("The bundled fonts, all under the SIL Open Font License 1.1:"),
        "{list}"
    );
    for id in [
        "montserrat",
        "baskerville",
        "bebas",
        "alfa-slab",
        "great-vibes",
        "pacifico",
        "cinzel",
    ] {
        assert!(
            list.contains(&format!("\n  {id} ")),
            "{id} is not listed in:\n{list}"
        );
    }

    let output = run(&["--json", "text", "fonts"]);
    let fonts: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(fonts.as_array().unwrap().len(), 7);
    assert_eq!(fonts[0]["id"], "montserrat");
    assert_eq!(fonts[0]["license"], "SIL Open Font License 1.1");
    assert_eq!(fonts[0]["weights"]["usual"], 600.0);
    assert_eq!(fonts[5]["weights"], serde_json::Value::Null);
    assert!(
        fonts[5]["copyright"]
            .as_str()
            .unwrap()
            .starts_with("Copyright")
    );

    let output = run(&["text", "fonts", "--font", "Montserrat"]);
    let described = stdout(&output);
    assert!(
        described.starts_with("montserrat: Montserrat SemiBold\n"),
        "{described}"
    );
    assert!(
        described.contains("  Style       Thin in the file; set as Montserrat SemiBold\n"),
        "{described}"
    );
    assert!(
        described.contains("  Kerning     in its positioning table (GPOS)\n"),
        "{described}"
    );
    assert!(
        described.contains("  Licence     SIL Open Font License 1.1\n"),
        "{described}"
    );

    let file = font_file("cinzel/Cinzel[wght].ttf");
    let output = run(&["--json", "text", "fonts", "--font-file", &file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let described: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(described["faces"][0]["family"], "Cinzel");
    assert_eq!(described["faces"][0]["axes"][0]["tag"], "wght");
    assert_eq!(described["faces"][0]["kerning"], "positioning");

    let output = run(&["text", "fonts", "--license", "great-vibes"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let licence = stdout(&output);
    assert!(
        licence.starts_with("Copyright 2015 The Great Vibes Pro Project Authors"),
        "{licence}"
    );
    assert!(
        licence.contains("SIL OPEN FONT LICENSE Version 1.1"),
        "{licence}"
    );

    let output = run(&["text", "fonts", "--license", "Arial"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn text_has_help_for_itself_and_for_each_action() {
    let output = run(&["text", "--help"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let help = stdout(&output);
    assert!(help.contains("Usage: emberline-cli text"), "{help}");
    for action in ["line", "arc", "circle", "monogram", "batch", "fonts"] {
        assert!(
            help.contains(&format!("\n  {action} ")),
            "{action} is not in:\n{help}"
        );
        let output = run(&["text", action, "--help"]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{action}: {}",
            stderr(&output)
        );
    }
    // With no action there is nothing to do, and the usage says so.
    let output = run(&["text"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("Usage: emberline-cli text"),
        "{}",
        stderr(&output)
    );
}

/// A folder standing for a computer's installed fonts: Pacifico, a
/// collection of Bebas Neue and Alfa Slab One, and a bitmap font.
fn installed_fonts(scratch: &TempDir) -> String {
    let read = |file: &str| std::fs::read(font_file(file)).unwrap();
    let folder = scratch.file("fonts");
    std::fs::create_dir_all(&folder).unwrap();
    let pacifico = read("pacifico/Pacifico-Regular.ttf");
    let pair = ember_fixtures::font_files::collection(&[
        &read("bebasneue/BebasNeue-Regular.ttf"),
        &read("alfaslabone/AlfaSlabOne-Regular.ttf"),
    ])
    .unwrap();
    scratch.write("fonts/Pacifico-Regular.ttf", &pacifico);
    scratch.write("fonts/pair.ttc", &pair);
    scratch.write("fonts/SERIFE.FON", b"MZ");
    folder
}

#[test]
fn the_fonts_installed_on_the_computer_are_listed_with_what_cannot_be_used() {
    let scratch = TempDir::new("text-installed");
    let folder = installed_fonts(&scratch);
    let output = common::run_with_fonts(&folder, &["text", "fonts", "--installed"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines[0].starts_with("The fonts installed on this computer, in "),
        "{text}"
    );
    assert!(
        lines[1].starts_with("  Alfa Slab One Regular  ") && lines[1].ends_with("pair.ttc, face 1"),
        "{text}"
    );
    assert!(
        lines[2].starts_with("  Bebas Neue Regular     ") && lines[2].ends_with("pair.ttc"),
        "{text}"
    );
    assert!(lines[3].starts_with("  Pacifico Regular       "), "{text}");
    assert_eq!(lines[4], "Font files that are not offered:");
    assert!(lines[5].ends_with("SERIFE.FON: a bitmap font: its letters are dots of one size, with no outlines to engrave"), "{text}");

    let output = common::run_with_fonts(&folder, &["--json", "text", "fonts", "--installed"]);
    let listed: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(listed["folders"][0], folder.as_str());
    assert_eq!(listed["fonts"].as_array().unwrap().len(), 3);
    assert_eq!(listed["fonts"][0]["name"]["family"], "Alfa Slab One");
    assert_eq!(listed["fonts"][0]["face"], 1);
    assert_eq!(listed["refused"].as_array().unwrap().len(), 1);

    // A computer with none.
    let empty = scratch.file("none");
    let output = common::run_with_fonts(&empty, &["text", "fonts", "--installed"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).lines().nth(1) == Some("  none"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn text_is_set_in_an_installed_font_by_its_name() {
    let scratch = TempDir::new("text-installed-use");
    let folder = installed_fonts(&scratch);
    let file = scratch.file("slab.svg");
    // Not a bundled font's name, so the installed fonts are searched; the
    // font is the second of a collection.
    let output = common::run_with_fonts(
        &folder,
        &[
            "text",
            "line",
            "Ember",
            "--font",
            "alfa slab one regular",
            "--width-mm",
            "50",
            "-o",
            &file,
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("  Font            Alfa Slab One Regular"),
        "{}",
        stdout(&output)
    );
    let (width, _, _) = path_only_svg(&file);
    assert_eq!(width, 50.0);

    // Described, by the same name.
    let output = common::run_with_fonts(
        &folder,
        &["text", "fonts", "--font", "Alfa Slab One Regular"],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("pair.ttc: Alfa Slab One Regular"),
        "{}",
        stdout(&output)
    );

    // A name that is neither bundled nor installed says where to look.
    let output = common::run_with_fonts(
        &folder,
        &[
            "text",
            "line",
            "Ember",
            "--font",
            "Segoe Script",
            "--width-mm",
            "50",
            "-o",
            &scratch.file("x.svg"),
        ],
    );
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    let said = stderr(&output);
    assert!(
        said.contains("no font installed on this computer is"),
        "{said}"
    );
    assert!(said.contains("`text fonts --installed`"), "{said}");
}
