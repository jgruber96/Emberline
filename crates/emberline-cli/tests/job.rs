//! `emberline-cli job`.

mod common;

use common::{TempDir, TempFile, run, stderr, stdout};
use ember_core::geometry::Size;
use ember_core::id::ModuleId;
use ember_core::job::Job;
use ember_core::machine::{MachineProfile, RotaryMode};
use ember_core::settings::Setting;

#[test]
fn example_prints_a_job_document_that_is_valid() {
    let output = run(&["job", "example"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let job = Job::from_json(&stdout(&output)).unwrap();
    assert_eq!(job, Job::example());
    job.validate(&MachineProfile::default()).unwrap();
}

#[test]
fn the_example_can_be_written_to_a_file() {
    let scratch = TempDir::new("job-example");
    let path = scratch.file("jobs/coaster.json");
    let output = run(&["job", "example", "--output", &path]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).ends_with("coaster.json: emberline.job\n"),
        "{}",
        stdout(&output)
    );
    assert!(stdout(&output).starts_with("wrote "), "{}", stdout(&output));
    // The file is the document that is otherwise printed, and checks clean.
    let printed = run(&["job", "example"]);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), stdout(&printed));
    let checked = run(&["job", "check", &path]);
    assert_eq!(checked.status.code(), Some(0), "{}", stderr(&checked));

    // With --json, what was written is reported as JSON.
    let output = run(&["job", "example", "-o", &path, "--json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["wrote"][0]["kind"], "document");
    assert_eq!(report["wrote"][0]["format"], "emberline.job");
}

#[test]
fn a_job_on_a_material_not_to_laser_is_checked_with_a_warning() {
    let mut job = Job::example();
    job.material.name = "Adhesive vinyl".to_owned();
    let file = TempFile::new("vinyl-job.json", &job.to_json().unwrap());
    let output = run(&["job", "check", file.arg()]);
    // The job is a valid description; the warning is about the material.
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output)
            .contains("DO NOT    laser this: its name is on the do-not-laser list (PVC and vinyl)"),
        "{}",
        stdout(&output)
    );
    let note = stderr(&output);
    assert!(
        note.starts_with("note: Adhesive vinyl is on the do-not-laser list (PVC and vinyl): "),
        "{note}"
    );

    let output = run(&["job", "check", file.arg(), "--json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["do_not_laser"][0], "pvc");
    assert!(stderr(&output).starts_with("note: "));
}

#[test]
fn the_example_checks_clean() {
    let example = run(&["job", "example"]);
    let file = TempFile::new("example-job.json", &stdout(&example));
    let output = run(&["job", "check", file.arg()]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.starts_with("Photo on a wooden coaster: valid\n"),
        "{text}"
    );
    assert!(text.contains("1125 x 1125 px"), "{text}");
    assert!(text.contains("no settings yet"), "{text}");
}

#[test]
fn check_as_json_reports_the_pixel_grid() {
    let mut job = Job::example();
    job.design_size_mm = Size::new(100.0, 62.5);
    let file = TempFile::new("grid-job.json", &job.to_json().unwrap());
    let output = run(&["job", "check", file.arg(), "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["valid"], true);
    assert_eq!(report["layers"][0]["grid_px"]["width"], 1250);
    assert_eq!(report["layers"][0]["grid_px"]["height"], 781);
    let engraved = report["layers"][0]["engraved_size_mm"]["height"]
        .as_f64()
        .unwrap();
    assert!((engraved - 62.48).abs() < 1e-9, "{engraved}");
}

#[test]
fn check_lists_every_problem_and_exits_2() {
    let mut job = Job::example();
    job.module = ModuleId::new("co2-55w").unwrap();
    job.rotary_mode = Some(RotaryMode::Chuck);
    job.layers[0].settings.power_percent = Some(Setting::manual(140.0));
    let file = TempFile::new("bad-job.json", &job.to_json().unwrap());

    let output = run(&["job", "check", file.arg()]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stdout(&output), "");
    let message = stderr(&output);
    assert!(message.starts_with("error: invalid job: "), "{message}");
    assert!(
        message.contains("module: co2-55w is not a module of xTool S1"),
        "{message}"
    );
    assert!(
        message.contains("rotary_mode: must be absent for a flat object"),
        "{message}"
    );
    assert!(
        message.contains("layers[0].settings.power_percent.value"),
        "{message}"
    );
}

#[test]
fn check_is_against_the_profile_in_use() {
    // 650 mm/s is too fast for the built-in machine but fine for a faster one.
    let mut job = Job::example();
    job.layers[0].settings.speed_mm_per_s = Some(Setting::manual(650.0));
    let job_file = TempFile::new("fast-job.json", &job.to_json().unwrap());

    let output = run(&["job", "check", job_file.arg()]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("top speed of 600 mm/s"),
        "{}",
        stderr(&output)
    );

    let mut faster = MachineProfile::xtool_s1();
    faster.top_speed_mm_per_s = 800.0;
    let profile_file = TempFile::new("fast-profile.json", &faster.to_json().unwrap());
    let output = run(&[
        "--profile",
        profile_file.arg(),
        "job",
        "check",
        job_file.arg(),
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("settings incomplete"),
        "{}",
        stdout(&output)
    );
}

/// A file that is a job document but whose contents do not read is invalid
/// input (status 2), not a file that could not be read (status 1): what is
/// wrong is a value in it, and the message says where.
#[test]
fn check_of_a_job_whose_contents_do_not_read_is_invalid_input() {
    let example = Job::example().to_json().unwrap();
    let cases = [
        // A value its own type refuses.
        (
            "zero-interval-job.json",
            example.replace("\"line_interval_mm\": 0.08", "\"line_interval_mm\": 0"),
            "invalid line interval: must be greater than zero at line ",
        ),
        // A key that does not exist: `tone_curve`, misspelt.
        (
            "unknown-key-job.json",
            example.replace("\"tone_curve\"", "\"tone_curv\""),
            "unknown field `tone_curv`, expected one of ",
        ),
        // A key that is missing.
        (
            "missing-key-job.json",
            example.replace("\"module\": \"blue-20w\",", ""),
            "missing field `module` at line ",
        ),
    ];
    for (name, text, expected) in cases {
        assert_ne!(text, example, "{name} is the example unchanged");
        let file = TempFile::new(name, &text);

        let output = run(&["job", "check", file.arg()]);
        assert_eq!(output.status.code(), Some(2), "{name}");
        assert_eq!(stdout(&output), "", "{name}");
        let message = stderr(&output);
        assert!(
            message.starts_with("error: invalid emberline.job in "),
            "{message}"
        );
        assert!(message.contains(expected), "{message}");

        let output = run(&["--json", "job", "check", file.arg()]);
        assert_eq!(output.status.code(), Some(2), "{name}");
        let error: serde_json::Value = serde_json::from_str(stderr(&output).trim()).unwrap();
        assert_eq!(error["kind"], "invalid", "{name}");
        assert!(
            error["problems"][0]["message"]
                .as_str()
                .unwrap()
                .contains(expected),
            "{error}"
        );
    }
}

#[test]
fn check_of_a_missing_or_malformed_file_is_a_failure() {
    let output = run(&["job", "check", "no-such-job.json"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("no-such-job.json"),
        "{}",
        stderr(&output)
    );

    let file = TempFile::new("malformed-job.json", "{ \"format\": \"emberline.job\" }");
    let output = run(&["job", "check", file.arg()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("cannot read emberline.job"),
        "{}",
        stderr(&output)
    );
}

/// A name in a file is shown, but cannot send the terminal an escape
/// sequence.
#[test]
fn control_characters_in_a_job_file_do_not_reach_the_terminal() {
    let mut document: serde_json::Value =
        serde_json::from_slice(&run(&["job", "example"]).stdout).unwrap();
    document["data"]["material"]["name"] = "vinyl[1m sheet".into();
    let file = TempFile::new("job-escape.json", &document.to_string());
    let output = run(&["job", "check", file.arg()]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("do-not-laser"),
        "{}",
        stderr(&output)
    );
    for said in [&output.stdout, &output.stderr] {
        assert!(!said.contains(&0x1b), "{}", String::from_utf8_lossy(said));
    }
    // Nor as JSON.
    let output = run(&["job", "check", file.arg(), "--json"]);
    assert!(!output.stdout.contains(&0x1b));
}

#[test]
fn a_draft_is_started_reported_previewed_and_exported() {
    let scratch = TempDir::new("job-draft");
    let draft = scratch.file("badge.json");
    let output = run(&[
        "job",
        "new",
        "--source",
        "clip_art",
        "--name",
        "Badge",
        "--picture",
        &common::fixture("shapes/badge"),
        "--material",
        "slate",
        "-o",
        &draft,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).ends_with("badge.json: emberline.draft\n"),
        "{}",
        stdout(&output)
    );

    let output = run(&["job", "report", &draft]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.starts_with("Badge: ready to export\n"), "{text}");
    assert!(
        text.contains("Outline: filled engrave, 125 lines/cm (chosen for you)"),
        "{text}"
    );
    let output = run(&["--json", "job", "report", &draft]);
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["ready"], true);
    assert_eq!(report["layers"][0]["settings_state"], "empty");
    assert!(report["layers"][0]["settings"]["power_percent"].is_null());
    assert_eq!(report["geometry"]["shape"], "flat");

    for stage in ["source", "prepared", "output", "burn"] {
        let picture = scratch.file(&format!("{stage}.png"));
        let output = run(&[
            "job", "preview", &draft, "--stage", stage, "--width", "120", "-o", &picture,
        ]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{stage}: {}",
            stderr(&output)
        );
        assert!(stdout(&output).contains(": 120 x "), "{}", stdout(&output));
    }
    let output = run(&[
        "job",
        "preview",
        &draft,
        "--stage",
        "sideways",
        "-o",
        &scratch.file("x.png"),
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));

    let folder = scratch.file("out");
    let output = run(&["job", "export", &draft, "-o", &folder]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("Badge.svg: 80 x 80 mm, 1 layer"), "{text}");
    assert!(
        text.contains("Badge - job sheet.pdf: job sheet, 1 page"),
        "{text}"
    );
    assert!(
        text.contains("Next, in xTool Studio:\n  1. Import the SVG"),
        "{text}"
    );
    assert_eq!(
        common::names_in(&folder),
        ["Badge - job sheet.pdf", "Badge.svg"]
    );

    // What was written passes its own check, the sheet included.
    let output = run(&[
        "export",
        "check",
        &format!("{folder}/Badge - job sheet.pdf"),
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("a job sheet, 1 page, with a thumbnail"),
        "{}",
        stdout(&output)
    );
    let output = run(&["--json", "export", "check", &format!("{folder}/Badge.svg")]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));

    let output = run(&["--json", "job", "export", &draft, "-o", &folder]);
    let exported: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(exported["wrote"][1]["kind"], "job_sheet");
    assert_eq!(exported["wrote"][1]["pages"], 1);
    assert!(exported["next"].as_array().unwrap().len() >= 2);
}

#[test]
fn a_draft_that_is_not_ready_is_reported_and_not_exported() {
    let scratch = TempDir::new("job-unready");
    let draft = scratch.file("words.json");
    let output = run(&[
        "job", "new", "--source", "text", "--name", "Words", "-o", &draft,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));

    // Checking is not failing.
    let output = run(&["--json", "job", "report", &draft]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["ready"], false);
    let fields: Vec<&str> = report["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["field"].as_str().unwrap())
        .collect();
    assert!(
        fields.contains(&"material") && fields.contains(&"text.text"),
        "{fields:?}"
    );

    let folder = scratch.file("out");
    let output = run(&["job", "export", &draft, "-o", &folder]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(stderr(&output).contains("material"), "{}", stderr(&output));
    assert!(!std::path::Path::new(&folder).exists());

    // A text job has no picture, and the others need one.
    let output = run(&[
        "job",
        "new",
        "--source",
        "photo",
        "--name",
        "P",
        "-o",
        &scratch.file("p.json"),
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    let output = run(&[
        "job",
        "new",
        "--source",
        "pottery",
        "--name",
        "P",
        "-o",
        &scratch.file("p.json"),
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
}

#[test]
fn a_draft_set_in_an_installed_font_says_so_where_the_font_is_missing() {
    let scratch = TempDir::new("job-installed-font");
    let fonts = scratch.file("fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    let pacifico = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ember-text/fonts/pacifico/Pacifico-Regular.ttf");
    scratch.write("fonts/Handwriting.ttf", &std::fs::read(pacifico).unwrap());
    let draft = scratch.file("sign.json");
    let output = run(&[
        "job",
        "new",
        "--source",
        "text",
        "--name",
        "Sign",
        "--material",
        "slate",
        "-o",
        &draft,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    // Set it in the installed font, as the app records one.
    let mut written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&draft).unwrap()).unwrap();
    written["data"]["text"]["text"] = "Ember".into();
    written["data"]["text"]["font"] = serde_json::json!({"family": "Pacifico", "style": "Regular"});
    std::fs::write(&draft, serde_json::to_string_pretty(&written).unwrap()).unwrap();

    // On the computer that has it, the job is ready and exports.
    let output = common::run_with_fonts(&fonts, &["--json", "job", "report", &draft]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["ready"], true, "{report}");
    let out = scratch.file("out");
    let output = common::run_with_fonts(&fonts, &["job", "export", &draft, "-o", &out]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));

    // On one that does not, the report names the font, and nothing is made.
    let elsewhere = scratch.file("no fonts");
    let output = common::run_with_fonts(&elsewhere, &["job", "report", &draft]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains(
            "the job is set in Pacifico Regular, a font installed on the computer it was made on"
        ),
        "{text}"
    );
    let output = common::run_with_fonts(
        &elsewhere,
        &["job", "export", &draft, "-o", &scratch.file("out2")],
    );
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("Pacifico Regular"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_photo_drafts_subject_is_found_kept_shown_and_forgotten() {
    let scratch = TempDir::new("job-subject");
    let scene = ember_fixtures::subject::portrait(640, 480, 1).unwrap();
    let bytes =
        ember_export::png::write_picture(&ember_core::raster::Picture::Rgb8(scene.picture.clone()))
            .unwrap();
    let picture = scratch.write("portrait.png", &bytes);
    let draft = scratch.file("portrait.json");
    let output = run(&[
        "job",
        "new",
        "--source",
        "photo",
        "--name",
        "Portrait",
        "--picture",
        &picture,
        "--material",
        "wood",
        "-o",
        &draft,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(!std::fs::read_to_string(&draft).unwrap().contains("subject"));

    // Found with no box, and written into a draft of its own.
    let found = scratch.file("found.json");
    let output = run(&["job", "subject", &draft, "-o", &found]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.starts_with("Portrait: the subject is "), "{text}");
    assert!(text.contains("% of the photo, found in the box"), "{text}");
    assert!(text.contains(", which was guessed"), "{text}");
    assert!(text.contains("found.json: emberline.draft"), "{text}");
    let kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&found).unwrap()).unwrap();
    let subject = &kept["data"]["photo"]["subject"];
    assert_eq!(subject["guessed"], true);
    assert!(
        subject["mask_png"]
            .as_str()
            .unwrap()
            .starts_with("iVBORw0KGgo")
    );

    // With a box, in the photo's pixels.
    let [x, y, w, h] = scene.region;
    let given = format!("{},{},{},{}", x * 640.0, y * 480.0, w * 640.0, h * 480.0);
    let boxed = scratch.file("boxed.json");
    let output = run(&[
        "--json", "job", "subject", &draft, "--box", &given, "-o", &boxed,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["guessed"], false);
    assert_eq!(report["box_px"][0], (x * 640.0).round());
    let share = report["share"].as_f64().unwrap();
    assert!(share > 0.25 && share < 0.5, "{share}");

    // The draft is ready, and its subject can be looked at over the photo:
    // the `subject` stage is clear where the photo is left out.
    let output = run(&["--json", "job", "report", &boxed]);
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["ready"], true, "{report}");
    let shown = scratch.file("subject.png");
    let output = run(&[
        "job", "preview", &boxed, "--stage", "subject", "--width", "160", "-o", &shown,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let ember_core::raster::Picture::Rgba8(shown) =
        ember_import::decode(&std::fs::read(&shown).unwrap())
            .unwrap()
            .picture
    else {
        panic!("a preview is RGBA");
    };
    assert_eq!((shown.width(), shown.height()), (160, 120));
    assert_eq!(shown[(5, 5)][3], 0, "the wall");
    assert_eq!(shown[(80, 60)][3], 255, "the face");

    // Forgotten again, the draft is as it began.
    let cleared = scratch.file("cleared.json");
    let output = run(&["job", "subject", &boxed, "--clear", "-o", &cleared]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("no subject is kept"),
        "{}",
        stdout(&output)
    );
    assert_eq!(
        std::fs::read_to_string(&cleared).unwrap(),
        std::fs::read_to_string(&draft).unwrap()
    );

    // What cannot be done is said, and nothing is written.
    let nowhere = scratch.file("nowhere.json");
    for (options, message) in [
        (vec!["--box", "1,2,3"], "four numbers"),
        (vec!["--box", "700,10,50,50"], "not a box on the photo"),
        (vec!["--box", "1,2,3,4", "--clear"], "cannot be used with"),
    ] {
        let mut args = vec!["job", "subject", draft.as_str(), "-o", nowhere.as_str()];
        args.extend(options.iter());
        let output = run(&args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{options:?}: {}",
            stderr(&output)
        );
        assert!(
            stderr(&output).contains(message),
            "{options:?}: {}",
            stderr(&output)
        );
        assert!(!std::path::Path::new(&nowhere).exists());
    }
    // The draft it read is never the one it writes.
    let output = run(&["job", "subject", &draft, "-o", &draft]);
    assert_ne!(output.status.code(), Some(0));
    // And only a photo has a subject.
    let text_draft = scratch.file("text.json");
    let output = run(&[
        "job",
        "new",
        "--source",
        "text",
        "--name",
        "Name",
        "-o",
        &text_draft,
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let output = run(&["job", "subject", &text_draft, "-o", &nowhere]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("only a photo has a subject"),
        "{}",
        stderr(&output)
    );
}
