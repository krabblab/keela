//! Files in TOML, as values.

use toml_edit::{DocumentMut, Item, Value as Toml};

use crate::setup::Value;

/// Reads a file. `target` is what people call the agent that it is for.
///
/// # Errors
///
/// Fails for what is no TOML, and tells it without anything from the file.
pub fn read(text: &str, target: &str) -> Result<Value, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);

    let document: DocumentMut = text.parse().map_err(|error: toml_edit::TomlError| {
        let begin = error.span().map_or(0, |span| span.start);
        let before = text.as_bytes().iter().take(begin);
        let line = before.filter(|byte| **byte == b'\n').count() + 1;

        format!("it is no TOML, so {target} cannot read it either: line {line}")
    })?;

    let entries =
        document.iter().filter_map(|(key, item)| Some((key.to_owned(), value_of(item)?))).collect();

    Ok(Value::Map(entries))
}

fn value_of(item: &Item) -> Option<Value> {
    let entries = |table: &dyn toml_edit::TableLike| {
        table.iter().filter_map(|(key, item)| Some((key.to_owned(), value_of(item)?))).collect()
    };

    Some(match item {
        Item::None => return None,
        Item::Table(table) => Value::Map(entries(table)),
        Item::Value(Toml::InlineTable(table)) => Value::Map(entries(table)),
        Item::Value(value) => simple(value),

        Item::ArrayOfTables(tables) => {
            Value::List(tables.iter().map(|table| Value::Map(entries(table))).collect())
        }
    })
}

fn simple(value: &Toml) -> Value {
    match value {
        Toml::String(text) => Value::Text(text.value().clone()),
        Toml::Integer(number) => Value::Int(*number.value()),
        Toml::Boolean(yes) => Value::Bool(*yes.value()),
        // No setting takes one of these, and both only have to be named.
        Toml::Float(number) => Value::Decimal(number.value().to_string()),
        Toml::Datetime(date) => Value::Decimal(date.value().to_string()),

        Toml::Array(items) => {
            let item = |item: &Toml| value_of(&Item::Value(item.clone()));

            Value::List(items.iter().filter_map(item).collect())
        }

        Toml::InlineTable(_) => Value::Map(Vec::new()),
    }
}

/// A whole file with some texts.
pub fn write(entries: &[(&str, &str)]) -> String {
    let mut document = DocumentMut::new();

    for (key, text) in entries {
        document.insert(key, toml_edit::value(*text));
    }

    document.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::values::{get, text};

    const NAME: &str = "Desk";

    #[test]
    fn a_file_is_read_with_all_ways_to_write_a_table() {
        let found = read(
            "\u{feff}a.b = 'x' # why\nlist = [1, { c = true }]\nat = 1979-05-27\n[d]\ne = 1.5\n[[f]]\ng = 1\n",
            NAME,
        )
        .unwrap();

        assert_eq!(get(get(&found, "a").unwrap(), "b"), Some(&text("x")));
        assert_eq!(get(get(&found, "d").unwrap(), "e"), Some(&Value::Decimal("1.5".to_owned())));

        assert_eq!(
            get(&found, "list"),
            Some(&Value::List(vec![
                Value::Int(1),
                Value::Map(vec![("c".to_owned(), Value::Bool(true))])
            ]))
        );

        assert_eq!(
            get(&found, "f"),
            Some(&Value::List(vec![Value::Map(vec![("g".to_owned(), Value::Int(1))])]))
        );
    }

    #[test]
    fn a_broken_file_is_told_by_its_line() {
        let wanted = "it is no TOML, so Desk cannot read it either: line 2";

        assert_eq!(read("a = 1\nb = \n", NAME).unwrap_err(), wanted);
        assert_eq!(read("a = 1\na = 2\n", NAME).unwrap_err(), wanted);

        // One that is very deep must not end the plugin.
        let deep = format!("a = {}", "[".repeat(100_000));

        assert!(read(&deep, NAME).unwrap_err().starts_with("it is no TOML"));

        let deep = format!("{}a = 1", "a.".repeat(100_000));

        assert!(read(&deep, NAME).unwrap_err().starts_with("it is no TOML"));
    }

    #[test]
    fn a_text_is_the_same_when_it_is_read_again() {
        for one in ["plain", "a\nb\n", "\"\"\"", "'''\n\\ \"", "", "\u{202e}x\u{0}", "\r\n"] {
            let file = write(&[("name", "a"), ("text", one)]);

            assert_eq!(get(&read(&file, NAME).unwrap(), "text"), Some(&text(one)), "{file}");
        }
    }
}
