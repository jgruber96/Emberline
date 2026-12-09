//! What every subcommand is given: the machine profile in use and how to
//! print. Reading and writing files is [`crate::io`].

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
            Some(path) => {
                // Through the shared reader first: the file is then one of
                // this run's inputs, which no writer will replace, and a
                // folder or a file that is not text is refused plainly.
                crate::io::read_text(path)?;
                MachineProfile::read(path)?
            }
            None => MachineProfile::default(),
        };
        Ok(Self {
            profile,
            json: cli.json,
        })
    }

    /// Tells the person something they should know that is not the result
    /// and not an error: a line on standard error beginning `note:`. It is
    /// said whether or not `--json` was given, since standard output is
    /// then left for the result alone.
    pub fn note(&self, message: &str) {
        eprintln!("note: {}", plain(message));
    }
}

/// `text` with every control character but the line break replaced, so
/// that a name taken from a file (a material, a layer) cannot send the
/// terminal an escape sequence. JSON output needs none of this: it escapes
/// them itself.
pub fn plain(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_control() && character != '\n' {
                '\u{fffd}'
            } else {
                character
            }
        })
        .collect()
}

/// Prints text for a person to standard output, through [`plain`]. Every
/// subcommand prints its text result with this.
pub fn print_text(text: &str) {
    print!("{}", plain(text));
}

/// Prints `value` to standard output as indented JSON.
pub fn print_json<T: Serialize>(value: &T) -> Result<()> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|error| Error::other("writing the result as JSON", error))?;
    println!("{text}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_characters_from_a_file_do_not_reach_the_terminal() {
        assert_eq!(
            plain("vinyl\u{1b}[1m\u{7}\r\tx"),
            "vinyl\u{fffd}[1m\u{fffd}\u{fffd}\u{fffd}x"
        );
        assert_eq!(plain("two\nlines, é and 日本"), "two\nlines, é and 日本");
    }
}
