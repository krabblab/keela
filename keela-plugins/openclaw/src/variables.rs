//! What OpenClaw puts in the place of a text, anywhere in its settings.
//!
//! `${NAME}` is a variable of the environment, `${NAME:-text}` is one with something to take its place, and a `$` before either
//! keeps it as it is. Everything else with a `$` means itself:
//! <https://docs.openclaw.ai/gateway/config-secrets-env#env-var-substitution>.

use keela_target::{Part, Value};

/// A value of a setup as it stands in the file, so that a plain text means itself.
pub fn write(value: Value) -> Value {
    match value {
        Value::Text(plain) => Value::Text(escaped(&plain)),
        Value::List(items) => Value::List(items.into_iter().map(write).collect()),

        Value::Map(entries) => {
            Value::Map(entries.into_iter().map(|(name, value)| (name, write(value))).collect())
        }

        Value::Secret(parts) => {
            let part = |part| match part {
                Part::Text(plain) => Part::Text(escaped(&plain)),
                Part::Secret(name) => Part::Secret(name),
            };

            Value::Secret(parts.into_iter().map(part).collect())
        }

        other => other,
    }
}

fn escaped(plain: &str) -> String {
    let mut text = String::with_capacity(plain.len());
    let mut rest = plain;

    while let Some((before, name, after)) = next(rest) {
        text.push_str(before);
        text.push_str("$${");
        text.push_str(name);
        text.push('}');
        rest = after;
    }

    text + rest
}

/// A text of the file, as a setup has it.
///
/// # Errors
///
/// Says why no setup can have it.
pub fn read(text: &str) -> Result<Value, String> {
    let mut parts = Vec::new();
    let mut plain = String::new();
    let mut rest = text;

    while let Some((before, name, after)) = next(rest) {
        rest = after;

        if let Some(before) = before.strip_suffix('$') {
            plain.push_str(before);
            plain.push_str("${");
            plain.push_str(name);
            plain.push('}');
            continue;
        }

        plain.push_str(before);

        if let Some((name, _)) = name.split_once(":-") {
            return Err(format!(
                "it has something that takes the place of the variable `{name}`, and a setup only has the names of secrets"
            ));
        }

        if name.starts_with('_') {
            return Err(format!(
                "it takes the variable `{name}`, and the name of a secret begins with a letter"
            ));
        }

        if !plain.is_empty() {
            parts.push(Part::Text(std::mem::take(&mut plain)));
        }

        parts.push(Part::Secret(name.to_owned()));
    }

    plain.push_str(rest);

    if parts.is_empty() {
        return Ok(Value::Text(plain));
    }

    if !plain.is_empty() {
        parts.push(Part::Text(plain));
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
        Value::Text(text) => match read(text)? {
            Value::Text(plain) => Value::Text(plain),

            _ => {
                return Err(
                    "it takes a variable, and a setup only has those for secrets".to_owned()
                );
            }
        },

        Value::List(items) => Value::List(items.iter().map(read_plain).collect::<Result<_, _>>()?),

        Value::Map(entries) => {
            let entry = |(name, value): &(String, Value)| Ok((name.clone(), read_plain(value)?));

            Value::Map(entries.iter().map(entry).collect::<Result<_, String>>()?)
        }

        other => other.clone(),
    })
}

/// The first variable in a text: what is before its `${`, its name with what can take its place, and what is behind its `}`.
fn next(text: &str) -> Option<(&str, &str, &str)> {
    let mut from = 0;

    while let Some(at) = text[from..].find("${").map(|at| from + at) {
        let inner = &text[at + 2..];

        if let Some((name, after)) = inner.split_once('}')
            && is_variable(name)
        {
            return Some((&text[..at], name, after));
        }

        from = at + 2;
    }

    None
}

fn is_variable(text: &str) -> bool {
    let (name, default) = text.split_once(":-").unwrap_or((text, ""));

    let is_plain = |byte: u8| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_';

    !name.is_empty()
        && !name.starts_with(|first: char| first.is_ascii_digit())
        && name.bytes().all(is_plain)
        && !default.contains(['$', '{'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_comes_back_as_it_was() {
        for (plain, in_the_file) in [
            ("costs $5, or ${A}", "costs $5, or $${A}"),
            ("$${A}", "$$${A}"),
            ("${A}${B_1}", "$${A}$${B_1}"),
            ("${A:-b c}", "$${A:-b c}"),
            ("${${A}", "${$${A}"),
            ("$HOME ${home} ${1A} ${A:-${B", "$HOME ${home} ${1A} ${A:-${B"),
            ("${A:-$b}", "${A:-$b}"),
            ("", ""),
        ] {
            let plain = Value::Text(plain.to_owned());

            assert_eq!(write(plain.clone()), Value::Text(in_the_file.to_owned()));
            assert_eq!(read(in_the_file).unwrap(), plain);
        }
    }

    #[test]
    fn a_variable_is_the_name_of_a_secret() {
        let secret = |name: &str| Part::Secret(name.to_owned());

        let text = |text: &str| Part::Text(text.to_owned());

        assert_eq!(
            read("Bearer ${TOKEN}, $${B}").unwrap(),
            Value::Secret(vec![text("Bearer "), secret("TOKEN"), text(", ${B}")])
        );

        assert_eq!(
            write(Value::Secret(vec![text("${B} "), secret("TOKEN")])),
            Value::Secret(vec![text("$${B} "), secret("TOKEN")])
        );

        assert!(read_plain(&Value::Text("${TOKEN}".to_owned())).is_err());
    }

    #[test]
    fn what_no_setup_can_have_is_told() {
        for bad in ["${A:-b}", "a ${_A}"] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }
}
