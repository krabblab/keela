//! Changes one entry in a TOML file, and leaves the rest of it as it is.

use keela_target::Value;
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, TableLike};

use crate::rendered;
use crate::shared::{Edited, SharedError, Tree};

pub(crate) fn whole(value: &Value, fill: &impl Fn(&str) -> String) -> Tree {
    tree(&item("", value, fill))
}

pub(crate) fn find(text: &str, key: &[String]) -> Result<Option<Tree>, SharedError> {
    let document = parse(text)?;
    let mut here = document.as_item();

    for (depth, name) in key.iter().enumerate() {
        match table_like(here, &key[..depth])?.get(name) {
            Some(next) => here = next,
            None => return Ok(None),
        }
    }

    Ok(Some(tree(here)))
}

pub(crate) fn put(
    text: &str,
    key: &[String],
    value: &Value,
    fill: &impl Fn(&str) -> String,
) -> Result<Edited, SharedError> {
    change(text, key, |table, name| {
        let mut new = item(text, value, fill);

        let Some(old) = table.get_mut(name) else {
            table.insert(name, new);

            return Ok(0);
        };

        // Inside of a table on one line, only another one on a line can be.
        if old.is_value() {
            new = Item::Value(inline(text, value, fill));
        }

        // The comments around it are of somebody.
        match (&*old, &mut new) {
            (Item::Table(old), Item::Table(new)) => {
                *new.decor_mut() = old.decor().clone();
                new.set_position(old.position());
            }

            (Item::Value(old), Item::Value(new)) => *new.decor_mut() = old.decor().clone(),

            _ => {}
        }

        *old = new;

        Ok(0)
    })
}

pub(crate) fn add(
    text: &str,
    key: &[String],
    value: &Value,
    fill: &impl Fn(&str) -> String,
) -> Result<Edited, SharedError> {
    change(text, key, |table, name| {
        let new = item(text, value, fill);

        match (table.get_mut(name), new) {
            (Some(Item::ArrayOfTables(tables)), Item::Table(new)) => tables.push(new),

            (Some(Item::Value(toml_edit::Value::Array(items))), _) => {
                let mut new = inline(text, value, fill);
                let last = items.iter().last().and_then(|last| last.decor().prefix());

                if let Some(before) = last.and_then(|before| before.as_str()) {
                    // Its own line, when the others have one. A comment is only for the one behind it.
                    let start = before.rfind('\n').map_or("", |line| &before[line..]);
                    let start = if start.is_empty() { " " } else { start };

                    new.decor_mut().set_prefix(start);
                }

                items.push_formatted(new);
            }

            (Some(_), _) => return Err(SharedError::NoList(key.join("."))),

            (None, Item::Table(new)) => {
                let mut tables = ArrayOfTables::new();

                tables.push(new);
                table.insert(name, Item::ArrayOfTables(tables));

                return Ok(1);
            }

            (None, _) => {
                let list = Value::List(vec![value.clone()]);

                table.insert(name, Item::Value(inline(text, &list, fill)));

                return Ok(1);
            }
        }

        Ok(0)
    })
}

pub(crate) fn remove(text: &str, key: &[String], made: usize) -> Result<String, SharedError> {
    let mut document = parse(text)?;

    if cut(&mut document, key)? {
        tidy(&mut document, key, made)?;
    }

    Ok(written(&document, text))
}

pub(crate) fn take(
    text: &str,
    key: &[String],
    index: usize,
    made: usize,
) -> Result<String, SharedError> {
    let mut document = parse(text)?;
    let mut here = document.as_item_mut();

    for (depth, name) in key.iter().enumerate() {
        match table_like_mut(here, &key[..depth])?.get_mut(name) {
            Some(next) => here = next,
            None => return Ok(text.to_owned()),
        }
    }

    let is_empty = match here {
        Item::ArrayOfTables(tables) if index < tables.len() => {
            tables.remove(index);
            tables.is_empty()
        }

        Item::Value(toml_edit::Value::Array(items)) if index < items.len() => {
            items.remove(index);

            // The first one needs no space before it.
            if index == 0
                && let Some(first) = items.get_mut(0)
                && first.decor().prefix().and_then(|before| before.as_str()) == Some(" ")
            {
                first.decor_mut().set_prefix("");
            }

            items.is_empty()
        }

        _ => return Ok(text.to_owned()),
    };

    if is_empty && made > 0 && cut(&mut document, key)? {
        tidy(&mut document, key, made - 1)?;
    }

    Ok(written(&document, text))
}

/// Goes to the table that has the last name of a key, and makes what is missing on the way. `act` says
/// how much more it made.
fn change(
    text: &str,
    key: &[String],
    act: impl FnOnce(&mut dyn TableLike, &str) -> Result<usize, SharedError>,
) -> Result<Edited, SharedError> {
    let mut document = parse(text)?;

    let Some((last, above)) = key.split_last() else {
        return Err(SharedError::NoTable(String::new()));
    };

    let mut made = 0;
    let mut here = document.as_item_mut();

    for (depth, name) in above.iter().enumerate() {
        let table = table_like_mut(here, &key[..depth])?;

        if !table.contains_key(name) {
            let mut new = Table::new();

            new.set_implicit(true);
            table.insert(name, Item::Table(new));
            made += 1;
        }

        here = table.get_mut(name).expect("it was made when it was missing");
    }

    made += act(table_like_mut(here, above)?, last)?;

    Ok(Edited { text: written(&document, text), made })
}

/// Removes one entry. A comment above it is of somebody, and moves to the end of the file.
fn cut(document: &mut DocumentMut, key: &[String]) -> Result<bool, SharedError> {
    let Some((last, above)) = key.split_last() else { return Ok(false) };

    let mut here = document.as_item_mut();

    for (depth, name) in above.iter().enumerate() {
        match table_like_mut(here, &key[..depth])?.get_mut(name) {
            Some(next) => here = next,
            None => return Ok(false),
        }
    }

    let table = table_like_mut(here, above)?;

    let before = table.key(last).and_then(|key| key.leaf_decor().prefix()?.as_str());
    let mut comment = before.unwrap_or_default().to_owned();

    match table.remove(last) {
        Some(Item::Table(old)) => {
            comment.push_str(old.decor().prefix().and_then(|raw| raw.as_str()).unwrap_or_default());
        }

        Some(_) => {}
        None => return Ok(false),
    }

    if comment.contains('#') {
        let rest = document.trailing().as_str().unwrap_or_default().to_owned();

        document.set_trailing(format!("{comment}{rest}"));
    }

    Ok(true)
}

/// Removes tables that Keela made around an entry when nothing is in them any more.
fn tidy(document: &mut DocumentMut, key: &[String], made: usize) -> Result<(), SharedError> {
    let mut key = key;

    for _ in 0..made {
        let Some((_, above)) = key.split_last() else { break };

        let mut here = document.as_item();

        for (depth, name) in above.iter().enumerate() {
            match table_like(here, &above[..depth])?.get(name) {
                Some(next) => here = next,
                None => return Ok(()),
            }
        }

        if above.is_empty() || !table_like(here, above)?.is_empty() || !cut(document, above)? {
            break;
        }

        key = above;
    }

    Ok(())
}

/// A value as an entry of the file `text`.
fn item(text: &str, value: &Value, fill: &impl Fn(&str) -> String) -> Item {
    let mut item = match value {
        Value::Map(entries) => Item::Table(rendered::table(entries, fill)),
        value => Item::Value(rendered::inline(value, fill)),
    };

    if is_windows(text) {
        all_on_one_line(&mut item);
    }

    item
}

/// The same inside of a list or a table that is on one line.
fn inline(text: &str, value: &Value, fill: &impl Fn(&str) -> String) -> toml_edit::Value {
    let mut value = rendered::inline(value, fill);

    if is_windows(text) {
        on_one_line(&mut value);
    }

    value
}

fn table_like<'i>(item: &'i Item, key: &[String]) -> Result<&'i dyn TableLike, SharedError> {
    item.as_table_like().ok_or_else(|| SharedError::NoTable(key.join(".")))
}

fn table_like_mut<'i>(
    item: &'i mut Item,
    key: &[String],
) -> Result<&'i mut dyn TableLike, SharedError> {
    item.as_table_like_mut().ok_or_else(|| SharedError::NoTable(key.join(".")))
}

fn tree(item: &Item) -> Tree {
    let map = |table: &dyn TableLike| {
        Tree::Map(table.iter().map(|(key, item)| (key.to_owned(), tree(item))).collect())
    };

    match item {
        Item::None => Tree::Map(Vec::new()),
        Item::Table(table) => map(table),
        Item::ArrayOfTables(tables) => Tree::List(tables.iter().map(|table| map(table)).collect()),
        Item::Value(value) => of_value(value),
    }
}

fn of_value(value: &toml_edit::Value) -> Tree {
    match value {
        toml_edit::Value::String(text) => Tree::Text(text.value().clone()),
        toml_edit::Value::Integer(number) => Tree::Plain(number.value().to_string()),
        toml_edit::Value::Boolean(yes) => Tree::Plain(yes.value().to_string()),
        toml_edit::Value::Datetime(time) => Tree::Plain(time.value().to_string()),

        // In its own digits, because a number of the machine can lose some.
        toml_edit::Value::Float(number) => Tree::Plain(number.display_repr().into_owned()),

        toml_edit::Value::Array(items) => Tree::List(items.iter().map(of_value).collect()),

        toml_edit::Value::InlineTable(table) => {
            let entries = table.iter().map(|(key, value)| (key.to_owned(), of_value(value)));

            Tree::Map(entries.collect())
        }
    }
}

fn parse(text: &str) -> Result<DocumentMut, SharedError> {
    text.parse().map_err(|error: toml_edit::TomlError| {
        let before = &text[..error.span().map_or(0, |span| span.start.min(text.len()))];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().unwrap_or_default().chars().count() + 1;

        // The whole message shows the line, which can have a secret.
        let what = error.message().lines().next().unwrap_or_default().to_owned();

        SharedError::Broken { line, column, what }
    })
}

/// The text of a document. Each line before and after the change ends as it did, which the library
/// does not keep.
fn written(document: &DocumentMut, before: &str) -> String {
    let text = document.to_string().replace("\r\n", "\n");

    if !before.contains("\r\n") {
        return text;
    }

    let old: Vec<_> = before.split_inclusive('\n').collect();
    let new: Vec<_> = text.split_inclusive('\n').collect();
    let is_same = |(old, new): &(&&str, &&str)| old.replace("\r\n", "\n") == **new;

    let start = old.iter().zip(&new).take_while(is_same).count();
    let most = old.len().min(new.len()) - start;
    let end = old.iter().rev().zip(new.iter().rev()).take(most).take_while(is_same).count();

    let line = if is_windows(before) { "\r\n" } else { "\n" };

    let middle = new[start..new.len() - end].concat().replace('\n', line);

    [&old[..start].concat(), &middle, &old[old.len() - end..].concat()].map(String::as_str).concat()
}

/// Whether every line ends as on Windows. With both ways in one file, each line keeps its own.
fn is_windows(text: &str) -> bool {
    let lines = text.matches('\n').count();

    lines > 0 && text.matches("\r\n").count() == lines
}

/// Writes each text on one line. The ends of lines inside of a text would become others with the file.
fn on_one_line(value: &mut toml_edit::Value) {
    match value {
        toml_edit::Value::String(text) if text.value().contains('\n') => {
            let quoted = serde_json::Value::from(text.value().as_str()).to_string();

            // JSON and TOML quote alike, except for this one.
            if let Ok(plain) = quoted.replace('\u{7f}', "\\u007f").parse() {
                *value = plain;
            }
        }

        toml_edit::Value::Array(items) => items.iter_mut().for_each(on_one_line),

        toml_edit::Value::InlineTable(table) => {
            table.iter_mut().for_each(|(_, value)| on_one_line(value));
        }

        _ => {}
    }
}

fn all_on_one_line(item: &mut Item) {
    match item {
        Item::Value(value) => on_one_line(value),
        Item::Table(table) => table.iter_mut().for_each(|(_, item)| all_on_one_line(item)),

        Item::ArrayOfTables(tables) => {
            tables.iter_mut().flat_map(Table::iter_mut).for_each(|(_, item)| all_on_one_line(item));
        }

        Item::None => {}
    }
}
