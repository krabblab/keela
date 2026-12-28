//! The files of OpenCode: JSON that can have comments, and names in the place of values.
//!
//! See <https://opencode.ai/docs/config>.

use keela_target::values::from_json;
use keela_target::{Part, Value};

/// What OpenCode replaces in the whole text of a configuration, wherever it stands: by a variable, or by a file.
const VARIABLE: &str = "{env:";
const FILE: &str = "{file:";

/// Reads a configuration. What is wrong with it is told without anything from the file. Each entry with a `null` goes
/// to `left`, by the names that lead to it.
pub fn read(text: &str, left: &mut Vec<String>) -> Result<Value, String> {
    let entries = match serde_json::from_str(&plain(text)) {
        Ok(serde_json::Value::Object(entries)) => entries,
        Ok(_) => return Err("it is no JSON object, so OpenCode cannot read it either".to_owned()),

        Err(error) => {
            return Err(format!(
                "it is no JSON, so OpenCode cannot read it either: line {}, column {}",
                error.line(),
                error.column()
            ));
        }
    };

    Ok(without_nulls("", entries, left))
}

/// Only the entry itself is left out, and not what is around it. A list is one entry, because its order can count.
fn without_nulls(
    before: &str,
    entries: serde_json::Map<String, serde_json::Value>,
    left: &mut Vec<String>,
) -> Value {
    let mut found = Vec::new();

    for (name, value) in entries {
        let place = format!("{before}{name}");

        match (from_json(&value), value) {
            (Some(value), _) => found.push((name, value)),

            (None, serde_json::Value::Object(inner)) => {
                found.push((name, without_nulls(&format!("{place}."), inner, left)));
            }

            (None, _) => left.push(place),
        }
    }

    Value::Map(found)
}

/// The text without its comments and without a comma after the last entry. Everything else stays on its line and in
/// its column.
fn plain(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut plain = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();

    // Where a comma stands that may have nothing behind it.
    let mut comma = None;

    while let Some(letter) = letters.next() {
        match (letter, letters.peek()) {
            ('"', _) => {
                comma = None;
                plain.push(letter);

                while let Some(letter) = letters.next() {
                    plain.push(letter);

                    match letter {
                        '\\' => plain.extend(letters.next()),
                        '"' => break,

                        _ => {}
                    }
                }
            }

            ('/', Some('/')) => while letters.next_if(|letter| *letter != '\n').is_some() {},

            ('/', Some('*')) => {
                let mut before = ' ';

                plain.push_str("  ");
                letters.next();

                for letter in letters.by_ref() {
                    plain.push(if letter == '\n' { letter } else { ' ' });

                    if (before, letter) == ('*', '/') {
                        break;
                    }

                    before = letter;
                }
            }

            (']' | '}', _) => {
                if let Some(at) = comma.take() {
                    plain.replace_range(at..=at, " ");
                }

                plain.push(letter);
            }

            _ => {
                if letter == ',' {
                    let has_entry = !plain.trim_end().ends_with(['{', '[', ',', ':']);

                    comma = has_entry.then_some(plain.len());
                } else if !letter.is_whitespace() {
                    comma = None;
                }

                plain.push(letter);
            }
        }
    }

    plain
}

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
    fn comments_and_last_commas_are_no_part_of_the_values() {
        let text = "\u{feff}{\n  // \"no\": 1,\n  \"a\": \"x // y, ]\", /* one,\n two */\n  \"b\": [1, 2, /* z */ ],\n  \"c\": \"\\\"/*\", // end\n}\n";
        let mut left = Vec::new();

        let wanted = serde_json::json!({ "a": "x // y, ]", "b": [1, 2], "c": "\"/*" });

        assert_eq!(read(text, &mut left).unwrap(), from_json(&wanted).unwrap());
        assert_eq!(left, Vec::<String>::new());
    }

    #[test]
    fn what_is_wrong_is_told_with_its_place_and_nothing_else() {
        let mut left = Vec::new();

        assert_eq!(
            read("{\n  /* a */ \"key\": hunter2\n}", &mut left).unwrap_err(),
            "it is no JSON, so OpenCode cannot read it either: line 2, column 18"
        );

        assert_eq!(
            read("[]", &mut left).unwrap_err(),
            "it is no JSON object, so OpenCode cannot read it either"
        );

        for broken in ["{,}", "{\"a\": 1,, }", "{\"a\"", "/* {}", "{\"a\": [,]}"] {
            assert!(read(broken, &mut left).is_err(), "{broken}");
        }

        let text = r#"{ "a": null, "b": { "c": { "d": null, "e": 1 }, "f": [{ "g": null }] } }"#;
        let wanted = serde_json::json!({ "b": { "c": { "e": 1 } } });

        assert_eq!(read(text, &mut left).unwrap(), from_json(&wanted).unwrap());
        assert_eq!(left, ["a", "b.c.d", "b.f"]);
    }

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
