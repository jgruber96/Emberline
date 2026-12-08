//! `emberline-cli photo` while it is a stub.
//!
//! These tests pin the stub's behaviour. The session that implements `photo`
//! (see the header of `src/commands/photo.rs`) replaces this whole file with
//! tests of the real command.

mod common;

use common::{run, stderr, stdout};

#[test]
fn photo_reports_that_it_is_not_implemented_yet() {
    let output = run(&["photo", "input.png", "--some-option", "-o", "output.file"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    let message = stderr(&output);
    assert!(
        message.contains("`photo` is not implemented yet"),
        "{message}"
    );
    assert!(
        message.contains("workstream 2 (branch ws-photo)"),
        "{message}"
    );
}

#[test]
fn photo_with_no_arguments_is_the_same() {
    let output = run(&["photo"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
}

#[test]
fn photo_has_help() {
    let output = run(&["photo", "--help"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Usage: emberline-cli photo"),
        "{}",
        stdout(&output)
    );
}
