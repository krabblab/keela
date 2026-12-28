//! What Hermes puts in the place of a text in its settings, and the file with the values.
//!
//! `${NAME}` is a variable, and nothing keeps one as it is. The values stand in the `.env` beside the settings, so a secret of
//! a setup goes there under a name of its own, and the settings only have that name:
//! <https://hermes-agent.nousresearch.com/docs/reference/mcp-config-reference#environment-variable-references>.

use std::collections::BTreeSet;

use keela_target::{Part, Value};

/// Around the name of a secret in both files. Without them, one could be a variable that starts a channel, or lets in
/// everybody. Hermes keeps what looks like this away from each command that it runs: `_is_hermes_internal_secret` in
/// `terminal_backends/local_env_policy.py`.
const BEFORE: &str = "HERMES_CUSTOM_KEELA_";
const AFTER: &str = "_API_KEY";

/// The variable of a secret.
pub fn variable(secret: &str) -> String {
    format!("{BEFORE}{secret}{AFTER}")
}

/// The secret of a variable, unless somebody else made it.
fn secret_of(variable: &str) -> Option<&str> {
    variable.strip_prefix(BEFORE)?.strip_suffix(AFTER)
}

/// The variables in a value that are not from Keela.
pub fn others(value: &Value) -> BTreeSet<String> {
    match value {
        Value::Text(text) => {
            let names = text.split("${").skip(1).filter_map(|rest| Some(rest.split_once('}')?.0));
            let names = names.map(|name| name.strip_prefix("env:").unwrap_or(name));

            names.filter(|name| secret_of(name).is_none()).map(str::to_owned).collect()
        }

        Value::List(items) => items.iter().flat_map(others).collect(),
        Value::Map(entries) => entries.iter().flat_map(|(_, value)| others(value)).collect(),

        _ => BTreeSet::new(),
    }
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

/// A text of the settings, as a setup has it. With the variables of `others`, a secret of Keela with the name of one
/// keeps its long name, because their values can be different.
///
/// # Errors
///
/// Says why no setup can have it.
pub fn read(text: &str, others: &BTreeSet<String>) -> Result<Value, String> {
    let mut parts = Vec::new();

    let mut rest = text;

    while let Some((before, inner)) = rest.split_once("${") {
        let (name, after) = inner.split_once('}').ok_or("it has a `${` without an end")?;
        let name = name.strip_prefix("env:").unwrap_or(name);
        let name = secret_of(name).filter(|name| !others.contains(*name)).unwrap_or(name);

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

        let read = |text: &str| read(text, &BTreeSet::new());

        let mut secrets = BTreeSet::new();
        let found = write(both.clone(), &mut secrets).unwrap();

        assert_eq!(found, Value::Text("Bearer ${HERMES_CUSTOM_KEELA_TOKEN_API_KEY}!".to_owned()));
        assert_eq!(secrets, BTreeSet::from(["TOKEN".to_owned()]));
        assert_eq!(read("Bearer ${HERMES_CUSTOM_KEELA_TOKEN_API_KEY}!").unwrap(), both);
        assert_eq!(read("Bearer ${TOKEN}!").unwrap(), both);
        assert_eq!(read("Bearer ${env:TOKEN}!").unwrap(), both);
    }

    #[test]
    fn two_secrets_never_become_one() {
        let both = Value::List(vec![
            Value::Text("${env:TOKEN}".to_owned()),
            Value::Text("${HERMES_CUSTOM_KEELA_TOKEN_API_KEY}".to_owned()),
            Value::Text("${HERMES_CUSTOM_KEELA_OTHER_API_KEY}".to_owned()),
        ]);

        let there = others(&both);
        let secret = |name: &str| Value::Secret(vec![Part::Secret(name.to_owned())]);

        assert_eq!(there, BTreeSet::from(["TOKEN".to_owned()]));
        assert_eq!(read("${env:TOKEN}", &there).unwrap(), secret("TOKEN"));
        assert_eq!(read("${HERMES_CUSTOM_KEELA_OTHER_API_KEY}", &there).unwrap(), secret("OTHER"));

        let long = "HERMES_CUSTOM_KEELA_TOKEN_API_KEY";

        assert_eq!(read(&format!("${{{long}}}"), &there).unwrap(), secret(long));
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
            assert!(read(bad, &BTreeSet::new()).is_err(), "{bad}");
        }

        assert!(read_plain(&Value::Text("${A}".to_owned())).is_err());
    }
}
