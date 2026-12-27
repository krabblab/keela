//! What Pi puts in the place of a text in the `env` and the `headers` of a server.
//!
//! `$NAME` and `${NAME}` are variables of the environment, `$$` is a `$`, and `$!` is a `!`. A text that begins with `!` is a
//! command, and what it prints is the value. See
//! <https://github.com/earendil-works/pi/blob/v1.12.0/packages/coding-agent/src/core/resolve-config-value.ts>.

use keela_target::{Part, Scope, Value, is_variable};

/// The values of a setup as Pi reads them. A plain text means itself, whatever it has in it.
///
/// People commit the file of a project, so it only gets the name of a secret, and Pi fills it in. The file of a person gets
/// the value.
pub fn write(scope: Scope, values: &Value) -> Value {
    let one = |value: &Value| match value {
        Value::Text(plain) => Value::Text(escaped(plain, true)),

        Value::Secret(parts) => {
            let parts = parts.iter().enumerate().map(|(at, part)| match part {
                Part::Text(plain) => Part::Text(escaped(plain, at == 0)),
                Part::Secret(name) if scope == Scope::Project => Part::Text(format!("${{{name}}}")),
                Part::Secret(name) => Part::Secret(name.clone()),
            });

            match scope {
                Scope::Home => Value::Secret(parts.collect()),
                Scope::Project => Value::Text(parts.map(shown).collect()),
            }
        }

        other => other.clone(),
    };

    match values {
        Value::Map(entries) => {
            Value::Map(entries.iter().map(|(name, value)| (name.clone(), one(value))).collect())
        }

        other => other.clone(),
    }
}

fn shown(part: Part) -> String {
    match part {
        Part::Text(text) | Part::Secret(text) => text,
    }
}

fn escaped(plain: &str, is_first: bool) -> String {
    let text = plain.replace('$', "$$");

    match text.strip_prefix('!').filter(|_| is_first) {
        Some(rest) => format!("$!{rest}"),
        None => text,
    }
}

/// The same the other way round.
///
/// # Errors
///
/// Says why no setup can have it.
pub fn read(text: &str) -> Result<Value, String> {
    if text.starts_with('!') {
        return Err(
            "it runs a command for a value, and a setup only has the names of secrets".to_owned()
        );
    }

    let mut parts = Vec::new();

    let mut plain = String::new();
    let mut rest = text;

    while let Some((before, after)) = rest.split_once('$') {
        plain.push_str(before);

        if let Some(letter) = after.chars().next().filter(|letter| "$!".contains(*letter)) {
            plain.push(letter);
            rest = &after[1..];
            continue;
        }

        let (name, after_it) = match after.strip_prefix('{') {
            Some(inner) => inner.split_once('}').unwrap_or_default(),
            None => after.split_at(after.find(is_no_word).unwrap_or(after.len())),
        };

        // Whatever is no name of a variable stands for itself, with everything up to the end of its braces.
        if !is_variable(name) {
            let end = after.find('}').filter(|_| after.starts_with('{')).map_or(0, |end| end + 1);

            plain.push('$');
            plain.push_str(&after[..end]);
            rest = &after[end..];
            continue;
        }

        if !is_secret(name) {
            return Err(format!(
                "it takes the variable `{name}`, and the name of a secret only has large letters, digits, and `_`"
            ));
        }

        if !plain.is_empty() {
            parts.push(Part::Text(std::mem::take(&mut plain)));
        }

        parts.push(Part::Secret(name.to_owned()));
        rest = after_it;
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

fn is_no_word(letter: char) -> bool {
    !letter.is_ascii_alphanumeric() && letter != '_'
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

    fn written(scope: Scope, value: Value) -> Value {
        let Value::Map(mut all) = write(scope, &Value::Map(vec![("A".to_owned(), value)])) else {
            panic!("a map stays one");
        };

        all.remove(0).1
    }

    #[test]
    fn every_text_comes_back_as_it_was() {
        for (plain, in_the_file) in [
            ("costs $5, or ${A}", "costs $$5, or $${A}"),
            ("$HOME", "$$HOME"),
            ("!date", "$!date"),
            ("a!b$", "a!b$$"),
            ("", ""),
        ] {
            let plain = Value::Text(plain.to_owned());

            for scope in [Scope::Project, Scope::Home] {
                assert_eq!(written(scope, plain.clone()), Value::Text(in_the_file.to_owned()));
            }

            assert_eq!(read(in_the_file).unwrap(), plain);
        }
    }

    #[test]
    fn a_secret_is_a_variable_in_a_file_that_others_get() {
        for (text, again) in
            [("Bearer ${TOKEN}", "Bearer ${TOKEN}"), ("$A-$B", "${A}-${B}"), ("$$${A}!", "$$${A}!")]
        {
            let value = read(text).unwrap();

            assert!(matches!(value, Value::Secret(_)), "{text}");
            assert_eq!(written(Scope::Project, value.clone()), Value::Text(again.to_owned()));
            assert!(matches!(written(Scope::Home, value), Value::Secret(_)));
        }
    }

    #[test]
    fn what_no_setup_can_have_is_told() {
        for bad in ["!gh auth token", "$home", "a ${Token}"] {
            assert!(read(bad).is_err(), "{bad}");
        }

        for odd in ["${A:-b}", "${a$B}", "${A", "$ 5", "$5"] {
            assert_eq!(read(odd).unwrap(), Value::Text(odd.to_owned()));
        }
    }
}
