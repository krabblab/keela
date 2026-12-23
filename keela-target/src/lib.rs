//! The protocol between Keela and its target plugins.
//!
//! It names no agent or vendor: each one is described by its own plugin.

mod answers;
mod describe;
mod names;
mod protocol;
mod sample;
mod serve;
mod setup;
mod verify;

pub use describe::{Description, Feature, OptionField, OptionType};

pub use protocol::{
    Answer, Answered, Asked, Envelope, Existing, Export, Format, Left, Location, MAX_MESSAGE_BYTES,
    Message, Output, PROTOCOL, Question, Scope,
};

pub use sample::samples;
pub use serve::{Target, serve};
pub use setup::{Block, Field, Part, Place, Value};
pub use verify::{Finding, Omission, PERMISSIONS, Verified, targets_of, verify};
