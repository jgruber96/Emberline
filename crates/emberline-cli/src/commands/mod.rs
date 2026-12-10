//! The subcommands, one file each.
//!
//! Every file exposes an `Args` type for clap and a `run` function. Each
//! engine subcommand reaches the whole of its crate; a command that cannot
//! yet do what it is asked returns `Error::unsupported`, which exits with
//! status 3, and PLAN.md lists it.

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
