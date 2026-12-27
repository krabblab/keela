//! The files of OpenCode: JSON that can have comments, and names in the place of values.
//!
//! See <https://opencode.ai/docs/config>.

use keela_target::values::from_json;
use keela_target::{Part, Value};

/// What OpenCode replaces in the whole text of a configuration, wherever it stands: by a variable, or by a file.
const VARIABLE: &str = "{env:";
const FILE: &str = "{file:";

/// Reads a configuration. What is wrong with it is told without anything from the file. An entry with a `null` goes
/// to `left`, by its name.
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

    let mut found = Vec::new();

    for (name, value) in entries {
        match from_json(&value) {
            Some(value) => found.push((name, value)),
            None => left.push(name),
        }
    }

    Ok(Value::Map(found))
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

/// Looks for what OpenCode would replace in a text. Nobody would see that it takes in a file from somewhere else.
pub fn look_at(value: &Value, can_have_variables: bool) -> Result<(), String> {
    match value {
        Value::Text(text) => look_at_text(text, can_have_variables),

        Value::Secret(parts) => parts.iter().try_for_each(|part| match part {
            Part::Text(text) => look_at_text(text, can_have_variables),
            Part::Secret(_) => Ok(()),
        }),

        Value::List(items) => items.iter().try_for_each(|item| look_at(item, can_have_variables)),

        Value::Map(entries) => entries.iter().try_for_each(|(name, value)| {
            look_at_text(name, false)?;
            look_at(value, can_have_variables)
        }),

        _ => Ok(()),
    }
}

fn look_at_text(text: &str, can_have_variables: bool) -> Result<(), String> {
    let marks = if can_have_variables { &[FILE][..] } else { &[FILE, VARIABLE] };

    match marks.iter().find(|mark| text.contains(**mark)) {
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
    let Value::Secret(parts) = value else {
        return value.clone();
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

        assert!(read("{ \"a\": null, \"b\": 1 }", &mut left).is_ok());
        assert_eq!(left, ["a"]);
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
