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
            Err(_) => eprintln!("error: {}", context::plain(&error.to_string())),
        }
    } else {
        eprintln!("error: {}", context::plain(&error.to_string()));
    }
    // A command that failed part of the way may have left files behind.
    let written = io::written_so_far();
    if !written.is_empty() {
        eprintln!(
            "note: written before the failure: {}",
            context::plain(&written.join(", "))
        );
    }
}

/// Whether the command line asks for JSON, read from the arguments as they
/// were typed: it is needed when they could not be parsed.
fn asks_for_json() -> bool {
    std::env::args_os()
        .skip(1)
        .take_while(|argument| argument != "--")
        .any(|argument| argument == "--json")
}

fn main() -> ExitCode {
    let matches = match cli::command().try_get_matches() {
        Ok(matches) => matches,
        // A command line that could not be understood, under --json: the
        // error is JSON like any other. Help and the version are not
        // errors, and without --json the parser's own message is the best
        // there is.
        Err(error) if error.use_stderr() && asks_for_json() => {
            let message = error.to_string();
            let message = message.strip_prefix("error: ").unwrap_or(&message).trim();
            report(&Error::invalid("command line", "arguments", message), true);
            return ExitCode::from(exit::INVALID_INPUT);
        }
        Err(error) => error.exit(),
    };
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
