//! Projects, their files, and type checking.
//!
//! Reads the trees from `keela-syntax` and reports every mistake before anything runs. Checking
//! opens the source files of a project and nothing else, so checking a stranger's setup is safe.

mod check;
mod graph;
mod project;
mod types;

pub use check::check;

pub use project::{
    Files, Folder, MAX_FILES, MAX_PROJECT_BYTES, Problem, Project, ProjectError, ReadError,
    read_file,
};
