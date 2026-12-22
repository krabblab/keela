//! The runtime that runs Keela programs within their permissions.
//!
//! A program reaches files, commands, hosts, and agents only through this crate, so it is the
//! one place that enforces what the user approved.

mod executable;
mod program;

pub use executable::{ExecutableError, MAX_PROGRAM_BYTES, pack, unpack};
pub use program::{ProgramError, config, run};
