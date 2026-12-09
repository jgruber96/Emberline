//! `emberline-cli geom`: object geometry and fit checks (brief section 4.4).
//!
//! **A stub.** `ember-geom` is built in Phase 1 by workstream 3 on branch `ws-geom`, which
//! replaces [`Args`] and [`run`] here with the real thing and replaces
//! `tests/geom.rs` with real tests. Until then the command exits with status 3.
//! The stub is listed in PLAN.md.
//!
//! It takes its first argument that is not one of the shared options, and
//! everything after it, as its own: `--json`, `--profile` and `--help` are
//! no longer seen once they come later. Until the real command is here, they
//! belong before `geom` or directly after it.

use std::ffi::OsString;

use ember_core::error::Result;

use crate::commands::not_implemented;
use crate::context::Context;

/// The arguments of `geom`.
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

/// Runs `geom`.
pub fn run(_args: &Args, _context: &Context) -> Result<()> {
    Err(not_implemented("geom", "workstream 3 (branch ws-geom)"))
}
