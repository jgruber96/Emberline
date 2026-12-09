//! The command line as a whole: help, version, the shared options and the
//! exit statuses.

mod common;

use common::{TempFile, run, stderr, stdout};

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
