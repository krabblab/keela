//! Functions that are always there for what is outside of a program, such as `files.read(...)`.
//!
//! They are grouped under a word that is no keyword: a program that uses `files` for something of
//! its own keeps that meaning.

use crate::types::{Signature, Type};

/// A word with functions behind it.
struct Group {
    name: &'static str,
    functions: &'static [Function],
}

struct Function {
    /// How it is called, as in `files.read`.
    whole: &'static str,
    name: &'static str,
    takes: &'static [Type],
    /// What the result holds when it worked.
    gives: Gives,
}

#[derive(Clone, Copy)]
enum Gives {
    Nothing,
    Text,
    Texts,
}

const GROUPS: [Group; 1] = [Group {
    name: "files",
    functions: &[
        Function {
            whole: "files.read",
            name: "read",
            takes: &[Type::Text],
            gives: Gives::Text,
        },
        Function {
            whole: "files.write",
            name: "write",
            takes: &[Type::Text, Type::Text],
            gives: Gives::Nothing,
        },
        Function {
            whole: "files.list",
            name: "list",
            takes: &[Type::Text],
            gives: Gives::Texts,
        },
        Function {
            whole: "files.remove",
            name: "remove",
            takes: &[Type::Text],
            gives: Gives::Nothing,
        },
    ],
}];

/// The names of the functions behind a word, or nothing when it is an ordinary one.
pub(crate) fn functions_of(group: &str) -> Option<impl ExactSizeIterator<Item = &'static str> + Clone> {
    let group = GROUPS.iter().find(|known| known.name == group)?;

    Some(group.functions.iter().map(|function| function.name))
}

/// How a function is called in the source, and what it takes and gives.
pub fn library(group: &str, name: &str) -> Option<(&'static str, Signature)> {
    let group = GROUPS.iter().find(|known| known.name == group)?;
    let function = group.functions.iter().find(|function| function.name == name)?;

    let inside = match function.gives {
        Gives::Nothing => Type::Nothing,
        Gives::Text => Type::Text,
        Gives::Texts => Type::list(Type::Text),
    };

    let signature = Signature {
        parameters: function.takes.to_vec(),
        needed: function.takes.len(),
        returns: Type::result(inside),
    };

    Some((function.whole, signature))
}
