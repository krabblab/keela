//! Checks what a plugin answers, before anything is done with it.

use std::collections::{HashMap, HashSet};

use crate::describe::{Description, OptionType};
use crate::names::{Together, is_inside, is_name, is_variable};
use crate::protocol::{Format, Location, Output, Scope};
use crate::setup::{Part, Value};
use crate::verify::PERMISSIONS;

/// The kinds of blocks, whose names no target can have.
const KINDS: [&str; 5] = ["agent", "setup", "skill", "hook", "mcp"];

/// How many mistakes are told. A broken plugin makes the same one again and again.
const MOST_TOLD: usize = 20;

impl Description {
    /// What is wrong with it, for whoever writes the plugin.
    pub fn mistakes(&self) -> Vec<String> {
        let mut found = Vec::new();

        if !is_word(&self.name) || is_taken(&self.name) {
            found.push(format!("the name {:?} is not free for a target", self.name));
        }

        if !is_line(&self.title) || !is_line(&self.version) {
            found.push("the title and the version need one line each".to_owned());
        }

        let mut seen = HashSet::new();

        for feature in &self.features {
            let (kind, permission) = match feature.of.split_once('.') {
                Some((kind, permission)) => (kind, Some(permission)),
                None => (feature.of.as_str(), None),
            };

            let is_known = KINDS.contains(&kind)
                && permission
                    .is_none_or(|name| PERMISSIONS.iter().any(|(known, _)| *known == name));

            if !is_known {
                found.push(format!("a feature is of {:?}, which does not exist", feature.of));
            }

            if !seen.insert((&feature.of, &feature.field)) {
                found.push(format!("`{}.{}` is there twice", feature.of, feature.field));
            }
        }

        let mut seen = HashSet::new();

        for option in &self.options {
            let what = format!("the option {:?} of {:?}", option.name, option.of);

            if !KINDS.contains(&option.of.as_str()) || !is_word(&option.name) {
                found.push(format!("{what} has a name or a kind that cannot be written"));
            }

            if !seen.insert((&option.of, &option.name)) {
                found.push(format!("{what} is there twice"));
            }

            if !is_line(&option.note) {
                found.push(format!("{what} needs a note of one line"));
            }

            if matches!(&option.takes, OptionType::Choice(choices) if choices.is_empty()) {
                found.push(format!("{what} has nothing to choose from"));
            }
        }

        if self.places.is_empty() {
            found.push("it has no places, so nothing can be written for it".to_owned());
        }

        for place in &self.places {
            if !is_inside(place.path.strip_suffix('/').unwrap_or(&place.path)) {
                found.push(format!("the place {:?} is no path inside of its folder", place.path));
            }
        }

        found.truncate(MOST_TOLD);
        found
    }

    /// Whether a file is in one of the places that belong to the target.
    pub fn owns(&self, scope: Scope, path: &str) -> bool {
        let holds = |place: &Location| {
            place.scope == scope
                && if place.path.ends_with('/') {
                    path.starts_with(&place.path)
                } else {
                    path == place.path
                }
        };

        self.places.iter().any(holds)
    }

    /// What is wrong with files and entries that the plugin proposes.
    pub fn mistakes_in(&self, scope: Scope, outputs: &[Output]) -> Vec<String> {
        let mut found = Vec::new();
        let mut whole = HashSet::new();
        let mut formats: HashMap<&str, Format> = HashMap::new();
        let together = Together::new(outputs.iter().map(Output::path));

        let joined: Vec<_> = outputs.iter().map(joined_key).collect();
        let mut keys: HashMap<&str, Vec<&str>> = HashMap::new();

        for (output, key) in outputs.iter().zip(&joined) {
            if let (Output::Entry { path, .. }, Some(key)) = (output, key) {
                keys.entry(path).or_default().push(key);
            }
        }

        for keys in keys.values_mut() {
            keys.sort_unstable();
        }

        for (output, key) in outputs.iter().zip(&joined) {
            if found.len() >= MOST_TOLD {
                break;
            }

            let path = output.path();

            if !is_inside(path) || !self.owns(scope, path) {
                found.push(format!("{path:?} is in no place of this target"));
            }

            if let Some(other) = together.clash(path) {
                found.push(format!("{path:?} and {other:?} cannot both be there"));
            }

            match output {
                Output::File { text, .. } => {
                    if !whole.insert(path) || keys.contains_key(path) {
                        found.push(format!("{path:?} is written more than once"));
                    }

                    if !text.iter().all(is_part) {
                        found.push(format!("{path:?} has a secret without a name"));
                    }
                }

                Output::Entry { format, key: names, value, .. } => {
                    if formats.entry(path).or_insert(*format) != format {
                        found.push(format!("{path:?} has two formats"));
                    }

                    let Some(key) = key else {
                        found.push(format!("an entry of {path:?} has a key that cannot be used"));
                        continue;
                    };

                    if is_shared(&keys[path], key) {
                        found.push(format!("{names:?} in {path:?} is written more than once"));
                    }

                    if !is_plain(value, DEEPEST) {
                        found.push(format!("{names:?} in {path:?} has a value that no file has"));
                    }
                }
            }
        }

        found
    }
}

/// How many lists and maps can be inside of each other.
const DEEPEST: usize = 50;

/// Stands between the names of a key while it is compared.
const BETWEEN: char = '\u{1}';

fn joined_key(output: &Output) -> Option<String> {
    let Output::Entry { key, .. } = output else {
        return None;
    };

    let is_name = |name: &String| !name.is_empty() && !name.contains(char::is_control);

    (!key.is_empty() && key.iter().all(is_name)).then(|| key.join(&BETWEEN.to_string()))
}

/// Whether a key is there twice, or another one leads further into the same entry. The keys are in order.
fn is_shared(keys: &[&str], key: &str) -> bool {
    let inside = format!("{key}{BETWEEN}");
    let from = |wanted: &str| keys.partition_point(|other| *other < wanted);

    keys.get(from(key) + 1).is_some_and(|next| *next == key)
        || keys.get(from(&inside)).is_some_and(|next| next.starts_with(&inside))
}

/// Whether a value of an entry can stand in a file.
fn is_plain(value: &Value, deeper: usize) -> bool {
    let Some(deeper) = deeper.checked_sub(1) else {
        return false;
    };

    match value {
        Value::Bool(_) | Value::Int(_) | Value::Text(_) => true,

        Value::Decimal(digits) => {
            digits.parse::<f64>().is_ok_and(f64::is_finite)
                && digits.bytes().all(|byte| byte.is_ascii_digit() || matches!(byte, b'-' | b'.'))
        }

        Value::Secret(parts) => parts.iter().all(is_part),
        Value::List(items) => items.iter().all(|item| is_plain(item, deeper)),

        Value::Map(entries) => {
            let mut seen = HashSet::new();

            entries.iter().all(|(key, value)| seen.insert(key) && is_plain(value, deeper))
        }

        _ => false,
    }
}

fn is_part(part: &Part) -> bool {
    match part {
        Part::Text(_) => true,
        Part::Secret(name) => is_variable(name),
    }
}

/// Whether somebody can write this in a program, as in `my_agent`.
fn is_word(name: &str) -> bool {
    is_name(name)
        && name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn is_taken(name: &str) -> bool {
    KINDS.contains(&name) || PERMISSIONS.iter().any(|(permission, _)| *permission == name)
}

fn is_line(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains(char::is_control)
}
