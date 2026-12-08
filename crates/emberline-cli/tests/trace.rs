//! `emberline-cli trace` while it is a stub.
//!
//! These tests pin the stub's behaviour. The session that implements `trace`
//! (see the header of `src/commands/trace.rs`) replaces this whole file with
//! tests of the real command.

mod common;

use common::{run, stderr, stdout};

#[test]
fn trace_reports_that_it_is_not_implemented_yet() {
    let output = run(&["trace", "input.png", "--some-option", "-o", "output.file"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    let message = stderr(&output);
    assert!(
        message.contains("`trace` is not implemented yet"),
        "{message}"
    );
    assert!(
        message.contains("workstream 1 (branch ws-trace)"),
        "{message}"
    );
}

#[test]
fn trace_with_no_arguments_is_the_same() {
    let output = run(&["trace"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
}

#[test]
fn trace_has_help() {
    let output = run(&["trace", "--help"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Usage: emberline-cli trace"),
        "{}",
        stdout(&output)
    );
}
