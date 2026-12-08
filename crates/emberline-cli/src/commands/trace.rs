//! `emberline-cli trace`: raster to clean vector (brief section 4.1).
//!
//! **A stub.** `ember-trace` is built in Phase 1 by workstream 1 on branch `ws-trace`, which
//! replaces [`Args`] and [`run`] here with the real thing and replaces
//! `tests/trace.rs` with real tests. Until then the command exits with status 3.
//! The stub is listed in PLAN.md.
//!
//! It takes whatever follows its first plain argument as more of the same,
//! `--json`, `--profile` and `--help` included. Until the real command is
//! here, those belong before `trace` or directly after it.

use std::ffi::OsString;

use ember_core::error::Result;

use crate::commands::not_implemented;
use crate::context::Context;

/// The arguments of `trace`.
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

/// Runs `trace`.
pub fn run(_args: &Args, _context: &Context) -> Result<()> {
    Err(not_implemented("trace", "workstream 1 (branch ws-trace)"))
}
