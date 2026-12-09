//! `emberline-cli export` while it is a stub.
//!
//! These tests pin the stub's behaviour. The session that implements `export`
//! (see the header of `src/commands/export.rs`) replaces this whole file with
//! tests of the real command.

mod common;

use common::{run, stderr, stdout};

#[test]
fn export_reports_that_it_is_not_implemented_yet() {
    let output = run(&["export", "input.png", "--some-option", "-o", "output.file"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    let message = stderr(&output);
    assert!(
        message.contains("`export` is not implemented yet"),
        "{message}"
    );
    assert!(message.contains("Phase 2 (integration)"), "{message}");
}

#[test]
fn export_with_no_arguments_is_the_same() {
    let output = run(&["export"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
}

#[test]
fn export_has_help() {
    let output = run(&["export", "--help"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Usage: emberline-cli export"),
        "{}",
        stdout(&output)
    );
}
