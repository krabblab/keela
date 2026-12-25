//! Changes one entry in a TOML file, and leaves every other byte of it as it is.
//!
//! `toml_edit` says whether a file is TOML and what it means. It would also write a changed one, but not
//! with the same comments, order, and ends of lines. So the places come from here.

use std::ops::Range;

use keela_target::Value;
use toml_edit::{DocumentMut, Item, Key, Table, TableLike};

use crate::layout::{BLANKS, Kind, Node, Part, Style, at, insert, without};
use crate::rendered;
use crate::shared::{SharedError, Tree};

/// A table that begins, or a key with its value.
struct Statement {
    /// Without the spaces and the comment around it.
    span: Range<usize>,
    /// The table that it is in. A table is in itself.
    table: Vec<String>,
    /// The whole key, from the top of the file.
    key: Vec<String>,
    what: What,
}

enum What {
    Table,
    /// One more item of a list of tables.
    Item,
    Value(Node),
}

/// What to write in the place of a part of the text.
type Edit = (Range<usize>, String);

pub(crate) fn tree(text: &str) -> Result<Tree, SharedError> {
    Ok(tree_of(parse(text)?.as_item()))
}

/// What a value will be in a file.
pub(crate) fn whole(value: &Value, fill: &impl Fn(&str) -> String) -> Tree {
    match value {
        Value::Map(entries) => tree_of(&Item::Table(rendered::table(entries, fill))),
        value => of_value(&rendered::inline(value, fill)),
    }
}

/// Ways to put a value at a key, the best one first. Which of them is right depends on how the tables
/// around it are written, so the caller takes the first that says what it should.
pub(crate) fn put(
    text: &str,
    key: &[String],
    value: &Value,
    fill: &impl Fn(&str) -> String,
) -> Result<Vec<String>, SharedError> {
    let statements = statements(text)?;
    let old: Vec<_> = statements.iter().filter(|one| one.key.starts_with(key)).collect();
    let is_table = matches!(value, Value::Map(_));

    let Some((first, rest)) = old.split_first() else {
        return within(text, &statements, key, value, fill);
    };

    let mut edits: Vec<Edit> = Vec::new();

    match &first.what {
        // Only the value, so a comment behind it stays.
        What::Value(node) if first.key == key => {
            edits.push((node.span.clone(), inline(value, fill)));
        }

        What::Value(_) => {
            let name = dotted(&key[first.table.len()..]);

            edits.push((first.span.clone(), format!("{name} = {}", inline(value, fill))));
        }

        What::Table if is_table && first.key == key => {
            let block = block(text, key, value, fill);
            let head = format!("[{}]", dotted(key));
            let body =
                block.strip_prefix(&head).map_or(&*block, |body| body.trim_start_matches(BLANKS));
            let end = line_end(text, first.span.end);
            let gap = if text[..end].ends_with('\n') { "" } else { line_of(text) };

            edits.push((end..end, format!("{gap}{body}")));
        }

        What::Table if is_table => {
            edits.push((first.span.clone(), block(text, key, value, fill).trim_end().to_owned()));
        }

        // One kind of thing in the place of another.
        What::Table | What::Item => {
            let text = cut(text, &old);

            return fresh(&text, &self::statements(&text)?, key, value, fill);
        }
    }

    edits.extend(gone(text, rest).into_iter().map(|range| (range, String::new())));

    Ok(vec![edited(text, edits)])
}

/// Ways to add an item to the list at a key.
pub(crate) fn add(
    text: &str,
    key: &[String],
    value: &Value,
    fill: &impl Fn(&str) -> String,
) -> Result<Vec<String>, SharedError> {
    let statements = statements(text)?;
    let last = statements.iter().rfind(|one| one.key.starts_with(key));

    if let Some(last) = last
        && statements.iter().any(|one| matches!(one.what, What::Item) && one.key == key)
    {
        if !matches!(value, Value::Map(_)) {
            return Err(SharedError::OnlyTables(key.join(".")));
        }

        let line = line_of(text);
        let end = behind_comments(text, line_end(text, last.span.end));
        let is_tight = !text[end..].is_empty() && !text[end..].starts_with(['\r', '\n']);

        let gap = match text[..end].ends_with('\n') {
            // An empty line only where there is one after it, too.
            true if is_tight => String::new(),
            true => line.to_owned(),
            false => line.repeat(2),
        };

        let block = block(text, key, &Value::List(vec![value.clone()]), fill);

        return Ok(vec![edited(text, vec![(end..end, format!("{gap}{block}"))])]);
    }

    match node(&statements, key)? {
        Some(node) => match &node.kind {
            Kind::Array(items) => {
                Ok(vec![insert(text, node, items, &inline(value, fill), &style(text))])
            }

            _ => Err(SharedError::NoList(key.join("."))),
        },

        None if last.is_some() => Err(SharedError::NoList(key.join("."))),
        None => within(text, &statements, key, &Value::List(vec![value.clone()]), fill),
    }
}

pub(crate) fn remove(text: &str, key: &[String]) -> Result<String, SharedError> {
    let statements = statements(text)?;
    let old: Vec<_> = statements.iter().filter(|one| one.key.starts_with(key)).collect();

    if !old.is_empty() {
        return Ok(cut(text, &old));
    }

    let Some((last, above)) = key.split_last() else { return Ok(text.to_owned()) };

    match node(&statements, above)? {
        Some(Node { kind: Kind::Object(entries), .. }) => {
            let index = entries.iter().position(|entry| entry.key == *last);

            Ok(index.map_or_else(|| text.to_owned(), |index| without(text, entries, index)))
        }

        _ => Ok(text.to_owned()),
    }
}

pub(crate) fn take(text: &str, key: &[String], index: usize) -> Result<String, SharedError> {
    let statements = statements(text)?;

    match node(&statements, key)? {
        Some(Node { kind: Kind::Array(items), .. }) if index < items.len() => {
            return Ok(without(text, items, index));
        }

        Some(_) => return Ok(text.to_owned()),

        None => {}
    }

    let is_item = |one: &&Statement| matches!(one.what, What::Item) && one.key == key;
    let mut before = 0;

    // What is below an item comes after it, and before the next one.
    let old: Vec<_> = statements
        .iter()
        .filter(|one| {
            before += usize::from(is_item(one));
            before == index + 1 && one.key.starts_with(key)
        })
        .collect();

    Ok(cut(text, &old))
}

/// Whether the table or list at a key has nothing in it, also no comment. One that is only there
/// through what is in it is never there without that.
pub(crate) fn is_bare(text: &str, key: &[String]) -> Result<bool, SharedError> {
    let statements = statements(text)?;

    if key.is_empty() {
        return Ok(statements.is_empty() && text.trim_matches(BLANKS).is_empty());
    }

    if let Some(node) = node(&statements, key)? {
        return Ok(node.is_bare(text));
    }

    let mut inside = statements.iter().filter(|one| one.key.starts_with(key));

    Ok(matches!((inside.next(), inside.next()), (Some(Statement { what: What::Table, .. }), None)))
}

/// Puts a new value into a table that is on one line, when there is one on the way, or into the file.
fn within(
    text: &str,
    statements: &[Statement],
    key: &[String],
    value: &Value,
    fill: &impl Fn(&str) -> String,
) -> Result<Vec<String>, SharedError> {
    for depth in (1..=key.len()).rev() {
        let Some(node) = node(statements, &key[..depth])? else { continue };

        if depth == key.len() {
            let mut text = text.to_owned();

            text.replace_range(node.span.clone(), &inline(value, fill));

            return Ok(vec![text]);
        }

        let Kind::Object(entries) = &node.kind else {
            return Err(SharedError::NoTable(key[..depth].join(".")));
        };

        let value = nested(&key[depth + 1..], value);
        let entry = format!("{} = {}", dotted(&key[depth..=depth]), inline(&value, fill));

        return Ok(vec![insert(text, node, entries, &entry, &style(text))]);
    }

    fresh(text, statements, key, value, fill)
}

/// Writes a new entry, as a table of its own at the end, or as a line in the table around it.
fn fresh(
    text: &str,
    statements: &[Statement],
    key: &[String],
    value: &Value,
    fill: &impl Fn(&str) -> String,
) -> Result<Vec<String>, SharedError> {
    let line = line_of(text);

    let gap = match text {
        _ if text.trim_start_matches('\u{feff}').is_empty() => String::new(),
        _ if text.ends_with('\n') => line.to_owned(),
        _ => line.repeat(2),
    };

    let table = format!("{text}{gap}{}", block(text, key, value, fill));

    // The table that is around it, or the top of the file.
    let around = (0..key.len()).rev().find_map(|depth| {
        let is_it = |one: &&Statement| matches!(one.what, What::Table) && one.key == key[..depth];

        statements.iter().find(is_it).map(|one| (depth, Some(one)))
    });

    let (depth, head) = around.unwrap_or((0, None));
    let entry = format!("{} = {}", dotted(&key[depth..]), inline(value, fill));

    let last = statements
        .iter()
        .rfind(|one| matches!(one.what, What::Value(_)) && one.table == key[..depth]);

    let row = match last.or(head) {
        Some(before) => {
            let end = line_end(text, before.span.end);
            let gap = if text[..end].ends_with('\n') { "" } else { line };

            edited(text, vec![(end..end, format!("{gap}{entry}{line}"))])
        }

        None => {
            let start = beginning(text);
            let is_end = start == text.len();
            let above = if is_end { &*gap } else { "" };

            let below = if is_end { "" } else { line };

            edited(text, vec![(start..start, format!("{above}{entry}{line}{below}"))])
        }
    };

    let is_table = match value {
        Value::Map(_) => true,

        Value::List(items) => {
            !items.is_empty() && items.iter().all(|item| matches!(item, Value::Map(_)))
        }

        _ => false,
    };

    // A line of its own is best next to others, and a table everywhere else. A table that is only
    // there through others gets no name of its own, because nobody would take that away again.
    let above = &key[..key.len() - 1];
    let is_near = depth == above.len() || statements.iter().any(|one| one.key.starts_with(above));

    Ok(if is_table || !is_near { vec![table, row] } else { vec![row, table] })
}

/// Where the first value of a file goes. Comments about the whole file stay above it.
fn beginning(text: &str) -> usize {
    let start = if text.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };

    let end = behind_comments(text, start);
    let rest = &text[end..];

    match ["\r\n", "\n"].into_iter().find(|line| rest.starts_with(line)) {
        Some(line) if end > start => end + line.len(),
        _ => end,
    }
}

/// Goes behind the comments from here on, unless they are about what comes next.
fn behind_comments(text: &str, start: usize) -> usize {
    let mut end = start;

    while text[end..].trim_start_matches([' ', '\t']).starts_with('#') {
        end = line_end(text, end);
    }

    let rest = &text[end..];

    if rest.is_empty() || rest.starts_with(['\r', '\n']) { end } else { start }
}

/// The value that a key leads to, when it is in one statement.
fn node<'s>(statements: &'s [Statement], key: &[String]) -> Result<Option<&'s Node>, SharedError> {
    for statement in statements {
        if let What::Value(node) = &statement.what
            && let Some(rest) = key.strip_prefix(statement.key.as_slice())
        {
            return at(node, rest).map_err(|_| SharedError::NoTable(key.join(".")));
        }
    }

    Ok(None)
}

/// A value inside of tables with these names.
fn nested(key: &[String], value: &Value) -> Value {
    key.iter().rev().fold(value.clone(), |inside, name| Value::Map(vec![(name.clone(), inside)]))
}

/// A value as tables, which can stand at the end of a file.
fn block(text: &str, key: &[String], value: &Value, fill: &impl Fn(&str) -> String) -> String {
    let Value::Map(entries) = nested(key, value) else { return String::new() };

    let mut table = rendered::table(&entries, fill);

    // The ends of lines inside of a text would become others with those of the file.
    if line_of(text) == "\r\n" {
        table.iter_mut().for_each(|(_, item)| on_one_line(item));
    }

    let mut document = DocumentMut::new();

    *document.as_table_mut() = table;

    document.to_string().trim_start_matches('\n').replace('\n', line_of(text))
}

/// A value on one line.
fn inline(value: &Value, fill: &impl Fn(&str) -> String) -> String {
    let mut item = Item::Value(rendered::inline(value, fill));

    on_one_line(&mut item);
    item.to_string().trim().to_owned()
}

fn on_one_line(item: &mut Item) {
    match item {
        Item::Value(value) => value_on_one_line(value),
        Item::Table(table) => table.iter_mut().for_each(|(_, item)| on_one_line(item)),

        Item::ArrayOfTables(tables) => {
            tables.iter_mut().flat_map(Table::iter_mut).for_each(|(_, item)| on_one_line(item));
        }

        Item::None => {}
    }
}

fn value_on_one_line(value: &mut toml_edit::Value) {
    match value {
        toml_edit::Value::String(text) if text.value().contains('\n') => {
            let quoted = serde_json::Value::from(text.value().as_str()).to_string();

            // JSON and TOML quote alike, except for this one.
            if let Ok(plain) = quoted.replace('\u{7f}', "\\u007f").parse() {
                *value = plain;
            }
        }

        toml_edit::Value::Array(items) => items.iter_mut().for_each(value_on_one_line),

        toml_edit::Value::InlineTable(table) => {
            table.iter_mut().for_each(|(_, value)| value_on_one_line(value));
        }

        _ => {}
    }
}

fn dotted(key: &[String]) -> String {
    key.iter().map(|name| Key::new(name).to_string()).collect::<Vec<_>>().join(".")
}

fn style(text: &str) -> Style {
    Style { is_short: true, ..Style::of(text) }
}

fn line_of(text: &str) -> &'static str {
    Style::of(text).line
}

/// Where the next line begins.
fn line_end(text: &str, place: usize) -> usize {
    text[place..].find('\n').map_or(text.len(), |end| place + end + 1)
}

fn cut(text: &str, old: &[&Statement]) -> String {
    edited(text, gone(text, old).into_iter().map(|range| (range, String::new())).collect())
}

/// What goes away with statements: also their lines, and the empty lines between them.
fn gone(text: &str, old: &[&Statement]) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = Vec::new();

    for statement in old {
        match ranges.last_mut() {
            Some(last) if text[last.end..statement.span.start].trim_matches(BLANKS).is_empty() => {
                last.end = statement.span.end;
            }

            _ => ranges.push(statement.span.clone()),
        }
    }

    ranges.into_iter().map(|range| with_its_line(text, range)).collect()
}

fn with_its_line(text: &str, range: Range<usize>) -> Range<usize> {
    let before = text[..range.start].trim_end_matches([' ', '\t']);
    let after = text[range.end..].trim_start_matches([' ', '\t']);
    let is_begin = before.is_empty() || before == "\u{feff}" || before.ends_with('\n');

    let line = ["\r\n", "\n", ""].into_iter().find(|line| after.starts_with(line)).unwrap_or("");

    // A comment behind it is of somebody.
    if !is_begin || (line.is_empty() && !after.is_empty()) {
        return range;
    }

    let mut start = before.len();
    let mut end = text.len() - after.len() + line.len();
    let after = &text[end..];

    // One empty line before it and one after it would be one too many.
    let above = ["\r\n", "\n"].into_iter().find(|line| {
        before.strip_suffix(line).is_some_and(|rest| rest.is_empty() || rest.ends_with('\n'))
    });

    let below = ["\r\n", "\n"].into_iter().find(|line| after.starts_with(line));

    match (above, below) {
        (Some(line), _) if after.is_empty() => start -= line.len(),
        (Some(_), Some(line)) => end += line.len(),
        (None, Some(line)) if before.is_empty() || before == "\u{feff}" => end += line.len(),

        _ => {}
    }

    start..end
}

fn edited(text: &str, mut edits: Vec<Edit>) -> String {
    let mut text = text.to_owned();

    // From the end, so that the places before stay right.
    edits.sort_by_key(|(range, _)| range.start);

    for (range, new) in edits.into_iter().rev() {
        text.replace_range(range, &new);
    }

    text
}

fn tree_of(item: &Item) -> Tree {
    let map = |table: &dyn TableLike| {
        Tree::Map(table.iter().map(|(key, item)| (key.to_owned(), tree_of(item))).collect())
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
        let mut place = error.span().map_or(0, |span| span.start.min(text.len()));

        while !text.is_char_boundary(place) {
            place -= 1;
        }

        // The whole message shows the line, which can have a secret.
        let what = error.message().lines().next().unwrap_or_default();

        SharedError::broken(text, place, what)
    })
}

/// Finds the statements of a file that is TOML for certain.
fn statements(text: &str) -> Result<Vec<Statement>, SharedError> {
    parse(text)?;

    let start = if text.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };

    let mut scanner = Scanner { text, at: start };
    let mut found = Vec::new();
    let mut table: Vec<String> = Vec::new();

    loop {
        scanner.skip();

        let start = scanner.at;

        if start == text.len() {
            return Ok(found);
        }

        if !scanner.takes("[") {
            let mut key = table.clone();

            key.extend(scanner.key()?);
            scanner.expect("=")?;

            let value = scanner.value()?;
            let span = start..scanner.at;

            found.push(Statement { span, table: table.clone(), key, what: What::Value(value) });

            continue;
        }

        let is_item = scanner.takes("[");

        table = scanner.key()?;
        scanner.expect(if is_item { "]]" } else { "]" })?;

        found.push(Statement {
            span: start..scanner.at,
            table: table.clone(),
            key: table.clone(),
            what: if is_item { What::Item } else { What::Table },
        });
    }
}

struct Scanner<'t> {
    text: &'t str,
    at: usize,
}

impl Scanner<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    /// Goes behind spaces, ends of lines, and comments.
    fn skip(&mut self) {
        loop {
            let rest = self.rest();

            self.at += rest.len() - rest.trim_start_matches(BLANKS).len();

            if !self.rest().starts_with('#') {
                return;
            }

            self.at = line_end(self.text, self.at);
        }
    }

    fn takes(&mut self, what: &str) -> bool {
        let is_there = self.rest().starts_with(what);

        self.at += if is_there { what.len() } else { 0 };

        is_there
    }

    fn expect(&mut self, what: &str) -> Result<(), SharedError> {
        self.skip();

        if self.takes(what) { Ok(()) } else { Err(self.lost()) }
    }

    fn lost(&self) -> SharedError {
        SharedError::broken(self.text, self.at, "Keela cannot find its way in this line")
    }

    fn key(&mut self) -> Result<Vec<String>, SharedError> {
        let mut key = Vec::new();

        loop {
            self.skip();

            let start = self.at;

            if self.rest().starts_with(['"', '\'']) {
                self.string()?;
            } else {
                let ends = |c: char| !(c.is_alphanumeric() || c == '-' || c == '_');

                self.at += self.rest().find(ends).unwrap_or(self.rest().len());
            }

            let name: Key = self.text[start..self.at].parse().map_err(|_| self.lost())?;

            key.push(name.get().to_owned());
            self.skip();

            if !self.takes(".") {
                return Ok(key);
            }
        }
    }

    fn string(&mut self) -> Result<(), SharedError> {
        let rest = self.rest();
        let quote = &rest[..1];
        let long = quote.repeat(3);
        let is_long = rest.starts_with(&long);
        let end = if is_long { long.as_str() } else { quote };

        let mut at = end.len();

        loop {
            let left = rest.get(at..).filter(|left| !left.is_empty()).ok_or_else(|| self.lost())?;

            if left.starts_with(end) {
                at += end.len();

                // Up to two quotes can be the end of the text itself.
                while is_long && rest[at..].starts_with(quote) {
                    at += 1;
                }

                self.at += at;

                return Ok(());
            }

            let is_escape = quote == "\"" && left.starts_with('\\');

            at += left.chars().take(1 + usize::from(is_escape)).map(char::len_utf8).sum::<usize>();
        }
    }

    fn value(&mut self) -> Result<Node, SharedError> {
        self.skip();

        let start = self.at;

        let kind = match self.rest().chars().next() {
            Some('[') => Kind::Array(self.parts("]")?),
            Some('{') => Kind::Object(self.parts("}")?),

            Some('"' | '\'') => {
                self.string()?;
                Kind::Plain
            }

            _ => {
                let rest = self.rest();
                let end = rest.find([',', ']', '}', '#', '\n', '\r']).unwrap_or(rest.len());

                // A date can have a space in it, so only the last ones are not of the value.
                self.at += rest[..end].trim_end_matches(BLANKS).len();
                Kind::Plain
            }
        };

        Ok(Node { span: start..self.at, kind })
    }

    fn parts(&mut self, close: &str) -> Result<Vec<Part>, SharedError> {
        let mut parts = Vec::new();

        self.at += 1;

        loop {
            self.skip();

            if self.takes(close) {
                return Ok(parts);
            }

            let start = self.at;
            let mut key = Vec::new();

            if close == "}" {
                key = self.key()?;
                self.expect("=")?;
            }

            let value = self.value()?;
            let span = start..self.at;

            // `a.b = 1` in a table on one line has no place for the table `a` alone.
            let key = if let [name] = key.as_slice() { name.clone() } else { key.join("\0") };

            self.skip();

            let comma = self.rest().starts_with(',').then_some(self.at);

            self.at += usize::from(comma.is_some());
            parts.push(Part { key, span, value, comma });

            if comma.is_none() && !self.rest().starts_with(close) {
                return Err(self.lost());
            }
        }
    }
}
