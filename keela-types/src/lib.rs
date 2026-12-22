//! Type checking for Keela programs and declarations.
//!
//! Reads the tree from `keela-syntax` and reports every mistake before anything runs. It has
//! no access to files, network, or models, so checking a stranger's setup is always safe.
