//! A compiled program: its native code, and what the code refers to.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::permissions::Permissions;

/// What the code of a program names by its number.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Image {
    /// What the program may do outside of itself. It is a part of the program, so nothing that
    /// starts it can add to it.
    pub permissions: Permissions,

    pub literals: Vec<Literal>,
    pub records: Vec<Named>,
    pub enums: Vec<Named>,

    /// Which fields of a record some values are for, in the order in which they are given.
    pub orders: Vec<Vec<u32>>,

    /// The fields that blocks are made or changed with.
    pub blocks: Vec<BlockNote>,

    /// The types that a program looks for in an `Any`.
    pub shapes: Vec<Shape>,

    /// The types that an agent has to answer with.
    pub answers: Vec<AnswerNote>,

    /// How many constants the program has.
    pub constants: u32,

    /// The names of the source files.
    pub files: Vec<String>,

    /// Where each part of the code comes from, by its place in the WebAssembly.
    pub marks: Vec<Mark>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Literal {
    Nothing,
    None,
    Text(String),
    Decimal(String),
    /// A secret, by its name.
    Secret(String),
}

/// What stands between the braces of a block, in the order in which its values are given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockNote {
    /// The number of its place in the source, for whoever checks the setup.
    pub place: u32,
    pub fields: Vec<FieldNote>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldNote {
    pub name: String,
    pub is_optional: bool,
    pub place: u32,
}

/// A record with its fields, or an enum with its values.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    pub parts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Shape {
    Any,
    Bool,
    Int,
    Decimal,
    Text,
    List(Box<Self>),
    Map(Box<Self>),
    Option(Box<Self>),
    Record(u32),
    Enum(u32),
}

/// The type of an answer. A record in it is only named, and `records` has the fields of each one, also of those deeper
/// inside.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnswerNote {
    pub of: Shape,
    pub records: BTreeMap<u32, Vec<Slot>>,
}

/// What a field takes, and the number of the value that it has when the answer leaves it out.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Slot {
    pub of: Shape,
    pub default: Option<u32>,
}

/// The code from `offset` on belongs to this place in the source, or to none when `line` is 0.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Mark {
    pub offset: u32,
    pub file: u32,
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, thiserror::Error)]
#[error("this is no program of Keela")]
pub struct Unreadable;

impl Image {
    /// Puts the image and its native code into one piece.
    pub fn join(&self, native: &[u8]) -> Vec<u8> {
        let image = serde_json::to_vec(self).expect("an image has only text and numbers");
        let length = (image.len() as u64).to_le_bytes();

        [&length, &image[..], native].concat()
    }

    /// Takes apart what [`join`](Self::join) made.
    pub(crate) fn split(program: &[u8]) -> Result<(Self, &[u8]), Unreadable> {
        let (length, rest) = program.split_first_chunk().ok_or(Unreadable)?;
        let length = usize::try_from(u64::from_le_bytes(*length)).map_err(|_| Unreadable)?;
        let (image, native) = rest.split_at_checked(length).ok_or(Unreadable)?;

        Ok((serde_json::from_slice(image).map_err(|_| Unreadable)?, native))
    }

    /// The mark of some code, by its number, if it belongs to a place in the source.
    pub(crate) fn mark_at(&self, offset: usize) -> Option<usize> {
        let after = self.marks.partition_point(|mark| mark.offset as usize <= offset);
        let index = after.checked_sub(1)?;

        (self.marks[index].line > 0).then_some(index)
    }

    /// A place as people write it, such as `main.keela:3:5`.
    pub(crate) fn place(&self, mark: usize) -> Option<String> {
        let Mark { file, line, column, .. } = self.marks.get(mark)?;
        let file = self.files.get(*file as usize)?;

        Some(format!("{file}:{line}:{column}"))
    }

    pub(crate) fn choice(&self, of: u32, value: u32) -> &str {
        let choices = self.enums.get(of as usize).map_or(&[][..], |choices| &choices.parts);

        choices.get(value as usize).map_or("", String::as_str)
    }
}
