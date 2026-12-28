//! What a file declares, once everything in it is worked out.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// An agent, a setup, a skill, a hook, or an MCP server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Block {
    /// `agent`, or what else stands before the name. Inside of another block, it is the name of a
    /// target or a kind of permission, and there is no name.
    pub kind: String,

    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,

    /// Only those that the source gives a value.
    pub fields: Vec<Field>,

    #[serde(skip)]
    pub place: Place,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub name: String,
    pub value: Value,

    /// Whether a target that has nothing like it may leave it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_optional: bool,

    #[serde(skip)]
    pub place: Place,
}

/// A place in the source, by its number among those that the compiler keeps. It never leaves Keela.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Place(pub u32);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Value {
    Bool(bool),
    Int(i64),
    /// In digits, because no other form keeps all of them.
    Decimal(String),
    /// In seconds.
    Duration(String),
    Tokens(String),
    Usd(String),
    Eur(String),
    Gbp(String),
    Text(String),
    /// A text with secrets in it, which only the machine that applies it fills in.
    Secret(Vec<Part>),
    List(Vec<Self>),
    /// In the order of its keys.
    Map(Vec<(String, Self)>),
    Block(Block),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Text(String),
    /// The name of a secret.
    Secret(String),
}

impl Block {
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// The blocks of a kind that a field lists.
    pub fn listed(&self, field: &str) -> impl Iterator<Item = &Self> {
        let items = match self.field(field).map(|field| &field.value) {
            Some(Value::List(items)) => items.as_slice(),
            _ => &[],
        };

        items.iter().filter_map(|item| match item {
            Value::Block(block) => Some(block),
            _ => None,
        })
    }

    /// The words in a field that takes a list of them, such as `tools`.
    pub fn words(&self, field: &str) -> impl Iterator<Item = &str> {
        let items = match self.field(field).map(|field| &field.value) {
            Some(Value::List(items)) => items.as_slice(),
            _ => &[],
        };

        items.iter().filter_map(Value::as_text)
    }

    /// The names of all secrets in it.
    pub fn secrets(&self) -> BTreeSet<String> {
        self.fields.iter().flat_map(|field| field.value.secrets()).collect()
    }

    /// Whether two blocks say the same, wherever they stand.
    pub fn is_same(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.name == other.name
            && self.fields.len() == other.fields.len()
            && self.fields.iter().all(|field| {
                other.field(&field.name).is_some_and(|other| {
                    field.is_optional == other.is_optional && field.value.is_same(&other.value)
                })
            })
    }
}

impl Value {
    pub fn as_block(&self) -> Option<&Block> {
        match self {
            Self::Block(block) => Some(block),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The names of all secrets in it.
    pub fn secrets(&self) -> BTreeSet<String> {
        match self {
            Self::Secret(parts) => parts
                .iter()
                .filter_map(|part| match part {
                    Part::Secret(name) => Some(name.clone()),
                    Part::Text(_) => None,
                })
                .collect(),

            Self::List(items) => items.iter().flat_map(Self::secrets).collect(),
            Self::Map(entries) => entries.iter().flat_map(|(_, value)| value.secrets()).collect(),
            Self::Block(block) => block.secrets(),
            _ => BTreeSet::new(),
        }
    }

    /// Whether a text in it has something that no line can hold.
    pub(crate) fn has_control(&self) -> bool {
        let is_broken = |text: &String| text.contains(char::is_control);

        match self {
            Self::Text(text) => is_broken(text),

            Self::Secret(parts) => {
                parts.iter().any(|part| matches!(part, Part::Text(text) if is_broken(text)))
            }

            _ => false,
        }
    }

    fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Block(a), Self::Block(b)) => a.is_same(b),

            (Self::List(a), Self::List(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.is_same(b))
            }

            (Self::Map(a), Self::Map(b)) => {
                a.len() == b.len()
                    && a.iter().zip(b).all(|((key, a), (other, b))| key == other && a.is_same(b))
            }

            _ => self == other,
        }
    }
}
