//! Exit statuses.

use ember_core::error::{Error, ErrorKind};

/// The command did what was asked.
pub const SUCCESS: u8 = 0;
/// The command failed: a file could not be read or was not what was
/// expected, or something went wrong inside.
pub const FAILURE: u8 = 1;
/// The input was invalid: an argument or a value in a file that is out of
/// range or inconsistent. Also what the argument parser uses for a command
/// line it cannot understand.
pub const INVALID_INPUT: u8 = 2;
/// The command exists but is not implemented yet.
pub const NOT_IMPLEMENTED: u8 = 3;

/// The exit statuses, as shown at the end of `--help`.
pub const HELP: &str = "\
Exit status:
  0  success
  1  failure (a file could not be read, or was not what was expected)
  2  invalid input (a bad argument, or a value that is out of range)
  3  the command is not implemented yet";

/// The exit status for a failed command.
pub fn code_for(error: &Error) -> u8 {
    match error.kind() {
        ErrorKind::Invalid => INVALID_INPUT,
        ErrorKind::Unsupported => NOT_IMPLEMENTED,
        ErrorKind::Io | ErrorKind::Format | ErrorKind::Other => FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_error_has_a_status() {
        assert_eq!(
            code_for(&Error::invalid("size", "width", "must be positive")),
            2
        );
        assert_eq!(code_for(&Error::unsupported("trace")), 3);
        assert_eq!(code_for(&Error::format("job", "not JSON")), 1);
        assert_eq!(code_for(&Error::other("decoding", "bad data")), 1);
        let missing = std::io::Error::new(std::io::ErrorKind::NotFound, "no such file");
        assert_eq!(code_for(&Error::io("job.json", missing)), 1);
    }

    #[test]
    fn the_help_text_lists_every_status() {
        for status in [SUCCESS, FAILURE, INVALID_INPUT, NOT_IMPLEMENTED] {
            assert!(
                HELP.contains(&format!("\n  {status}  ")),
                "status {status} is not explained"
            );
        }
    }
}
