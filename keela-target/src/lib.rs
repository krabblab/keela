//! The protocol between Keela and its target plugins.
//!
//! It names no agent or vendor: each one is described by its own plugin.

mod abilities;
mod answers;
mod commands;
mod describe;
mod draft;
pub mod env;
pub mod frontmatter;
mod install;
pub mod json;
mod machine;
mod names;
pub mod options;
mod outputs;
mod protocol;
mod reduce;
mod refusal;
mod repository;
mod sample;
mod secrets;
pub mod section;
mod serve;
mod setup;
pub mod skills;
mod source;
mod takes;
pub mod toml;
pub mod values;
mod variables;
mod verify;
pub mod yaml;

pub use abilities::{Ability, AbilityKind, abilities};
pub use describe::{Description, Feature, Limits, OptionField, OptionType};
pub use draft::Draft;

pub use answers::{DEEPEST, FIELDS, KEYWORDS, PERMISSION_FIELDS, SECTION_MARK};

pub use install::{
    Archive, Build, Install, LATEST, Latest, Needs, ONLY, Packed, Processor, Program, Reading, Sum,
    System, VERSION, compare, is_version, version_in,
};

pub use names::{is_hidden, is_in, is_inside, is_secret_name, is_variable, name_for, record_in};

pub use names::is_name;
pub use outputs::Outputs;

pub use protocol::{
    Answer, Answered, Asked, Command, Envelope, Existing, Export, Format, Hiding, Left, Location,
    Lock, MAX_MESSAGE_BYTES, Output, PROTOCOL, Pattern, Proposal, Question, Scope, Speaks, Undo,
    Versions,
};

pub use machine::{ByHand, MovedBy};
pub use reduce::only_for;
pub use refusal::{Refusal, Refused};
pub use repository::repository_in;
pub use sample::{differences, samples};

pub use secrets::{
    Hidden, Suspect, asked_value, cover, has_private_key, hide, is_suspect, names_secret, suspects,
};

pub use serve::{Target, serve};
pub use setup::{Block, Field, Part, Place, Value};
pub use source::{is_faithful, source};
pub use takes::{Does, Ended, Folder, Ran, Setting, Stands, Step, Takes, Took, Word};

pub use verify::{
    Finding, Omission, PERMISSIONS, Verified, misplaced, targets_of, verify, verify_for,
};
