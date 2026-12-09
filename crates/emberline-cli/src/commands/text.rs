//! `emberline-cli text`: names and text as outlines (brief section 4.3).
//!
//! **A stub.** `ember-text` is built in Phase 1 by workstream 4 on branch `ws-text`, which
//! replaces [`Args`] and [`run`] here with the real thing and replaces
//! `tests/text.rs` with real tests. Until then the command exits with status 3.
//! The stub is listed in PLAN.md.
//!
//! It takes its first argument that is not one of the shared options, and
//! everything after it, as its own: `--json`, `--profile` and `--help` are
//! no longer seen once they come later. Until the real command is here, they
//! belong before `text` or directly after it.

use std::ffi::OsString;

use ember_core::error::Result;

use crate::commands::not_implemented;
use crate::context::Context;

/// The arguments of `text`.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// Anything at all: accepted and ignored, so that a full command line
    /// reports "not implemented yet" rather than a usage error.
    #[arg(
        trailing_var_arg = true,
        allow_hyphen_values = true,
        hide = true,
        value_name = "ARGS"
    )]
    _rest: Vec<OsString>,
}

/// Runs `text`.
pub fn run(_args: &Args, _context: &Context) -> Result<()> {
    Err(not_implemented("text", "workstream 4 (branch ws-text)"))
}
