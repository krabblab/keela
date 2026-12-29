//! The runtime that runs Keela programs within their permissions.
//!
//! A program reaches files, commands, and hosts only through this crate, so it is the
//! one place that enforces what the user approved.

mod amounts;
mod apply;
mod archives;
mod beside;
mod cache;
mod calls;
mod collections;
mod commands;
mod conformance;
mod decimal;
mod downloads;
mod drift;
mod elsewhere;
mod env;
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
mod installs;
mod json;
mod layout;
mod login;
mod machine;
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
pub mod shells;
mod state;
mod stop;
mod system;
mod taking;
mod targets;
mod texts;
mod toml;
mod tree;
mod trial;
mod trust;
mod value;
mod vaults;
mod yaml;

pub use amounts::Measure;
pub use archives::{ArchiveError, open_into};
pub use beside::beside;
pub use cache::Cache;
pub use conformance::{Requirement, examine};
pub use downloads::{DownloadError, Downloads, build_for};
pub use drift::{Diff, DiffLine, Drift, count_blanks};
pub use elsewhere::{Folders, real_path, usual_path};
pub use executable::{ExecutableError, MAX_PROGRAM_BYTES, pack, unpack};
pub use existing::{Gathered, gather, gather_with};
pub use exposed::{Exposed, Exposure};
pub use fixtures::Fixtures;
pub use folders::home;
pub use generated::{Generated, GeneratedError, RECORD};
pub use git::{Commit, GitError, Take};
pub use image::{BlockNote, FieldNote, Image, Literal, Mark, Named, Shape};
pub use imports::{Changing, Fetched, Fetching, Imports, ImportsError, Kept, Place};

pub use installs::{
    Found, InstalledProgram, Installing, Installs, Planned, Ready, Returning, WentOn,
};

pub use keela_target::is_hidden;
pub use machine::{Absent, Strayed, absent, strayed};

pub use ownership::{
    Able, Beside, Known, Locks, Made, Owned, Ownership, OwnershipError, Part, STATE, Undone,
    Unended,
};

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
pub use requests::{Answer, Reach, Web};
pub use shared::print_text;
pub use stop::{Stop, Why, printable};
pub use system::{RUNTIME_MARK, SYSTEMS, System, runtime_of};
pub use taking::{Copied, Taken, TakenNote, Taker, is_still, notes_of, whole_folder};

pub use targets::{
    Candidate, Installed, Targets, TargetsError, checksum, is_checksum, read_up_to, write_whole,
};

pub use vaults::{Values, Vaults};
