//! Files in JSON that can have comments, as values.

use crate::setup::Value;
use crate::values::from_json;

/// Reads a file. `target` is what people call the agent that it is for. Each entry with a `null` goes to `left`, by the
/// names that lead to it.
///
/// # Errors
///
/// Fails for what is no JSON object, and tells it without anything from the file.
pub fn read(text: &str, target: &str, left: &mut Vec<String>) -> Result<Value, String> {
    let entries = match serde_json::from_str(&plain(text)) {
        Ok(serde_json::Value::Object(entries)) => entries,
        Ok(_) => return Err(format!("it is no JSON object, so {target} cannot read it either")),

        Err(error) => {
            return Err(format!(
                "it is no JSON, so {target} cannot read it either: line {}, column {}",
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

#[cfg(test)]
mod tests {
    use super::*;

    const NAME: &str = "Desk";

    #[test]
    fn comments_and_last_commas_are_no_part_of_the_values() {
        let text = "\u{feff}{\n  // \"no\": 1,\n  \"a\": \"x // y, ]\", /* one,\n two */\n  \"b\": [1, 2, /* z */ ],\n  \"c\": \"\\\"/*\", // end\n}\n";
        let mut left = Vec::new();

        let wanted = serde_json::json!({ "a": "x // y, ]", "b": [1, 2], "c": "\"/*" });

        assert_eq!(read(text, NAME, &mut left).unwrap(), from_json(&wanted).unwrap());
        assert_eq!(left, Vec::<String>::new());
    }

    #[test]
    fn what_is_wrong_is_told_with_its_place_and_nothing_else() {
        let mut left = Vec::new();

        assert_eq!(
            read("{\n  /* a */ \"key\": hunter2\n}", NAME, &mut left).unwrap_err(),
            "it is no JSON, so Desk cannot read it either: line 2, column 18"
        );

        assert_eq!(
            read("[]", NAME, &mut left).unwrap_err(),
            "it is no JSON object, so Desk cannot read it either"
        );

        for broken in ["{,}", "{\"a\": 1,, }", "{\"a\"", "/* {}", "{\"a\": [,]}"] {
            assert!(read(broken, NAME, &mut left).is_err(), "{broken}");
        }

        let text = r#"{ "a": null, "b": { "c": { "d": null, "e": 1 }, "f": [{ "g": null }] } }"#;
        let wanted = serde_json::json!({ "b": { "c": { "e": 1 } } });

        assert_eq!(read(text, NAME, &mut left).unwrap(), from_json(&wanted).unwrap());
        assert_eq!(left, ["a", "b.c.d", "b.f"]);
    }
}
