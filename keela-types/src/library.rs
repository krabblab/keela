//! Functions that are always there for what is outside of a program, such as `files.read(...)`.
//!
//! They are grouped under a word that is no keyword: a program that uses `files` for something of
//! its own keeps that meaning.

use crate::types::{Signature, Type};

/// How a function is called, what it takes, and what its result holds when it worked.
type Function = (&'static str, &'static [Type], fn() -> Type);

const FUNCTIONS: [Function; 4] = [
    ("files.read", &[Type::Text], || Type::Text),
    ("files.write", &[Type::Text, Type::Text], || Type::Nothing),
    ("files.list", &[Type::Text], || Type::list(Type::Text)),
    ("files.remove", &[Type::Text], || Type::Nothing),
];

/// The names of the functions behind a word, or nothing when it is an ordinary one.
pub(crate) fn functions_of(group: &str) -> Option<Vec<&'static str>> {
    let split = FUNCTIONS.iter().filter_map(|(whole, ..)| whole.split_once('.'));
    let names: Vec<_> = split.filter(|(word, _)| *word == group).map(|(_, name)| name).collect();

    (!names.is_empty()).then_some(names)
}

/// How a function is called in the source, and what it takes and gives.
pub fn function_of(group: &str, name: &str) -> Option<(&'static str, Signature)> {
    let (whole, takes, gives) =
        FUNCTIONS.iter().find(|(whole, ..)| whole.split_once('.') == Some((group, name)))?;

    let signature = Signature {
        parameters: takes.to_vec(),
        needed: takes.len(),
        returns: Type::result(gives()),
    };

    Some((whole, signature))
}
