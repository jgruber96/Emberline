//! The subcommands, one file each.
//!
//! Every file exposes an `Args` type for clap and a `run` function. Five
//! engine subcommands are stubs until their crates are built; each stub's
//! header says which workstream replaces it, and PLAN.md lists them all.

pub mod export;
pub mod geom;
pub mod import;
pub mod job;
pub mod materials;
pub mod photo;
pub mod profile;
pub mod sim;
pub mod text;
pub mod trace;

use ember_core::error::Error;

/// The error a subcommand returns while it is still a stub. It exits with
/// status 3, so a script can tell "not built yet" from a real failure.
pub fn not_implemented(command: &str, arrives_with: &str) -> Error {
    Error::unsupported(format!(
        "`{command}` is not implemented yet; it arrives with {arrives_with}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exit;

    #[test]
    fn a_stub_reports_what_it_is_waiting_for_and_exits_3() {
        let error = not_implemented("trace", "workstream 1 (branch ws-trace)");
        assert_eq!(
            error.to_string(),
            "not supported: `trace` is not implemented yet; it arrives with workstream 1 \
             (branch ws-trace)"
        );
        assert_eq!(exit::code_for(&error), exit::NOT_IMPLEMENTED);
    }
}
