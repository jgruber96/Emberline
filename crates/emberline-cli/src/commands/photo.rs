//! `emberline-cli photo`: continuous tone to laser dots (brief section 4.2).
//!
//! **A stub.** `ember-photo` is built in Phase 1 by workstream 2 on branch `ws-photo`, which
//! replaces [`Args`] and [`run`] here with the real thing and replaces
//! `tests/photo.rs` with real tests. Until then the command exits with status 3.
//! The stub is listed in PLAN.md.
//!
//! It takes whatever follows its first plain argument as more of the same,
//! `--json`, `--profile` and `--help` included. Until the real command is
//! here, those belong before `photo` or directly after it.

use std::ffi::OsString;

use ember_core::error::Result;

use crate::commands::not_implemented;
use crate::context::Context;

/// The arguments of `photo`.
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

/// Runs `photo`.
pub fn run(_args: &Args, _context: &Context) -> Result<()> {
    Err(not_implemented("photo", "workstream 2 (branch ws-photo)"))
}
