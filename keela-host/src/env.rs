//! Changes one variable in a file such as a `.env`, and leaves every other byte of it as it is.

use keela_target::env::{Variable, read};
use keela_target::{Value, is_variable};

use crate::layout::Style;
use crate::rendered::text_of;
use crate::shared::{SharedError, Tree};

type Fill<'f> = &'f dyn Fn(&str) -> String;

/// Reads the whole file. The last one counts when a variable is there twice.
pub(crate) fn tree(text: &str) -> Result<Tree, SharedError> {
    let mut entries: Vec<(String, Tree)> = Vec::new();

    for Variable { name, value, .. } in variables(text)? {
        entries.retain(|(other, _)| !is_same(other, &name));
        entries.push((name, Tree::Text(value)));
    }

    Ok(Tree::Map(entries))
}

/// Windows knows no difference between large and small letters there.
fn is_same(one: &str, other: &str) -> bool {
    if cfg!(windows) { one.eq_ignore_ascii_case(other) } else { one == other }
}

fn variables(text: &str) -> Result<Vec<Variable>, SharedError> {
    read(text).map_err(|wrong| SharedError::broken(text, wrong.at, wrong.what))
}

pub(crate) fn whole(value: &Value, fill: Fill) -> Tree {
    Tree::Text(word(value, fill).unwrap_or_default())
}

/// A file with only these variables.
pub(crate) fn write(root: &Value, fill: Fill) -> String {
    let Value::Map(entries) = root else { return String::new() };

    let line = |(name, value): &(String, Value)| {
        format!("{name}={}\n", written(&word(value, fill).unwrap_or_default()))
    };

    entries.iter().map(line).collect()
}

/// Sets a variable. A comment behind it stays.
pub(crate) fn put(
    text: &str,
    key: &[String],
    value: &Value,
    fill: Fill,
) -> Result<String, SharedError> {
    let shown = || key.join(".");

    let ([name], Some(value)) = (key, word(value, fill)) else {
        return Err(SharedError::NoVariable(shown()));
    };

    if !is_variable(name) {
        return Err(SharedError::NoVariable(shown()));
    }

    let text_of_value = written(&value);

    // Programs put other variables in there, and nothing keeps them from it. Some take a `\` before the last quote for
    // one that belongs to that quote, and read on into the next line.
    let is_open = text_of_value.ends_with("\\\"") && value.ends_with('\\');
    let is_line = |letter: char| letter.is_control() || matches!(letter, '\u{2028}' | '\u{2029}');

    if value.contains("${") || value.contains(is_line) || is_open {
        return Err(SharedError::Unfit(shown()));
    }

    Ok(match only(text, name)? {
        Some(old) => {
            format!("{}{text_of_value}{}", &text[..old.span.start], &text[old.span.end..])
        }

        None => {
            let new = format!("{name}={text_of_value}");
            let line = Style::of(text).line;

            // The last line stays without an end when it had none, so that nothing is left of this later.
            match text.trim_start_matches('\u{feff}') {
                "" => format!("{text}{new}{line}"),
                body if body.ends_with('\n') => format!("{text}{new}{line}"),
                _ => format!("{text}{line}{new}"),
            }
        }
    })
}

/// Takes away the line of a variable. A comment beside it stays.
pub(crate) fn remove(text: &str, key: &[String]) -> Result<String, SharedError> {
    let [name] = key else { return Ok(text.to_owned()) };

    let Some(old) = only(text, name)? else { return Ok(text.to_owned()) };

    let start = text[..old.span.start].rfind('\n').map_or(0, |end| end + 1);

    // The name is behind the mark that a file can begin with.
    let start =
        if start == 0 { text.len() - text.trim_start_matches('\u{feff}').len() } else { start };

    let before = &text[..start];

    let rest = text[old.span.end..].trim_start_matches([' ', '\t']);

    if rest.starts_with('#') {
        return Ok(format!("{before}{rest}"));
    }

    Ok(match rest.find('\n') {
        Some(end) => format!("{before}{}", &rest[end + 1..]),

        // The last line of the file had no end, and now this one has none.
        None => {
            let before = before.strip_suffix('\n').unwrap_or(before);

            before.strip_suffix('\r').unwrap_or(before).to_owned()
        }
    })
}

pub(crate) fn is_bare(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').trim().is_empty()
}

/// The line that sets a variable. With two of them, taking one away would bring back the other one.
///
/// In other letters, it is somebody else's name for the same thing on Windows, and Keela would not find its own later.
fn only(text: &str, name: &str) -> Result<Option<Variable>, SharedError> {
    let mut found = variables(text)?.into_iter().filter(|variable| is_same(&variable.name, name));

    let first = found.next();

    let error = |variable: &Variable, what: &str| {
        let start = text[..variable.span.start].rfind('\n').map_or(0, |end| end + 1);

        Err(SharedError::broken(text, start, what))
    };

    match (&first, found.next()) {
        (_, Some(second)) => error(&second, "this name is there twice"),

        (Some(one), None) if one.name != name => {
            error(one, "this is the same name in other letters, and Windows makes no difference")
        }

        _ => Ok(first),
    }
}

/// The text of a value that is only one.
fn word(value: &Value, fill: Fill) -> Option<String> {
    match value {
        Value::Bool(yes) => Some(yes.to_string()),
        Value::Int(number) => Some(number.to_string()),
        Value::Decimal(digits) => Some(digits.clone()),
        value => text_of(value, fill),
    }
}

/// A value without quotes where a shell takes it like that, too.
fn written(value: &str) -> String {
    let is_simple =
        value.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_./:=@,+%".contains(&byte));

    if is_simple {
        value.to_owned()
    } else {
        format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
    }
}
