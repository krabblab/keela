//! What the files of a target and the blocks of a setup have in common: values.
//!
//! Plugins read them from whatever their target writes, and make blocks of them.

use crate::names::is_hidden;
use crate::setup::{Block, Field, Place, Value};

/// How long a reason can be.
const LONGEST_REASON: usize = 180;

/// A JSON value as one of the protocol. One with a `null` in it has no counterpart.
pub fn from_json(json: &serde_json::Value) -> Option<Value> {
    use serde_json::Value as Json;

    Some(match json {
        Json::Null => return None,
        Json::Bool(yes) => Value::Bool(*yes),
        Json::String(text) => Value::Text(text.clone()),

        Json::Number(number) => match number.as_i64() {
            Some(number) => Value::Int(number),
            None => Value::Decimal(number.to_string()),
        },

        Json::Array(items) => Value::List(items.iter().map(from_json).collect::<Option<_>>()?),

        Json::Object(entries) => {
            let entry = |(name, value): (&String, _)| Some((name.clone(), from_json(value)?));

            Value::Map(entries.iter().map(entry).collect::<Option<_>>()?)
        }
    })
}

/// The names in a map with their values. Anything else has none.
pub fn entries(value: &Value) -> &[(String, Value)] {
    match value {
        Value::Map(entries) => entries,
        _ => &[],
    }
}

/// The value behind a name in a map.
pub fn get<'v>(value: &'v Value, name: &str) -> Option<&'v Value> {
    entries(value).iter().find(|(key, _)| key == name).map(|(_, value)| value)
}

/// The texts of a list, when it has nothing else.
pub fn texts(value: &Value) -> Option<Vec<String>> {
    match value {
        Value::List(items) => items.iter().map(|item| item.as_text().map(str::to_owned)).collect(),
        _ => None,
    }
}

pub fn text(text: impl Into<String>) -> Value {
    Value::Text(text.into())
}

pub fn list(items: impl IntoIterator<Item = String>) -> Value {
    Value::List(items.into_iter().map(Value::Text).collect())
}

pub fn field(name: &str, value: Value) -> Field {
    Field { name: name.to_owned(), value, is_optional: false, place: Place::default() }
}

pub fn block(kind: &str, name: &str, fields: Vec<Field>) -> Block {
    Block { kind: kind.to_owned(), name: name.to_owned(), fields, place: Place::default() }
}

/// A block inside of another one, which has no name. It is only there when it says something.
pub fn part(kind: &str, fields: Vec<Field>) -> Option<Field> {
    (!fields.is_empty()).then(|| field(kind, Value::Block(block(kind, "", fields))))
}

/// The value of a field in the part of a block that is only for one target.
pub fn option<'b>(block: &'b Block, target: &str, name: &str) -> Option<&'b Value> {
    let own = block.field(target)?.value.as_block()?;

    own.field(name).map(|field| &field.value)
}

/// A text from a file so that it stands in one line, and shows what it is.
pub fn shown(text: &str) -> String {
    text.chars().map(|letter| if is_hidden(letter) { '\u{fffd}' } else { letter }).collect()
}

/// Why something is left out, in one line that is not too long.
pub fn reason(why: &str) -> String {
    let why = shown(why);

    if why.chars().nth(LONGEST_REASON).is_none() {
        return why;
    }

    format!("{}...", why.chars().take(LONGEST_REASON).collect::<String>())
}
