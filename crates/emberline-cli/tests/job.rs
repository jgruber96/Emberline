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
