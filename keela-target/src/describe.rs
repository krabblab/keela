//! What a target says about itself, so that Keela can check a setup before anything changes.

use serde::{Deserialize, Serialize};

use crate::install::{self, Install};
use crate::machine::{ByHand, MovedBy};
use crate::protocol::{Hiding, Location, Lock, Scope};
use crate::setup::{Block, Field, Value};
use crate::takes::Takes;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Description {
    /// What a setup calls it, such as `my_agent`.
    pub name: String,
    /// What people call it.
    pub title: String,
    /// The version of the plugin. The same one writes the same files for the same setup.
    pub version: String,
    pub features: Vec<Feature>,
    #[serde(default)]
    pub options: Vec<OptionField>,
    /// The files and folders that a setup for it can change. Keela writes nothing else for it.
    pub places: Vec<Location>,
    /// What an export needs to see. It has no more than that, because homes hold keys as well.
    #[serde(default)]
    pub reads: Vec<Location>,
    /// The files that hide what a setup writes, as long as they are there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hiding: Vec<Hiding>,
    /// What the agent holds while it changes a file that a setup writes, too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locks: Vec<Lock>,
    /// The programs whose commands it can leave to a person, by their plain names. People see them when they
    /// install it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub programs: Vec<String>,
    /// How a program takes the file of a setup, when it keeps its settings itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub takes: Option<Takes>,
    /// Where its program comes from. Without it, a setup cannot install it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install: Option<Install>,
    /// How a person installs it, when Keela cannot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_hand: Option<ByHand>,
    /// What has its agent look for a folder somewhere else.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moved_by: Vec<MovedBy>,
}

/// A field that the target has something for. It lacks every field that is not listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Feature {
    /// The kind of block, such as `agent`, or a permission in it, such as `agent.allow`.
    pub of: String,
    pub field: String,

    /// Which words it knows there, for a field that takes words. Without a list it knows all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<Vec<String>>,

    /// The only scope that has it. Keela refuses a setup that uses it in the other one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
}

/// A field that only this target has. It stands in a block with the name of the target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OptionField {
    /// The kind of block that can have it, such as `agent`.
    pub of: String,
    pub name: String,
    pub takes: OptionType,
    /// What it does, for people.
    pub note: String,

    /// A text that the target takes, when it refuses others. Keela tries the plugin with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub example: Option<String>,

    /// The only scope that has it. Keela refuses a setup that uses it in the other one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,

    /// Which of its values keep the target from something. Keela names one that another target does not read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<Limits>,
}

/// The values of an option that are limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Limits {
    /// Each one, also an empty list, such as one of the only tools.
    Any,
    /// Each one that is not empty, such as a list of tools that it never gets.
    NotEmpty,
    /// Those that are one of these words, or begin with one of them, such as `deny edit *` with `deny`.
    Words(Vec<String>),
}

impl Limits {
    fn has(&self, value: &Value) -> bool {
        match self {
            Self::Any => true,

            Self::NotEmpty => match value {
                Value::Text(text) => !text.is_empty(),
                Value::List(items) => !items.is_empty(),
                Value::Map(entries) => !entries.is_empty(),
                _ => true,
            },

            Self::Words(words) => {
                let is_one = |text: &str| {
                    let first = text.split(' ').next().unwrap_or_default();

                    words.iter().any(|word| word == first)
                };

                match value {
                    Value::Bool(is_on) => is_one(if *is_on { "true" } else { "false" }),
                    Value::Text(text) => is_one(text),
                    Value::List(items) => items.iter().filter_map(Value::as_text).any(is_one),
                    _ => false,
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionType {
    Bool,
    Int,
    Text,
    /// One of these texts.
    Choice(Vec<String>),
    TextList,
    /// Texts by their keys. They can hold secrets.
    TextMap,
}

impl Description {
    pub(crate) fn feature(&self, of: &str, field: &str) -> Option<&Feature> {
        self.features.iter().find(|feature| feature.of == of && feature.field == field)
    }

    /// The same target with only those options that a setup can use there.
    pub fn in_scope(&self, scope: Scope) -> Self {
        let mut found = self.clone();

        found.features.retain(|feature| feature.scope.is_none_or(|only| only == scope));
        found.options.retain(|option| option.scope.is_none_or(|only| only == scope));
        found
    }

    /// The options of a block that keep this target from something there.
    pub(crate) fn limits_of<'t>(&'t self, block: &'t Block) -> impl Iterator<Item = &'t Field> {
        let own = block.field(&self.name).and_then(|field| field.value.as_block());

        self.options_of(&block.kind).filter_map(move |option| {
            let field = own?.field(&option.name)?;

            option.limits.as_ref()?.has(&field.value).then_some(field)
        })
    }

    /// What its agent locks in one scope.
    pub fn locks_in(&self, scope: Scope) -> Vec<Lock> {
        self.locks.iter().filter(|one| one.scope == scope).cloned().collect()
    }

    /// What it has in the place of one kind of block. The version of its program is one of Keela itself.
    pub fn options_of<'d>(&'d self, of: &'d str) -> impl Iterator<Item = &'d OptionField> {
        let version = self.install.as_ref().map(|_| &*install::OPTION);

        self.options.iter().chain(version).filter(move |option| option.of == of)
    }
}
