//! The shape of the command line: the options every subcommand shares, and
//! the list of subcommands.

use std::path::PathBuf;

use clap::{CommandFactory, Parser, Subcommand};

use crate::{commands, exit};

/// Options shared by every subcommand, and the subcommand itself.
#[derive(Debug, Parser)]
#[command(name = "emberline-cli", version, propagate_version = true)]
pub struct Cli {
    /// Machine profile to use, as a JSON document. The built-in xTool S1
    /// profile is used if this is not given; `profile show --json` prints it
    /// in the form this option reads.
    #[arg(long, global = true, value_name = "FILE")]
    pub profile: Option<PathBuf>,

    /// Print the result as JSON instead of text, and errors as JSON too.
    #[arg(long, global = true)]
    pub json: bool,

    /// What to do.
    #[command(subcommand)]
    pub command: Command,
}

/// The subcommands: one per engine crate, and three for the shared types.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Read a picture file (PNG, JPEG or HEIC) and say what it is
    Import(commands::import::Args),
    /// Raster to clean vector: outline, centreline and multi-tone tracing
    Trace(commands::trace::Args),
    /// Photo to laser dots: tone, machine-grid resample, dither or grayscale
    Photo(commands::photo::Args),
    /// Object geometry: flat, cylinder and tapered tumbler; fit checks
    Geom(commands::geom::Args),
    /// Names and text as outlines: straight, arced and batches of names
    Text(commands::text::Args),
    /// Burn preview, calibration cards and the logbook
    Sim(commands::sim::Args),
    /// Check a file made for xTool Studio, or write calibration files
    Export(commands::export::Args),
    /// Show or check a machine profile
    Profile(commands::profile::Args),
    /// List the built-in materials, or check a name against the do-not-laser list
    Materials(commands::materials::Args),
    /// Write an example job, or check a job file
    Job(commands::job::Args),
}

/// The command-line definition, with the product name filled in from the one
/// place it is written.
pub fn command() -> clap::Command {
    let name = ember_core::APP_NAME;
    Cli::command()
        // Without this, usage lines show the file name the program was
        // started as, which on Windows ends in `.exe`.
        .bin_name("emberline-cli")
        .about(format!(
            "{name} from the command line: every engine feature, with no window"
        ))
        .long_about(format!(
            "{name} prepares artwork for a laser: it turns a photo, a drawing, a logo or a name \
             into a file that engraves well the first time. This is the whole engine from the \
             command line, with no window and no laser attached.\n\n\
             Results are written to standard output; messages and errors go to standard error."
        ))
        .after_help(exit::HELP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_definition_is_consistent() {
        command().debug_assert();
    }

    #[test]
    fn the_product_name_comes_from_the_core() {
        let about = command()
            .get_about()
            .map(ToString::to_string)
            .unwrap_or_default();
        assert!(about.starts_with(ember_core::APP_NAME), "{about}");
    }

    #[test]
    fn every_engine_crate_has_a_subcommand() {
        let command = command();
        let names: Vec<&str> = command
            .get_subcommands()
            .map(clap::Command::get_name)
            .collect();
        for expected in ["import", "trace", "photo", "geom", "text", "sim", "export"] {
            assert!(
                names.contains(&expected),
                "no `{expected}` subcommand in {names:?}"
            );
        }
    }
}
