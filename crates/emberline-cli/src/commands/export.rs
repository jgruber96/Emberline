//! `emberline-cli export`: SVG, PNG and the job sheet (brief section 4.7).
//!
//! **A stub.** `ember-export` is built in Phase 2 by the integration session, which
//! replaces [`Args`] and [`run`] here with the real thing and replaces
//! `tests/export.rs` with real tests. Until then the command exits with status 3.
//! The stub is listed in PLAN.md.
//!
//! It takes whatever follows its first plain argument as more of the same,
//! `--json`, `--profile` and `--help` included. Until the real command is
//! here, those belong before `export` or directly after it.

use std::ffi::OsString;

use ember_core::error::Result;

use crate::commands::not_implemented;
use crate::context::Context;

/// The arguments of `export`.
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

/// Runs `export`.
pub fn run(_args: &Args, _context: &Context) -> Result<()> {
    Err(not_implemented("export", "Phase 2 (integration)"))
}
