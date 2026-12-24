//! What Keela asks a plugin, and what it answers.
//!
//! A plugin is a program that runs once for each question. It reads one line of JSON, writes one, and
//! ends. It proposes files and entries, and only Keela writes them.

use serde::{Deserialize, Serialize};

use crate::describe::Description;
use crate::setup::{Block, Value};

/// The version of all of this. It changes when an older plugin or an older Keela would
/// misunderstand something.
pub const PROTOCOL: u32 = 1;

/// How long a question or an answer can be.
pub const MAX_MESSAGE_BYTES: usize = 16_000_000;

/// The part of a message that every version has.
#[derive(Debug, Deserialize)]
pub struct Envelope {
    pub protocol: u32,
}

/// The one answer that every version gives in the same way, so that both sides can always say why they
/// do not understand each other.
#[derive(Debug, Deserialize)]
pub struct Versions {
    pub answer: Speaks,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Speaks {
    pub speaks: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asked {
    pub protocol: u32,
    pub ask: Question,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Question {
    /// What do you have?
    Describe,
    /// What do these files say as blocks?
    Export { scope: Scope, files: Vec<Existing> },
    /// Which files and entries make this setup?
    Write { scope: Scope, blocks: Vec<Block> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answered {
    pub protocol: u32,
    pub answer: Answer,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Description(Description),
    Export(Export),
    Write(Vec<Output>),
    /// Why there is no other answer, for people.
    Failed(String),
    /// The versions that the plugin speaks, when the question came in another one.
    Speaks(Vec<u32>),
}

/// Where a setup goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// The folder of one project.
    Project,
    /// The folder of a person, for all of their projects.
    Home,
}

/// A file or a folder that belongs to a target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Location {
    pub scope: Scope,
    /// Begins in the folder of its scope. A folder ends with `/`.
    pub path: String,
}

/// A file that is there already. One that is no text or too large is not sent, and Keela lists it as
/// left out itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Existing {
    pub path: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_executable: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Export {
    pub blocks: Vec<Block>,
    /// What no block can say, so that nobody takes a part for the whole.
    #[serde(default)]
    pub left: Vec<Left>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Left {
    /// The path of the file, with the place in it when there is one.
    pub what: String,
    pub why: String,
}

/// Something that a setup needs. An unknown kind or field is an error, because leaving it out would
/// change what somebody agreed to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Output {
    /// A whole file, which belongs to the setup alone. It holds no secret, because only Keela knows how
    /// to quote one, and a text has many ways.
    File {
        path: String,
        text: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        is_executable: bool,
    },

    /// A part of a Markdown file that other things share. Keela marks where it begins and ends.
    Section { path: String, text: String },

    /// One entry in a file that other things share. Everything else in the file stays as it is.
    Entry {
        path: String,
        format: Format,
        /// The names that lead to it, from the outside in.
        key: Vec<String>,
        value: Value,
    },

    /// One item of a list that other things share, such as the hooks of a person.
    Item {
        path: String,
        format: Format,
        /// The names that lead to the list.
        key: Vec<String>,
        value: Value,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Json,
    Toml,
}

impl Output {
    pub fn path(&self) -> &str {
        match self {
            Self::File { path, .. }
            | Self::Section { path, .. }
            | Self::Entry { path, .. }
            | Self::Item { path, .. } => path,
        }
    }
}

impl Asked {
    pub fn new(ask: Question) -> Self {
        Self { protocol: PROTOCOL, ask }
    }
}

impl Answered {
    pub fn new(answer: Answer) -> Self {
        Self { protocol: PROTOCOL, answer }
    }
}
