//! What Keela asks a plugin, and what it answers.
//!
//! A plugin is a program that runs once for each question. It reads one line of JSON, writes one, and
//! ends. It proposes files and entries, and only Keela writes them.

use serde::{Deserialize, Serialize};

use crate::describe::Description;
use crate::setup::{Block, Part, Value};

/// The version of all of this. It changes when an older plugin or an older Keela would
/// misunderstand something.
pub const PROTOCOL: u32 = 1;

/// How long a question or an answer can be.
pub const MAX_MESSAGE_BYTES: usize = 16_000_000;

/// Everything that is sent, in both directions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message<T> {
    pub protocol: u32,
    #[serde(flatten)]
    pub content: T,
}

/// The part of a message that every version has.
#[derive(Debug, Deserialize)]
pub struct Envelope {
    pub protocol: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asked {
    pub ask: Question,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Question {
    /// What do you have?
    Describe,
    /// What do these files say as blocks?
    Export { scope: Scope, files: Vec<Existing> },
    /// Which files and entries make this setup?
    Write { scope: Scope, blocks: Vec<Block> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answered {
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

/// A file that is there already.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Existing {
    pub path: String,
    pub text: String,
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
    /// A whole file, which belongs to the setup alone.
    File {
        path: String,
        text: Vec<Part>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        is_executable: bool,
    },

    /// One entry in a file that other things share. Everything else in the file stays as it is.
    Entry {
        path: String,
        format: Format,
        /// The names that lead to it, from the outside in.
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
            Self::File { path, .. } | Self::Entry { path, .. } => path,
        }
    }
}

impl<T> Message<T> {
    pub fn new(content: T) -> Self {
        Self { protocol: PROTOCOL, content }
    }
}
