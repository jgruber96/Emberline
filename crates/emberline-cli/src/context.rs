//! What every subcommand is given: the machine profile in use and how to
//! print.

use serde::Serialize;

use ember_core::error::{Error, Result};
use ember_core::machine::MachineProfile;

use crate::cli::Cli;

/// The shared options, resolved.
#[derive(Debug)]
pub struct Context {
    /// The machine profile to work with: the file given with `--profile`, or
    /// the built-in default.
    pub profile: MachineProfile,
    /// Whether results are printed as JSON.
    pub json: bool,
}

impl Context {
    /// Resolves the shared options of a parsed command line, loading the
    /// profile file if one was given.
    pub fn from_cli(cli: &Cli) -> Result<Self> {
        let profile = match &cli.profile {
            Some(path) => MachineProfile::read(path)?,
            None => MachineProfile::default(),
        };
        Ok(Self {
            profile,
            json: cli.json,
        })
    }
}

/// Prints `value` to standard output as indented JSON.
pub fn print_json<T: Serialize>(value: &T) -> Result<()> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|error| Error::other("writing the result as JSON", error))?;
    println!("{text}");
    Ok(())
}
