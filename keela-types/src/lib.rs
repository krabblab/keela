//! Projects, their files, and type checking.
//!
//! Reads the trees from `keela-syntax` and reports every mistake before anything runs. Checking
//! opens the source files of a project and nothing else, so checking a stranger's setup is safe.

mod check;
mod checked;
mod graph;
mod library;
mod project;
mod repositories;
mod setups;
mod types;
mod units;

pub use check::blocks::optional;
pub use check::{Meaning, Permissions, check, checked, names_in};
pub use checked::Checked;
pub use library::{function_of, is_taken};

pub use project::{
    Files, Folder, MAX_FILES, MAX_PROJECT_BYTES, Problem, Project, ProjectError, ReadError,
    Unfetched, is_file_name, main_name, read_file,
};

pub use keela_target::PERMISSIONS;

pub use repositories::{
    MAX_REPOSITORIES, Repository, is_revision, is_usable, repositories, wrong_address, wrong_folder,
};

pub use setups::{BlockField, WORDS, fields_of, permission_fields};
pub use types::{Answer, Id, Kind, Signature, Type, Words};
pub use units::{Measure, UNITS, Unit, calculated};
