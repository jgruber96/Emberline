//! The Emberline command line.
//!
//! The command line is a product in its own right, not a debugging aid: every
//! engine feature is reachable from it, which is what lets the engine be
//! tested with no window and no laser (brief section 6).
//!
//! # Layout
//!
//! Each subcommand lives in its own file under `commands/`, with its own
//! arguments and its own `run` function, and its tests in its own file under
//! `tests/`. A workstream fills in its subcommand by editing those two files
//! and nothing else here.
//!
//! Files are read and written in one place, [`io`], which every subcommand
//! uses and none goes round.
//!
//! # Conventions
//!
//! - Results go to standard output, messages and errors to standard error.
//! - `--json` makes the result machine-readable, and errors too.
//! - Exit status: 0 success, 1 failure, 2 invalid input, 3 not implemented
//!   yet. See [`exit`].

// This is the command line; printing is how it reports.
#![allow(clippy::print_stdout, clippy::print_stderr)]

mod cli;
mod commands;
mod context;
mod exit;
mod io;

use std::process::ExitCode;

use clap::{CommandFactory, FromArgMatches};

use cli::{Cli, Command};
use context::Context;
use ember_core::error::{Error, Result};

fn run(cli: &Cli) -> Result<()> {
    let context = Context::from_cli(cli)?;
    match &cli.command {
        Command::Import(args) => commands::import::run(args, &context),
        Command::Trace(args) => commands::trace::run(args, &context),
        Command::Photo(args) => commands::photo::run(args, &context),
        Command::Geom(args) => commands::geom::run(args, &context),
        Command::Text(args) => commands::text::run(args, &context),
        Command::Sim(args) => commands::sim::run(args, &context),
        Command::Export(args) => commands::export::run(args, &context),
        Command::Profile(args) => commands::profile::run(args, &context),
        Command::Materials(args) => commands::materials::run(args, &context),
        Command::Job(args) => commands::job::run(args, &context),
    }
}

fn report(error: &Error, json: bool) {
    if json {
        // An error always serializes; fall back to plain text all the same.
        match serde_json::to_string(error) {
            Ok(text) => eprintln!("{text}"),
            Err(_) => eprintln!("error: {error}"),
        }
    } else {
        eprintln!("error: {error}");
    }
}

fn main() -> ExitCode {
    let matches = cli::command().get_matches();
    let cli = match Cli::from_arg_matches(&matches) {
        Ok(cli) => cli,
        // Reached only if the definition and the matches disagree, which is
        // a bug in this program; clap prints the message and exits.
        Err(error) => error.format(&mut Cli::command()).exit(),
    };
    match run(&cli) {
        Ok(()) => ExitCode::from(exit::SUCCESS),
        Err(error) => {
            report(&error, cli.json);
            ExitCode::from(exit::code_for(&error))
        }
    }
}
