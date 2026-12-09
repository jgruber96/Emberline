//! `emberline-cli text` while it is a stub.
//!
//! These tests pin the stub's behaviour. The session that implements `text`
//! (see the header of `src/commands/text.rs`) replaces this whole file with
//! tests of the real command.

mod common;

use common::{run, stderr, stdout};

#[test]
fn text_reports_that_it_is_not_implemented_yet() {
    let output = run(&["text", "input.png", "--some-option", "-o", "output.file"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    let message = stderr(&output);
    assert!(
        message.contains("`text` is not implemented yet"),
        "{message}"
    );
    assert!(
        message.contains("workstream 4 (branch ws-text)"),
        "{message}"
    );
}

#[test]
fn text_with_no_arguments_is_the_same() {
    let output = run(&["text"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
}

#[test]
fn text_has_help() {
    let output = run(&["text", "--help"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Usage: emberline-cli text"),
        "{}",
        stdout(&output)
    );
}
