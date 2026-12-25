//! Functions that are always there for what is outside of a program, such as `files.read(...)`.
//!
//! They are grouped under a word that is no keyword: a program that uses `files` for something of
//! its own keeps that meaning.

use crate::types::{Answer, Signature, Type};
use crate::units::Measure;

/// How a function is called, how many values it needs, what it takes, and what its result holds
/// when it worked.
type Function = (&'static str, usize, fn() -> Vec<Type>, fn() -> Type);

const FUNCTIONS: [Function; 9] = [
    ("files.read", 1, || vec![Type::Text], || Type::Text),
    ("files.write", 2, || vec![Type::Text, Type::Text], || Type::Nothing),
    ("files.list", 1, || vec![Type::Text], || Type::list(Type::Text)),
    ("files.remove", 1, || vec![Type::Text], || Type::Nothing),
    ("commands.run", 1, command, || Type::Text),
    ("commands.attempt", 1, command, || Type::Answer(Answer::Finished)),
    ("http.get", 1, || vec![Type::Text, headers(), limit()], || Type::Text),
    ("http.post", 2, || vec![Type::Text, Type::Text, headers(), limit()], || Type::Text),
    (
        "http.send",
        2,
        || vec![Type::Text, Type::Text, Type::Text, headers(), limit()],
        || Type::Answer(Answer::Reply),
    ),
];

/// The command, what is given to it, and how long it may take.
fn command() -> Vec<Type> {
    vec![Type::Text, Type::list(Type::Text), limit()]
}

fn headers() -> Type {
    Type::map(Type::Text)
}

/// How long something outside may take.
fn limit() -> Type {
    Type::Amount(Measure::Duration)
}

/// The names of the functions behind a word, or nothing when it is an ordinary one.
pub(crate) fn functions_of(group: &str) -> Option<Vec<&'static str>> {
    let split = FUNCTIONS.iter().filter_map(|(whole, ..)| whole.split_once('.'));
    let names: Vec<_> = split.filter(|(word, _)| *word == group).map(|(_, name)| name).collect();

    (!names.is_empty()).then_some(names)
}

/// Whether a name means something in every file already, so that a declaration with it would hide that.
pub fn is_taken(name: &str) -> bool {
    name == "print"
        || crate::check::items::MAKERS.contains(&name)
        || crate::setups::WORDS.iter().any(|(_, word, _)| *word == name)
        || functions_of(name).is_some()
}

/// How a function is called in the source, and what it takes and gives.
pub fn function_of(group: &str, name: &str) -> Option<(&'static str, Signature)> {
    let (whole, needed, takes, gives) =
        FUNCTIONS.iter().find(|(whole, ..)| whole.split_once('.') == Some((group, name)))?;

    let signature =
        Signature { parameters: takes(), needed: *needed, returns: Type::result(gives()) };

    Some((whole, signature))
}
