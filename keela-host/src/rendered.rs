//! Turns what a plugin proposes into the files that an agent reads.

use std::collections::{BTreeMap, BTreeSet};

use keela_target::{Format, Output, Part, Value, record_in};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table};

use crate::{env, yaml};

/// A file with only what one setup needs in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    /// Begins in the folder of a project or a person.
    pub path: String,
    pub text: String,
    pub is_executable: bool,
    /// Whether other things can be in the same file, where the target reads it.
    pub is_shared: bool,
    /// The names of the secrets in it.
    pub secrets: BTreeSet<String>,
}

/// Makes the files, in the order of their paths. `fill` gives the text for the name of a secret.
///
/// The proposal has to be one that the description of its target allows.
pub fn render(outputs: &[Output], fill: impl Fn(&str) -> String) -> Vec<Rendered> {
    let mut files: BTreeMap<&str, Rendered> = BTreeMap::new();
    let mut shared: BTreeMap<&str, (Format, Value)> = BTreeMap::new();

    for output in outputs {
        let path = output.path();

        let mut whole = |text: &str, is_executable, is_shared| {
            let file = Rendered {
                path: path.to_owned(),
                text: text.to_owned(),
                is_executable,
                is_shared,
                secrets: BTreeSet::new(),
            };

            files.insert(path, file);
        };

        match output {
            Output::File { text, is_executable, .. } => whole(text, *is_executable, false),
            Output::Section { text, .. } => whole(&format!("{}\n", text.trim_end()), false, true),

            Output::Entry { format, key, value, .. } => {
                let (_, root) = shared.entry(path).or_insert((*format, Value::Map(Vec::new())));

                *place(root, key) = value.clone();
            }

            Output::Item { format, key, value, .. } => {
                let (_, root) = shared.entry(path).or_insert((*format, Value::Map(Vec::new())));
                let list = place(root, key);

                match list {
                    Value::List(items) => items.push(value.clone()),
                    _ => *list = Value::List(vec![value.clone()]),
                }
            }
        }
    }

    for (path, (format, root)) in shared {
        let mut secrets = BTreeSet::new();

        collect(&root, &mut secrets);

        let text = match format {
            Format::Json => {
                let mut text = String::new();

                write_json(&root, 0, &fill, &mut text);
                text.push('\n');
                text
            }

            Format::Toml => toml(&root, &fill),
            Format::Yaml => yaml::write(&root, &fill),
            Format::Env => env::write(&root, &fill),
        };

        let file = Rendered {
            path: path.to_owned(),
            text,
            is_executable: false,
            is_shared: true,
            secrets,
        };

        files.insert(path, file);
    }

    files.into_values().collect()
}

/// The value that a key leads to. What is missing on the way is made.
fn place<'v>(root: &'v mut Value, key: &[String]) -> &'v mut Value {
    let mut value = root;

    for name in key {
        if let Some(id) = record_in(name) {
            value = record(value, id);
            continue;
        }

        if !matches!(value, Value::Map(_)) {
            *value = Value::Map(Vec::new());
        }

        let Value::Map(entries) = value else { unreachable!("it was made a map") };

        let at = entries.iter().position(|(other, _)| other == name).unwrap_or_else(|| {
            entries.push((name.clone(), Value::Map(Vec::new())));
            entries.len() - 1
        });

        value = &mut entries[at].1;
    }

    value
}

/// The record with an id in a list.
fn record<'v>(list: &'v mut Value, id: &str) -> &'v mut Value {
    if !matches!(list, Value::List(_)) {
        *list = Value::List(Vec::new());
    }

    let Value::List(items) = list else { unreachable!("it was made a list") };

    let named = ("id".to_owned(), Value::Text(id.to_owned()));
    let is_it = |item: &Value| matches!(item, Value::Map(entries) if entries.contains(&named));

    let at = items.iter().position(is_it).unwrap_or_else(|| {
        items.push(Value::Map(vec![named.clone()]));
        items.len() - 1
    });

    &mut items[at]
}

fn collect(value: &Value, secrets: &mut BTreeSet<String>) {
    match value {
        Value::Secret(parts) => secrets.extend(parts.iter().filter_map(|part| match part {
            Part::Secret(name) => Some(name.clone()),
            Part::Text(_) => None,
        })),

        Value::List(items) => items.iter().for_each(|item| collect(item, secrets)),
        Value::Map(entries) => entries.iter().for_each(|(_, value)| collect(value, secrets)),

        _ => {}
    }
}

/// The text of a value that is one in every format.
pub(crate) fn text_of(value: &Value, fill: &(impl Fn(&str) -> String + ?Sized)) -> Option<String> {
    match value {
        Value::Text(text) => Some(text.clone()),

        Value::Secret(parts) => Some(
            parts
                .iter()
                .map(|part| match part {
                    Part::Text(text) => text.clone(),
                    Part::Secret(name) => fill(name),
                })
                .collect(),
        ),

        _ => None,
    }
}

pub(crate) fn write_json(
    value: &Value,
    depth: usize,
    fill: &impl Fn(&str) -> String,
    out: &mut String,
) {
    let quoted = |text: &str| serde_json::Value::from(text).to_string();

    let begin = |out: &mut String, is_first: bool, depth: usize| {
        out.push_str(if is_first { "\n" } else { ",\n" });

        out.push_str(&"  ".repeat(depth));
    };

    match value {
        Value::Bool(yes) => out.push_str(&yes.to_string()),
        Value::Int(number) => out.push_str(&number.to_string()),
        Value::Decimal(digits) => out.push_str(digits),
        Value::List(items) if items.is_empty() => out.push_str("[]"),
        Value::Map(entries) if entries.is_empty() => out.push_str("{}"),

        Value::List(items) => {
            out.push('[');

            for (index, item) in items.iter().enumerate() {
                begin(out, index == 0, depth + 1);
                write_json(item, depth + 1, fill, out);
            }

            out.push('\n');
            out.push_str(&"  ".repeat(depth));
            out.push(']');
        }

        Value::Map(entries) => {
            out.push('{');

            for (index, (key, value)) in entries.iter().enumerate() {
                begin(out, index == 0, depth + 1);
                out.push_str(&quoted(key));
                out.push_str(": ");
                write_json(value, depth + 1, fill, out);
            }

            out.push('\n');
            out.push_str(&"  ".repeat(depth));
            out.push('}');
        }

        value => out.push_str(&quoted(&text_of(value, fill).unwrap_or_default())),
    }
}

fn toml(root: &Value, fill: &impl Fn(&str) -> String) -> String {
    let mut document = DocumentMut::new();

    if let Value::Map(entries) = root {
        *document.as_table_mut() = table(entries, fill);
    }

    document.to_string()
}

pub(crate) fn table(entries: &[(String, Value)], fill: &impl Fn(&str) -> String) -> Table {
    let mut table = Table::new();

    for (key, value) in entries {
        let item = match value {
            Value::Map(inner) => Item::Table(self::table(inner, fill)),

            Value::List(items) if !items.is_empty() && items.iter().all(is_map) => {
                let tables = items.iter().filter_map(|item| match item {
                    Value::Map(inner) => Some(self::table(inner, fill)),
                    _ => None,
                });

                Item::ArrayOfTables(tables.collect::<ArrayOfTables>())
            }

            value => Item::Value(inline(value, fill)),
        };

        table.insert(key, item);
    }

    // Without values of its own, its name says nothing that the ones inside do not say.
    table.set_implicit(!table.is_empty());
    table
}

fn is_map(value: &Value) -> bool {
    matches!(value, Value::Map(_))
}

pub(crate) fn inline(value: &Value, fill: &impl Fn(&str) -> String) -> toml_edit::Value {
    match value {
        Value::Bool(yes) => (*yes).into(),
        Value::Int(number) => (*number).into(),

        // Parsing keeps all digits. Without a point it would be a whole number.
        Value::Decimal(digits) => {
            let digits = if digits.contains('.') { digits.clone() } else { format!("{digits}.0") };

            digits.parse().unwrap_or_else(|_| digits.into())
        }

        Value::List(items) => {
            toml_edit::Value::Array(items.iter().map(|item| inline(item, fill)).collect::<Array>())
        }

        Value::Map(entries) => {
            let entries = entries.iter().map(|(key, value)| (key.as_str(), inline(value, fill)));

            toml_edit::Value::InlineTable(entries.collect::<InlineTable>())
        }

        value => text_of(value, fill).unwrap_or_default().into(),
    }
}
