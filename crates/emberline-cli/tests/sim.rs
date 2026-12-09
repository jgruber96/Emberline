//! `emberline-cli sim` while it is a stub.
//!
//! These tests pin the stub's behaviour. The session that implements `sim`
//! (see the header of `src/commands/sim.rs`) replaces this whole file with
//! tests of the real command.

mod common;

use common::{run, stderr, stdout};

#[test]
fn sim_reports_that_it_is_not_implemented_yet() {
    let output = run(&["sim", "input.png", "--some-option", "-o", "output.file"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    let message = stderr(&output);
    assert!(
        message.contains("`sim` is not implemented yet"),
        "{message}"
    );
    assert!(
        message.contains("workstream 5 (branch ws-sim)"),
        "{message}"
    );
}

#[test]
fn sim_with_no_arguments_is_the_same() {
    let output = run(&["sim"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
}

#[test]
fn sim_has_help() {
    let output = run(&["sim", "--help"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Usage: emberline-cli sim"),
        "{}",
        stdout(&output)
    );
}
