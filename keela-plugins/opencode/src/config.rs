//! What OpenCode replaces in its files: names in the place of values.
//!
//! See <https://opencode.ai/docs/config>.

use keela_target::{Part, Value};

/// What OpenCode replaces in the whole text of a configuration, wherever it stands: by a variable, or by a file.
const VARIABLE: &str = "{env:";
const FILE: &str = "{file:";

/// Looks for what OpenCode would replace in a text. Nobody would see that it takes in a file from somewhere else, or
/// sends a variable away that no secret names.
pub fn look_at(value: &Value) -> Result<(), String> {
    match value {
        Value::Text(text) => look_at_text(text),

        // OpenCode puts in the variables first, and one of them can be empty. So what is around them counts together.
        Value::Secret(parts) => {
            let texts = parts.iter().map(|part| match part {
                Part::Text(text) => text.as_str(),
                Part::Secret(_) => "",
            });

            look_at_text(&texts.collect::<String>())
        }

        Value::List(items) => items.iter().try_for_each(look_at),

        Value::Map(entries) => entries.iter().try_for_each(|(name, value)| {
            look_at_text(name)?;
            look_at(value)
        }),

        _ => Ok(()),
    }
}

fn look_at_text(text: &str) -> Result<(), String> {
    match [FILE, VARIABLE].into_iter().find(|mark| text.contains(mark)) {
        None => Ok(()),

        Some(mark) => Err(format!(
            "a text has `{mark}` in it, and OpenCode would put something else in its place. Take it out"
        )),
    }
}

/// A text of a server, where `{env:NAME}` is a variable of the environment. Those with a name that a secret can have
/// become one. See <https://opencode.ai/docs/mcp-servers#local>.
pub fn with_secrets(text: &str) -> Value {
    let mut parts = Vec::new();

    let mut rest = text;

    while let Some((before, after)) = rest.split_once(VARIABLE) {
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
    let parts = match value {
        Value::Secret(parts) => parts,

        Value::Map(entries) => {
            let entry = |(name, value): &(String, Value)| (name.clone(), with_variables(value));

            return Value::Map(entries.iter().map(entry).collect());
        }

        other => return other.clone(),
    };

    let shown = parts.iter().map(|part| match part {
        Part::Text(text) => text.clone(),
        Part::Secret(name) => format!("{VARIABLE}{name}}}"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_a_variable_in_a_file_that_others_get() {
        for (text, parts) in [
            ("Bearer {env:TOKEN}", Some(2)),
            ("{env:A}{env:B}", Some(2)),
            ("{env:home}", None),
            ("plain", None),
        ] {
            let value = with_secrets(text);

            let count = match &value {
                Value::Secret(parts) => Some(parts.len()),
                _ => None,
            };

            assert_eq!(count, parts, "{text}");
            assert_eq!(with_variables(&value), Value::Text(text.to_owned()));
        }
    }
}
