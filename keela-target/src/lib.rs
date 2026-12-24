//! The protocol between Keela and its target plugins.
//!
//! It names no agent or vendor: each one is described by its own plugin.

mod abilities;
mod answers;
mod asks;
mod commands;
mod describe;
mod draft;
pub mod frontmatter;
mod grants;
mod names;
pub mod options;
mod outputs;
mod protocol;
mod reduce;
mod repository;
mod sample;
mod secrets;
mod serve;
mod setup;
mod source;
pub mod toml;
pub mod values;
mod verify;

pub use abilities::{Ability, AbilityKind, abilities};
pub use asks::{Argument, Asks, Call, Given, Outcome, Reply, Task, sample_tasks};
pub use describe::{Description, Feature, OptionField, OptionType};
pub use draft::Draft;
pub use grants::{Grant, quoted};

pub use answers::{DEEPEST, FIELDS, KEYWORDS, PERMISSION_FIELDS, SECTION_MARK};
pub use names::{is_hidden, is_inside, is_variable};

pub use names::is_name;
pub use outputs::Outputs;

pub use protocol::{
    Answer, Answered, Asked, Command, Envelope, Existing, Export, Format, Hiding, Left, Location,
    MAX_MESSAGE_BYTES, Output, PROTOCOL, Pattern, Proposal, Question, Scope, Speaks, Versions,
};

pub use reduce::only_for;
pub use repository::repository_in;
pub use sample::{differences, samples};

pub use secrets::{
    Hidden, Suspect, asked_value, cover, has_private_key, hide, is_suspect, names_secret, suspects,
};

pub use serve::{Target, serve};
pub use setup::{Block, Field, Part, Place, Value};
pub use source::{is_faithful, source};
pub use verify::{Finding, Omission, PERMISSIONS, Verified, targets_of, verify, verify_for};
