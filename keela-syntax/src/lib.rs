//! Source files, tokens, and the syntax tree of Keela.
//!
//! This crate turns text into a tree and knows nothing about types, targets, or running code.

mod source;

pub use source::{MAX_SOURCE_BYTES, Position, Source, SourceError};
