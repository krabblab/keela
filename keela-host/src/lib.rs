//! The runtime that runs Keela programs within their permissions.
//!
//! A program reaches files, commands, hosts, and agents only through this crate, so it is the
//! one place that enforces what the user approved.

mod agents;
mod amounts;
mod answers;
mod apply;
mod areas;
mod asking;
mod cache;
mod collections;
mod commands;
mod conformance;
mod decimal;
mod drift;
mod executable;
mod existing;
mod exposed;
mod files;
mod fixtures;
mod folders;
mod generated;
mod git;
mod group;
mod hosts;
mod image;
mod imports;
mod json;
mod keys;
mod layout;
mod memory;
mod numbers;
mod operations;
mod ownership;
mod paths;
mod permissions;
mod pins;
mod plan;
mod plugins;
mod process;
mod program;
mod rendered;
mod requests;
mod rounds;
mod setups;
pub mod shared;
mod state;
mod stop;
mod system;
mod targets;
mod texts;
mod toml;
mod tree;
mod trial;
mod value;

pub use agents::{Agents, Here};
pub use amounts::Measure;
pub use cache::Cache;
pub use conformance::{Requirement, examine};
pub use drift::{Diff, DiffLine, Drift, count_blanks};
pub use executable::{ExecutableError, MAX_PROGRAM_BYTES, pack, unpack};
pub use existing::{Gathered, gather};
pub use exposed::{Exposed, Exposure};
pub use fixtures::Fixtures;
pub use folders::home;
pub use generated::{Generated, GeneratedError, RECORD};
pub use git::{Commit, GitError, Take};
pub use image::{AnswerNote, BlockNote, FieldNote, Image, Literal, Mark, Named, Shape, Slot};
pub use imports::{Changing, Fetched, Fetching, Imports, ImportsError, Kept};
pub use keela_target::is_hidden;
pub use ownership::{Able, Made, Owned, Ownership, OwnershipError, Part, STATE, Unended};
pub use permissions::{Asked, Permissions, real, working_folder};
pub use pins::{LOCK_FILE, Pins, PinsError};

pub use apply::{ApplyError, Recovered, apply, recover};

pub use plan::{
    AbilityChange, Action, Change, Elsewhere, FileChange, Hidden, Left, Note, Plan,
    Request as PlanRequest, Wanted, plan,
};

pub use plugins::{Plugin, PluginError};
pub use program::{MEMORY, Options, ProgramError, Usage, config, execute, run, run_module};
pub use rendered::{Rendered, render};
pub use shared::print_text;
pub use stop::{Stop, Why, printable};
pub use system::{RUNTIME_MARK, SYSTEMS, System, runtime_of};

pub use targets::{
    Candidate, Installed, Targets, TargetsError, checksum, is_checksum, read_up_to, write_whole,
};
