//! The protocol between Keela and its target plugins.
//!
//! It names no agent or vendor: each one is described by its own plugin.

mod describe;
mod setup;
mod verify;

pub use describe::{Description, Feature, OptionField, OptionType};
pub use setup::{Block, Field, Part, Place, Value};
pub use verify::{Finding, Omission, PERMISSIONS, Verified, targets_of, verify};
