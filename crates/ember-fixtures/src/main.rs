//! The fixture generator: `cargo fixtures` writes `testdata/fixtures`,
//! `cargo fixtures --check` verifies it, `cargo fixtures --list` shows what
//! is in it.

// This is a command-line tool; printing is how it reports.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;

use ember_core::error::Result;
use ember_fixtures::{catalog, store};

/// Generates Emberline's synthetic test images.
///
/// With no options, every fixture is generated and written into
/// testdata/fixtures, along with manifest.json. Run it after changing the
/// generator on purpose, and commit the result.
#[derive(Debug, Parser)]
#[command(name = "ember-fixtures", version)]
struct Cli {
    /// Check that the folder matches the generator, changing nothing. Exits
    /// with status 1 and lists the differences if it does not.
    #[arg(long)]
    check: bool,

    /// List the fixtures and exit.
    #[arg(long, conflicts_with = "check")]
    list: bool,

    /// The folder to write to or check, in place of testdata/fixtures.
    #[arg(long, value_name = "DIR")]
    dir: Option<PathBuf>,
}

fn run(cli: Cli) -> Result<ExitCode> {
    if cli.list {
        for id in catalog::ids() {
            println!("{id:<28} {}", catalog::description(id).unwrap_or_default());
        }
        for file in catalog::encoded_files() {
            println!("{:<28} {}", file.file, file.description);
        }
        return Ok(ExitCode::SUCCESS);
    }

    let dir = cli.dir.unwrap_or_else(store::default_dir);
    if cli.check {
        let differences = store::check(&dir)?;
        if differences.is_empty() {
            println!(
                "{}: up to date ({} fixtures and {} encoded files)",
                dir.display(),
                catalog::ids().len(),
                catalog::encoded_files().len()
            );
            return Ok(ExitCode::SUCCESS);
        }
        eprintln!("{} does not match the generator:", dir.display());
        for difference in &differences {
            eprintln!("  {difference}");
        }
        eprintln!("If the generator was changed on purpose, run `cargo fixtures` and commit.");
        return Ok(ExitCode::FAILURE);
    }

    let written = store::write_all(&dir)?;
    println!("wrote {} files to {}", written.len(), dir.display());
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
