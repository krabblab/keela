//! Variables of the environment, which Gemini CLI puts into every text of its settings.
//!
//! See <https://geminicli.com/docs/reference/configuration#settings-files>. A name without a value stays as it is written.
//! In the `env` and the `headers` of a server, it looks a second time, and leaves out what it still finds.

use keela_target::{Part, Value};

/// A text that Gemini CLI would take for a variable.
fn variable(text: &str) -> Option<String> {
    text.match_indices('$').find_map(|(at, _)| {
        let rest = &text[at + 1..];

        if rest.starts_with('{') {
            return Some("${".to_owned());
        }

        let end = rest.find(|letter| !is_word(letter)).unwrap_or(rest.len());

        (end > 0).then(|| format!("${}", &rest[..end]))
    })
}

/// One as Windows writes it. Only there, and what another computer does with a setup should be the same.
fn variable_of_windows(text: &str) -> Option<String> {
    // Nothing closes the last one.
    let (names, _) = text.split_once('%')?.1.rsplit_once('%')?;

    let is_name = |name: &&str| {
        name.starts_with(|first: char| first.is_ascii_alphabetic() || first == '_')
            && name.chars().all(is_word)
    };

    names.split('%').find(is_name).map(|name| format!("%{name}%"))
}

fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

/// Looks for a variable that no secret names. Nobody would see that it goes somewhere.
pub fn look_at(value: &Value) -> Result<(), String> {
    each_text(value, variable)
}

/// The same for the `env` and the `headers` of a server, where Gemini CLI looks for those of Windows, too.
pub fn look_at_expanded(values: &Value) -> Result<(), String> {
    each_text(values, |text| variable(text).or_else(|| variable_of_windows(text)))
}

fn each_text(value: &Value, find: fn(&str) -> Option<String>) -> Result<(), String> {
    let look = |text: &str| match find(text) {
        None => Ok(()),

        Some(found) => Err(format!(
            "a text has `{found}` in it, and Gemini CLI would put a variable in its place. Take it out"
        )),
    };

    match value {
        Value::Text(text) => look(text),

        // A letter in the place of each value finds a `$` right before it.
        Value::Secret(parts) => {
            let texts = parts.iter().map(|part| match part {
                Part::Text(text) => text.as_str(),
                Part::Secret(_) => "x",
            });

            look(&texts.collect::<String>())
        }

        Value::List(items) => items.iter().try_for_each(|item| each_text(item, find)),

        Value::Map(entries) => entries.iter().try_for_each(|(name, value)| {
            look(name)?;
            each_text(value, find)
        }),

        _ => Ok(()),
    }
}

/// A text of a server with `$NAME` or `${NAME}` in it. Those with a name that a secret can have become one.
pub fn with_secrets(text: &str) -> Value {
    let mut parts = Vec::new();

    // What was no variable stays in front of the next one.
    let mut plain = String::new();
    let mut rest = text;

    while let Some((before, after)) = rest.split_once('$') {
        plain.push_str(before);

        let found = match after.strip_prefix('{') {
            Some(inner) => inner.split_once('}'),

            None => {
                let end = after
                    .find(|letter: char| !letter.is_alphanumeric() && letter != '_')
                    .unwrap_or(after.len());

                Some(after.split_at(end))
            }
        };

        match found.filter(|(name, _)| is_secret(name)) {
            Some((name, after)) => {
                if !plain.is_empty() {
                    parts.push(Part::Text(std::mem::take(&mut plain)));
                }

                parts.push(Part::Secret(name.to_owned()));
                rest = after;
            }

            None => {
                plain.push('$');
                rest = after;
            }
        }
    }

    if parts.is_empty() {
        return Value::Text(text.to_owned());
    }

    plain.push_str(rest);

    if !plain.is_empty() {
        parts.push(Part::Text(plain));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variable_is_found_however_it_is_written() {
        for (text, wanted) in [
            ("https://a.example/$KEY", Some("$KEY")),
            ("a ${KEY:-b}", Some("${")),
            ("costs $5", Some("$5")),
            ("$$x", Some("$x")),
            ("$ and $.", None),
            ("plain", None),
        ] {
            assert_eq!(variable(text).as_deref(), wanted, "{text}");
        }

        for (text, wanted) in
            [("%USERPROFILE%/a", Some("%USERPROFILE%")), ("5% of a % b", None), ("a%20b%20c", None)]
        {
            assert_eq!(variable_of_windows(text).as_deref(), wanted, "{text}");
        }
    }

    #[test]
    fn a_secret_is_a_variable_in_a_file_that_others_get() {
        for (text, parts, again) in [
            ("Bearer ${TOKEN}", Some(2), "Bearer ${TOKEN}"),
            ("$A-$B", Some(3), "${A}-${B}"),
            ("$home", None, "$home"),
            ("${A:-b}", None, "${A:-b}"),
            ("$ $A", Some(2), "$ ${A}"),
            ("plain", None, "plain"),
        ] {
            let value = with_secrets(text);

            let count = match &value {
                Value::Secret(parts) => Some(parts.len()),
                _ => None,
            };

            assert_eq!(count, parts, "{text}");
            assert_eq!(with_variables(&value), Value::Text(again.to_owned()));
        }
    }

    #[test]
    fn a_dollar_before_a_secret_is_no_way_around() {
        let value =
            Value::Secret(vec![Part::Text("$".to_owned()), Part::Secret("NAME".to_owned())]);

        assert!(look_at(&value).is_err());
    }
}
