//! `emberline-cli sim`: the burn preview, calibration cards and the logbook (brief section 4.5 and 4.6).
//!
//! **A stub.** `ember-sim` is built in Phase 1 by workstream 5 on branch `ws-sim`, which
//! replaces [`Args`] and [`run`] here with the real thing and replaces
//! `tests/sim.rs` with real tests. Until then the command exits with status 3.
//! The stub is listed in PLAN.md.
//!
//! It takes whatever follows its first plain argument as more of the same,
//! `--json`, `--profile` and `--help` included. Until the real command is
//! here, those belong before `sim` or directly after it.

use std::ffi::OsString;

use ember_core::error::Result;

use crate::commands::not_implemented;
use crate::context::Context;

/// The arguments of `sim`.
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

/// Runs `sim`.
pub fn run(_args: &Args, _context: &Context) -> Result<()> {
    Err(not_implemented("sim", "workstream 5 (branch ws-sim)"))
}
