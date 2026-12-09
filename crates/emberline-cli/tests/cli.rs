//! The command line as a whole: help, version, the shared options and the
//! exit statuses.

mod common;

use common::{TempDir, TempFile, run, stderr, stdout};

#[test]
fn help_names_the_product_and_lists_every_subcommand() {
    let output = run(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    let help = stdout(&output);
    assert!(
        help.starts_with("Emberline prepares artwork for a laser"),
        "{help}"
    );
    for subcommand in [
        "import",
        "trace",
        "photo",
        "geom",
        "text",
        "sim",
        "export",
        "profile",
        "materials",
        "job",
    ] {
        assert!(
            help.lines()
                .any(|line| line.trim_start().starts_with(&format!("{subcommand} "))),
            "`{subcommand}` is not listed in:\n{help}"
        );
    }
    assert!(help.contains("--profile <FILE>"), "{help}");
    assert!(help.contains("--json"), "{help}");
    assert!(help.contains("Exit status:"), "{help}");
    assert!(
        help.contains("3  the command is not implemented yet"),
        "{help}"
    );
}

#[test]
fn version_is_the_engine_version() {
    let output = run(&["--version"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        format!("emberline-cli {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn no_subcommand_is_a_usage_error() {
    let output = run(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("Usage: emberline-cli"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn an_unknown_subcommand_is_a_usage_error() {
    let output = run(&["engrave"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("unrecognized subcommand 'engrave'"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_missing_profile_file_is_a_failure_that_names_the_file() {
    let output = run(&["--profile", "no-such-profile.json", "materials"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    let message = stderr(&output);
    assert!(message.starts_with("error: "), "{message}");
    assert!(message.contains("no-such-profile.json"), "{message}");
}

#[test]
fn the_profile_option_works_after_the_subcommand_too() {
    let output = run(&["materials", "--profile", "no-such-profile.json"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("no-such-profile.json"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_file_that_is_not_a_profile_is_a_failure() {
    let file = TempFile::new("not-a-profile.json", "this is not JSON");
    let output = run(&["--profile", file.arg(), "materials"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("cannot read emberline.machine-profile"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn with_json_errors_are_json_too() {
    let output = run(&["--json", "--profile", "no-such-profile.json", "materials"]);
    assert_eq!(output.status.code(), Some(1));
    let error: serde_json::Value = serde_json::from_str(stderr(&output).trim()).unwrap();
    assert_eq!(error["kind"], "io");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("no-such-profile.json")
    );
    assert_eq!(error["problems"].as_array().unwrap().len(), 0);
}

/// The convention is that errors are JSON under --json; that holds for a
/// command line that could not be understood, too.
#[test]
fn with_json_a_usage_error_is_json_too() {
    for args in [
        &["--json", "import"][..],
        &["export", "check", "--json"][..],
        &["--json", "no-such-command"][..],
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert_eq!(stdout(&output), "", "{args:?}");
        let error: serde_json::Value = serde_json::from_str(stderr(&output).trim())
            .unwrap_or_else(|problem| panic!("{args:?}: {problem}: {}", stderr(&output)));
        assert_eq!(error["kind"], "invalid", "{args:?}");
        assert!(
            error["message"].as_str().unwrap().contains("Usage:"),
            "{error}"
        );
    }
    // Without --json the parser's own message stands, and help is not an error.
    let output = run(&["import"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).starts_with("error: "),
        "{}",
        stderr(&output)
    );
    let output = run(&["--json", "--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("Usage:"));
}

/// The profile file is an input like any other: nothing is written over it.
#[test]
fn the_profile_in_use_is_never_written_over() {
    let scratch = TempDir::new("cli-profile-kept");
    let shown = run(&["profile", "show", "--json"]);
    let profile = scratch.write("profile.json", &shown.stdout);
    let before = std::fs::read(&profile).unwrap();

    let output = run(&[
        "--profile",
        &profile,
        "job",
        "example",
        "--output",
        &profile,
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("is the input"),
        "{}",
        stderr(&output)
    );
    assert_eq!(std::fs::read(&profile).unwrap(), before);

    // Nor by a subcommand that has an input of its own to keep apart.
    let picture = common::fixture("ramps/photo");
    let output = run(&["--profile", &profile, "import", &picture, "-o", &profile]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert_eq!(std::fs::read(&profile).unwrap(), before);
}

/// A folder where a file was meant, and a file that is not text where a
/// document was meant, are each named for what they are.
#[test]
fn a_folder_or_a_picture_given_as_a_document_is_said_to_be_one() {
    let scratch = TempDir::new("cli-wrong-kind");
    let folder = scratch.file("");
    let output = run(&["job", "check", &folder]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("it is a folder, not a file"),
        "{}",
        stderr(&output)
    );

    let picture = common::fixture("ramps/photo");
    for args in [
        &["job", "check", &picture][..],
        &["--profile", &picture, "profile", "show"][..],
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(
            stderr(&output).contains("it is not text"),
            "{}",
            stderr(&output)
        );
    }
}
