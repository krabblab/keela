//! What Keela asks a plugin, and what it answers.
//!
//! A plugin is a program that runs once for each question. It reads one line of JSON, writes one, and
//! ends. It proposes files and entries, and only Keela writes them.

use serde::{Deserialize, Serialize};

use crate::describe::Description;
use crate::refusal::Refusal;
use crate::setup::{Block, Value};
use crate::takes::{Ran, Took};

/// The version of all of this. It changes when an older plugin or an older Keela would
/// misunderstand something.
pub const PROTOCOL: u32 = 3;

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
    /// Which files and entries make this setup, and what is left to a person?
    Write { scope: Scope, blocks: Vec<Block> },
    /// What does it mean that a step of `takes` ended like this?
    Took(Ran),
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
    Description(Box<Description>),
    Export(Export),
    Write(Proposal),
    Took(Took),
    /// The parts of the setup that it cannot write, instead of [`Answer::Write`].
    Refused(Vec<Refusal>),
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

/// A file, a folder, or files with names of one kind, which belong to a target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Location {
    pub scope: Scope,
    /// Begins in the folder of its scope. A folder ends with `/`. In a folder, one `*` in the name of a file
    /// stands for any letters, as in `.desk/*.desk.toml`.
    pub path: String,
}

impl Location {
    /// Whether a path is this place, or in it.
    pub fn holds(&self, path: &str) -> bool {
        if let Some(pattern) = self.pattern() {
            return path
                .rsplit_once('/')
                .is_some_and(|(folder, name)| folder == pattern.folder && pattern.fits(name));
        }

        if self.path.ends_with('/') { path.starts_with(&self.path) } else { path == self.path }
    }

    /// The names that it stands for, when it is no single file or folder.
    pub fn pattern(&self) -> Option<Pattern<'_>> {
        let (folder, name) = self.path.rsplit_once('/')?;
        let (before, after) = name.split_once('*')?;

        Some(Pattern { folder, before, after })
    }
}

/// Files in one folder whose names begin and end in the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pattern<'p> {
    pub folder: &'p str,
    before: &'p str,
    after: &'p str,
}

impl Pattern<'_> {
    /// Whether the name of a file is one of them. Something has to stand in the place of the `*`.
    pub fn fits(&self, name: &str) -> bool {
        name.strip_prefix(self.before)
            .and_then(|rest| rest.strip_suffix(self.after))
            .is_some_and(|rest| !rest.is_empty())
    }

    /// The path of one of them.
    pub fn path(&self, name: &str) -> String {
        format!("{}/{}{name}{}", self.folder, self.before, self.after)
    }
}

/// A file that an agent reads instead of one that a setup writes. The plugin never sees what is there, so
/// Keela looks whether it is, and reads nothing of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hiding {
    pub scope: Scope,
    /// The file that hides the other one. It begins in the folder of its scope.
    pub path: String,
    /// The file that the agent does not read then. A setup writes at least one of the two.
    pub hides: String,
    /// How that happens, for people.
    pub why: String,
}

/// A file that an agent locks while it reads and writes another one. Keela holds it for its own change, so that
/// neither loses what the other wrote just then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    pub scope: Scope,
    /// The file that a setup writes.
    pub path: String,
    /// The file that the agent locks. Both begin in the folder of their scope.
    pub lock: String,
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

/// What a plugin proposes for a setup.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub outputs: Vec<Output>,
    /// What is left to a person once the outputs are there, in this order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<Command>,
}

/// For a plugin that leaves nothing to a person.
impl From<Vec<Output>> for Proposal {
    fn from(outputs: Vec<Output>) -> Self {
        Self { outputs, commands: Vec::new() }
    }
}

/// A command that only a person runs. Keela shows it, and never runs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    /// The program and what follows it, word by word, so that no shell has to split it.
    pub words: Vec<String>,
    /// What it does, for people.
    pub why: String,
    /// When it is needed, for people, such as `After the import`.
    pub when: String,
    /// What takes it back once a setup has the file no more that it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<Undo>,
}

/// What takes a command back. Keela remembers it, because the setup and the plugin can be gone by then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Undo {
    /// The path of the file that it is about, which the same answer writes as a whole.
    pub of: String,
    pub words: Vec<String>,
    /// What is still there, and what this does about it.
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
    Yaml,
    /// Lines such as `NAME=value`, as in a `.env`. A key is one name, and each value is a text or a number.
    Env,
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
