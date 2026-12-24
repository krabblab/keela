//! What JSON files, frontmatter, and blocks have in common: values.

use keela_target::{Block, Field, Part, Place, Value, is_hidden};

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

/// Reads a file of settings. What is wrong with it is told without anything from the file.
pub fn json(text: &str) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    match serde_json::from_str(text) {
        Ok(serde_json::Value::Object(entries)) => Ok(entries),
        Ok(_) => Err("it is no JSON object, so Claude Code cannot read it either".to_owned()),

        Err(error) => Err(format!(
            "it is no JSON, so Claude Code cannot read it either: line {}, column {}",
            error.line(),
            error.column()
        )),
    }
}

pub fn entries(value: &Value) -> &[(String, Value)] {
    match value {
        Value::Map(entries) => entries,
        _ => &[],
    }
}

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

/// The value of a field in the part of a block that is only for this target.
pub fn option<'b>(block: &'b Block, name: &str) -> Option<&'b Value> {
    let own = block.field(crate::describe::NAME)?.value.as_block()?;

    own.field(name).map(|field| &field.value)
}

/// The texts in a list of options, or none.
pub fn option_texts(block: &Block, name: &str) -> Vec<String> {
    option(block, name).and_then(texts).unwrap_or_default()
}

/// A text from a file so that it stands in one line, and shows what it is.
pub fn shown(text: &str) -> String {
    text.chars().map(|letter| if is_hidden(letter) { '\u{fffd}' } else { letter }).collect()
}

pub fn reason(why: &str) -> String {
    let why = shown(why);

    if why.chars().nth(LONGEST_REASON).is_none() {
        return why;
    }

    format!("{}...", why.chars().take(LONGEST_REASON).collect::<String>())
}

/// A text of a server, where `${NAME}` is a variable of the environment. Those with a name that a secret
/// can have become one. See <https://code.claude.com/docs/en/mcp#environment-variable-expansion-in-mcp-json>.
pub fn with_secrets(text: &str) -> Value {
    let mut parts = Vec::new();
    let mut rest = text;

    while let Some((before, after)) = rest.split_once("${") {
        let Some((name, after)) = after.split_once('}').filter(|(name, _)| is_secret(name)) else {
            break;
        };

        if !before.is_empty() {
            parts.push(Part::Text(before.to_owned()));
        }

        parts.push(Part::Secret(name.to_owned()));
        rest = after;
    }

    if parts.is_empty() {
        return Value::Text(text.to_owned());
    }

    if !rest.is_empty() {
        parts.push(Part::Text(rest.to_owned()));
    }

    Value::Secret(parts)
}

/// The same the other way round, for a file that others get too.
pub fn with_variables(value: &Value) -> Value {
    let Value::Secret(parts) = value else {
        return value.clone();
    };

    let shown = parts.iter().map(|part| match part {
        Part::Text(text) => text.clone(),
        Part::Secret(name) => format!("${{{name}}}"),
    });

    Value::Text(shown.collect())
}

/// Whether Keela takes this for the name of a secret.
fn is_secret(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_uppercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}
