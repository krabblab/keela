//! What Hermes puts in the place of a text in its settings, and the file with the values.
//!
//! `${NAME}` is a variable, and nothing keeps one as it is. The values stand in the `.env` beside the settings, so a secret of
//! a setup goes there under a name of its own, and the settings only have that name:
//! <https://hermes-agent.nousresearch.com/docs/reference/mcp-config-reference#environment-variable-references>.

use std::collections::BTreeSet;

use keela_target::{Part, Value};

/// Before the name of a secret in both files. Without it, one could be a variable that starts a channel, or lets in
/// everybody.
const OWNER: &str = "KEELA_";

/// The variable of a secret.
pub fn variable(secret: &str) -> String {
    format!("{OWNER}{secret}")
}

/// A value of a setup as it stands in the settings. The names of its secrets go to `secrets`.
///
/// # Errors
///
/// Fails for a text that Hermes would change.
pub fn write(value: Value, secrets: &mut BTreeSet<String>) -> Result<Value, String> {
    let plain = |text: String| {
        if text.contains("${") {
            Err(format!(
                "Hermes puts a variable in the place of each `${{`, and nothing keeps it. Take it out of {text:?}"
            ))
        } else {
            Ok(text)
        }
    };

    Ok(match value {
        Value::Text(text) => Value::Text(plain(text)?),

        Value::List(items) => {
            let items = items.into_iter().map(|item| write(item, secrets));

            Value::List(items.collect::<Result<_, _>>()?)
        }

        Value::Map(entries) => {
            let entries =
                entries.into_iter().map(|(name, value)| Ok((name, write(value, secrets)?)));

            Value::Map(entries.collect::<Result<_, String>>()?)
        }

        Value::Secret(parts) => {
            let mut text = String::new();

            for part in parts {
                match part {
                    Part::Text(more) => text.push_str(&plain(more)?),

                    Part::Secret(name) => {
                        text.push_str(&format!("${{{}}}", variable(&name)));
                        secrets.insert(name);
                    }
                }
            }

            Value::Text(text)
        }

        other => other,
    })
}

/// A text of the settings, as a setup has it.
///
/// # Errors
///
/// Says why no setup can have it.
pub fn read(text: &str) -> Result<Value, String> {
    let mut parts = Vec::new();

    let mut rest = text;

    while let Some((before, inner)) = rest.split_once("${") {
        let (name, after) = inner.split_once('}').ok_or("it has a `${` without an end")?;
        let name = name.strip_prefix("env:").unwrap_or(name);
        let name = name.strip_prefix(OWNER).unwrap_or(name);

        if !is_name(name) {
            return Err(format!(
                "it takes the variable `{name}`, and a setup only has the names of secrets"
            ));
        }

        if !before.is_empty() {
            parts.push(Part::Text(before.to_owned()));
        }

        parts.push(Part::Secret(name.to_owned()));
        rest = after;
    }

    if parts.is_empty() {
        return Ok(Value::Text(text.to_owned()));
    }

    if !rest.is_empty() {
        parts.push(Part::Text(rest.to_owned()));
    }

    Ok(Value::Secret(parts))
}

/// The same for everything inside of a value, where a setup only has plain texts.
///
/// # Errors
///
/// Says why no setup can have it.
pub fn read_plain(value: &Value) -> Result<Value, String> {
    Ok(match value {
        Value::Text(text) if text.contains("${") => {
            return Err("it takes a variable, and a setup only has those for secrets".to_owned());
        }

        Value::List(items) => Value::List(items.iter().map(read_plain).collect::<Result<_, _>>()?),

        other => other.clone(),
    })
}

/// Whether a secret of a setup can have this name.
fn is_name(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_uppercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_stands_in_the_settings_by_its_name() {
        let text = |text: &str| Part::Text(text.to_owned());
        let secret = |name: &str| Part::Secret(name.to_owned());
        let both = Value::Secret(vec![text("Bearer "), secret("TOKEN"), text("!")]);

        let mut secrets = BTreeSet::new();
        let found = write(both.clone(), &mut secrets).unwrap();

        assert_eq!(found, Value::Text("Bearer ${KEELA_TOKEN}!".to_owned()));
        assert_eq!(secrets, BTreeSet::from(["TOKEN".to_owned()]));
        assert_eq!(read("Bearer ${KEELA_TOKEN}!").unwrap(), both);
        assert_eq!(read("Bearer ${TOKEN}!").unwrap(), both);
        assert_eq!(read("Bearer ${env:TOKEN}!").unwrap(), both);
    }

    #[test]
    fn what_would_mean_something_else_is_refused() {
        let write = |value| write(value, &mut BTreeSet::new());

        for bad in [
            Value::Text("a ${HOME}".to_owned()),
            Value::List(vec![Value::Text("${".to_owned())]),
            Value::Secret(vec![Part::Text("${A}".to_owned()), Part::Secret("B".to_owned())]),
            Value::Secret(vec![Part::Secret("B".to_owned()), Part::Text("${A}".to_owned())]),
        ] {
            assert!(write(bad.clone()).is_err(), "{bad:?}");
        }

        for bad in ["${userHome}", "${/}", "${A", "${_A}"] {
            assert!(read(bad).is_err(), "{bad}");
        }

        assert!(read_plain(&Value::Text("${A}".to_owned())).is_err());
    }
}
