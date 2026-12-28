//! What values are for Claude Code: its JSON files, and variables in the place of secrets.

use keela_target::{Block, Part, Value};

pub use keela_target::values::{
    block, entries, field, from_json, get, list, part, reason, text, texts,
};

use crate::describe::NAME;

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

/// The value of a field in the part of a block that is only for this target.
pub fn option<'b>(block: &'b Block, name: &str) -> Option<&'b Value> {
    keela_target::values::option(block, NAME, name)
}

/// The texts in a list of options, or none.
pub fn option_texts(block: &Block, name: &str) -> Vec<String> {
    option(block, name).and_then(texts).unwrap_or_default()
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
