//! `emberline-cli geom` while it is a stub.
//!
//! These tests pin the stub's behaviour. The session that implements `geom`
//! (see the header of `src/commands/geom.rs`) replaces this whole file with
//! tests of the real command.

mod common;

use common::{run, stderr, stdout};

#[test]
fn geom_reports_that_it_is_not_implemented_yet() {
    let output = run(&["geom", "input.png", "--some-option", "-o", "output.file"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    let message = stderr(&output);
    assert!(
        message.contains("`geom` is not implemented yet"),
        "{message}"
    );
    assert!(
        message.contains("workstream 3 (branch ws-geom)"),
        "{message}"
    );
}

#[test]
fn geom_with_no_arguments_is_the_same() {
    let output = run(&["geom"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
}

#[test]
fn geom_has_help() {
    let output = run(&["geom", "--help"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Usage: emberline-cli geom"),
        "{}",
        stdout(&output)
    );
}
