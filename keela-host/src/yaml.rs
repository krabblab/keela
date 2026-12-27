//! Changes one entry in a YAML file, and leaves every other byte of it as it is.
//!
//! What Keela adds has each part on a line of its own and every text in quotes, so no version of YAML takes one for
//! something else.

use std::ops::Range;

use keela_target::Value;
use keela_target::yaml::{Kind, Layout, Node, Part, Wrong, meaning, parse};

use crate::layout::{self, Style};
use crate::rendered::text_of;
use crate::shared::{SharedError, Tree};

/// How much further in a value is than its name.
const STEP: usize = 2;

type Fill<'f> = &'f dyn Fn(&str) -> String;

/// Reads the whole file. One without any value is an empty map.
pub(crate) fn tree(text: &str) -> Result<Tree, SharedError> {
    Ok(root(text)?.map_or_else(|| Tree::Map(Vec::new()), |root| tree_of(&root)))
}

/// What a value will be in a file.
pub(crate) fn whole(value: &Value, fill: Fill) -> Tree {
    match value {
        Value::List(items) => Tree::List(items.iter().map(|item| whole(item, fill)).collect()),

        Value::Map(entries) => Tree::Map(
            entries.iter().map(|(key, value)| (key.clone(), whole(value, fill))).collect(),
        ),

        value => match text_of(value, fill) {
            Some(text) => Tree::Text(text),
            None => tree_of(&Node { span: 0..0, kind: meaning(&plain(value)) }),
        },
    }
}

/// A file with only this in it.
pub(crate) fn write(root: &Value, fill: Fill) -> String {
    match lines(root, fill) {
        Written::Here(text) => format!("{text}\n"),
        Written::Below(lines) => lines.iter().map(|line| format!("{line}\n")).collect(),
    }
}

/// Puts a value at a key.
pub(crate) fn put(
    text: &str,
    key: &[String],
    value: &Value,
    fill: Fill,
) -> Result<String, SharedError> {
    let root = root(text)?;
    let place = Place::of(root.as_ref(), key)?;

    match place.rest {
        [] => Ok(place.replace(text, value, fill)),
        rest => Ok(place.insert(text, rest, value, fill)),
    }
}

/// Adds an item at the end of the list at a key.
pub(crate) fn add(
    text: &str,
    key: &[String],
    value: &Value,
    fill: Fill,
) -> Result<String, SharedError> {
    let root = root(text)?;
    let place = Place::of(root.as_ref(), key)?;
    let list = Value::List(vec![value.clone()]);

    if !place.rest.is_empty() {
        return Ok(place.insert(text, place.rest, &list, fill));
    }

    match place.node {
        Some(Node { kind: Kind::List(Layout::Lines(column), parts), .. }) => {
            let Written::Below(lines) = lines(&list, fill) else { return Ok(text.to_owned()) };

            Ok(below(text, parts, *column, &lines))
        }

        Some(node @ Node { kind: Kind::List(_, parts), .. }) if !is_empty(text, node) => {
            Ok(within(text, node, parts, &in_brackets(value, fill)))
        }

        Some(Node { kind: Kind::List(..), .. }) => Ok(place.replace(text, &list, fill)),
        _ => Err(SharedError::NoList(key.join("."))),
    }
}

/// Takes away the entry at a key.
pub(crate) fn remove(text: &str, key: &[String]) -> Result<String, SharedError> {
    let Some((last, above)) = key.split_last() else { return Ok(text.to_owned()) };

    let root = root(text)?;
    let place = Place::of(root.as_ref(), above)?;

    match place.node {
        Some(Node { kind: Kind::Map(layout, parts), .. }) if place.rest.is_empty() => {
            let index = parts.iter().position(|part| part.is_named(last));

            Ok(index.map_or_else(
                || text.to_owned(),
                |index| place.without(text, *layout, parts, index, "{}"),
            ))
        }

        _ => Ok(text.to_owned()),
    }
}

/// Takes one item out of the list at a key.
pub(crate) fn take(text: &str, key: &[String], index: usize) -> Result<String, SharedError> {
    let root = root(text)?;
    let place = Place::of(root.as_ref(), key)?;

    match place.node {
        Some(Node { kind: Kind::List(layout, parts), .. }) if index < parts.len() => {
            Ok(place.without(text, *layout, parts, index, "[]"))
        }

        _ => Ok(text.to_owned()),
    }
}

/// Whether the map or list at a key has nothing in it, also no comment.
pub(crate) fn is_bare(text: &str, key: &[String]) -> Result<bool, SharedError> {
    let Some(root) = root(text)? else {
        return Ok(key.is_empty() && text.trim_start_matches('\u{feff}').trim().is_empty());
    };

    let place = Place::of(Some(&root), key)?;

    let (Some(node), [], Some(name)) = (place.node, place.rest, place.name) else {
        return Ok(false);
    };

    if place.is_in_brackets {
        return Ok(is_empty(text, node));
    }

    let column = column(text, name.head.start);
    let end = line_end(text, node.span.end);

    // A comment further in than the name is about what is in there.
    let next = text[end..].lines().find(|line| !line.trim().is_empty()).unwrap_or_default();
    let is_noted =
        next.trim_start().starts_with('#') && next.len() - next.trim_start().len() > column;

    Ok(is_empty(text, node) && text[node.span.end..end].trim().is_empty() && !is_noted)
}

/// Whether nothing is in a map or a list, also no comment.
fn is_empty(text: &str, node: &Node) -> bool {
    match &node.kind {
        Kind::Map(_, parts) | Kind::List(_, parts) => {
            let inside = text[node.span.clone()].trim_matches(['{', '}', '[', ']']);

            parts.is_empty() && inside.trim().is_empty()
        }

        Kind::Text(_) | Kind::Plain(_) => false,
    }
}

fn root(text: &str) -> Result<Option<Node>, SharedError> {
    parse(text).map_err(|Wrong { at, what }| SharedError::broken(text, at, what))
}

fn tree_of(node: &Node) -> Tree {
    match &node.kind {
        Kind::Text(text) => Tree::Text(text.clone()),

        // Programs that write YAML do not keep the zeros at the end of 1.50.
        Kind::Plain(word) if word.contains('.') && !word[1..].contains(['e', 'E', ':', '-']) => {
            let short = word.trim_end_matches('0').trim_end_matches('.');

            Tree::Plain(if short.is_empty() { "0" } else { short }.to_owned())
        }

        Kind::Plain(word) => Tree::Plain(word.clone()),
        Kind::List(_, parts) => Tree::List(parts.iter().map(|part| tree_of(&part.value)).collect()),

        Kind::Map(_, parts) => {
            // A name that is no text is not the one that a setup can have.
            let name = |part: &Part| match part.is_text {
                true => part.key.clone(),
                false => format!("\u{1}{}", part.key),
            };

            Tree::Map(parts.iter().map(|part| (name(part), tree_of(&part.value))).collect())
        }
    }
}

/// How far a key leads in a file.
struct Place<'n, 'k> {
    /// The entry that the value belongs to. The top of the file has none.
    name: Option<&'n Part>,
    node: Option<&'n Node>,
    /// Whether what is around it is in brackets, so that it cannot have lines of its own.
    is_in_brackets: bool,
    /// The names that are not there.
    rest: &'k [String],
}

impl<'n, 'k> Place<'n, 'k> {
    fn of(root: Option<&'n Node>, key: &'k [String]) -> Result<Self, SharedError> {
        let mut place = Self { name: None, node: root, is_in_brackets: false, rest: key };

        for (depth, name) in key.iter().enumerate() {
            let Some(node) = place.node else { break };

            let Kind::Map(layout, parts) = &node.kind else {
                return Err(SharedError::NoTable(key[..depth].join(".")));
            };

            let Some(part) = parts.iter().find(|part| part.is_named(name)) else { break };

            place = Self {
                name: Some(part),
                node: Some(&part.value),
                is_in_brackets: *layout == Layout::Brackets,
                rest: &key[depth + 1..],
            };
        }

        Ok(place)
    }

    /// The file with another value here.
    fn replace(&self, text: &str, value: &Value, fill: Fill) -> String {
        let (Some(name), Some(node)) = (self.name, self.node) else {
            let span = self.node.map_or(text.len()..text.len(), |node| node.span.clone());
            let new = write(value, fill);

            return spliced(text, span, new.trim_end());
        };

        if self.is_in_brackets {
            let gap = if node.span.start == name.head.end { " " } else { "" };

            return spliced(text, node.span.clone(), &format!("{gap}{}", in_brackets(value, fill)));
        }

        let style = Style::of(text);
        let end = line_end(text, node.span.end);
        let is_beside = !text[name.head.end..node.span.start].contains('\n');

        // The comment beside a name stays, and one inside of what goes away does not.
        let (old, beside) = if is_beside {
            let line = &text[node.span.end..end];

            (name.head.end..node.span.end + line.trim_end().len(), line)
        } else {
            let line = &text[name.head.end..line_end(text, name.head.end)];

            (name.head.end..node.span.end + text[node.span.end..end].trim_end().len(), line)
        };

        let beside = match beside.trim() {
            "" => String::new(),
            comment => format!("  {comment}"),
        };

        let new = match lines(value, fill) {
            Written::Here(value) => format!(" {value}{beside}"),

            Written::Below(lines) => {
                let indent = " ".repeat(column(text, name.head.start) + STEP);
                let lines = lines.iter().map(|line| format!("{}{indent}{line}", style.line));

                format!("{beside}{}", lines.collect::<String>())
            }
        };

        spliced(text, old, &new)
    }

    /// The file with one more entry here, and with the names that lead to it.
    fn insert(&self, text: &str, names: &[String], value: &Value, fill: Fill) -> String {
        let Some((first, names)) = names.split_first() else { return text.to_owned() };

        let inside = names
            .iter()
            .rev()
            .fold(value.clone(), |inside, name| Value::Map(vec![(name.clone(), inside)]));

        let beside = format!("{}: {}", name(first), in_brackets(&inside, fill));
        let whole = Value::Map(vec![(first.clone(), inside)]);

        let Some(node) = self.node else {
            let Written::Below(lines) = lines(&whole, fill) else { return text.to_owned() };

            return appended(text, &lines);
        };

        let Kind::Map(layout, parts) = &node.kind else { return text.to_owned() };

        match layout {
            _ if is_empty(text, node) => self.replace(text, &whole, fill),
            Layout::Brackets => within(text, node, parts, &beside),

            Layout::Lines(column) => {
                let Written::Below(lines) = lines(&whole, fill) else { return text.to_owned() };

                // At the top, everything behind the last entry can be about it.
                if self.name.is_none() && *column == 0 {
                    appended(text, &lines)
                } else {
                    below(text, parts, *column, &lines)
                }
            }

            Layout::Nothing => text.to_owned(),
        }
    }

    /// The file without one of the parts here. `empty` is what stays when it was the only one.
    fn without(
        &self,
        text: &str,
        layout: Layout,
        parts: &[Part],
        index: usize,
        empty: &str,
    ) -> String {
        let part = &parts[index];

        if layout == Layout::Brackets {
            return layout::without(text, &bracketed(parts), index);
        }

        let lines = line_start(text, part.head.start)..line_end(text, part.value.span.end);

        // Somebody can have written a comment beside it.
        let comment = match text[part.value.span.end..lines.end].trim() {
            "" => String::new(),

            comment => {
                let indent = " ".repeat(column(text, part.head.start));

                format!("{indent}{comment}{}", Style::of(text).line)
            }
        };

        let (before, after) = match self.name {
            Some(name) if parts.len() == 1 => {
                let (head, rest) = text[..lines.start].split_at(name.head.end);

                (format!("{head} {empty}{rest}{comment}"), &text[lines.end..])
            }

            _ => (format!("{}{comment}", &text[..lines.start]), &text[lines.end..]),
        };

        // The last line of the file had no end, and now this one has none.
        let is_open = after.is_empty() && !text.ends_with('\n');
        let before = if is_open { without_end(&before) } else { &before };

        format!("{before}{after}")
    }
}

fn without_end(text: &str) -> &str {
    text.strip_suffix("\r\n").or_else(|| text.strip_suffix('\n')).unwrap_or(text)
}

fn spliced(text: &str, span: Range<usize>, new: &str) -> String {
    format!("{}{new}{}", &text[..span.start], &text[span.end..])
}

/// Lines behind everything in the file.
fn appended(text: &str, lines: &[String]) -> String {
    let line = Style::of(text).line;
    let is_open = !text.trim_start_matches('\u{feff}').is_empty() && !text.ends_with('\n');

    if is_open {
        let lines = lines.iter().map(|one| format!("{line}{one}"));

        format!("{text}{}", lines.collect::<String>())
    } else {
        format!("{text}{}", lines.iter().map(|one| format!("{one}{line}")).collect::<String>())
    }
}

/// Lines behind the last part of a map or a list.
fn below(text: &str, parts: &[Part], column: usize, lines: &[String]) -> String {
    let end = parts.last().map_or(text.len(), |part| line_end(text, part.value.span.end));
    let indent = " ".repeat(column);
    let lines: Vec<_> = lines.iter().map(|line| format!("{indent}{line}")).collect();

    format!("{}{}", appended(&text[..end], &lines), &text[end..])
}

/// One more part behind the others in brackets.
fn within(text: &str, node: &Node, parts: &[Part], part: &str) -> String {
    let around = layout::Node { span: node.span.clone(), kind: layout::Kind::Plain };

    layout::insert(text, &around, &bracketed(parts), part, &Style::of(text))
}

/// Brackets are laid out as in JSON.
fn bracketed(parts: &[Part]) -> Vec<layout::Part> {
    let part = |part: &Part| layout::Part {
        key: part.key.clone(),
        span: part.head.start..part.value.span.end,
        value: layout::Node { span: part.value.span.clone(), kind: layout::Kind::Plain },
        comma: part.comma,
    };

    parts.iter().map(part).collect()
}

fn line_start(text: &str, place: usize) -> usize {
    match text[..place].rfind('\n') {
        Some(end) => end + 1,
        None if text.starts_with('\u{feff}') => 3,
        None => 0,
    }
}

/// Where the next line begins.
fn line_end(text: &str, place: usize) -> usize {
    text[place..].find('\n').map_or(text.len(), |end| place + end + 1)
}

fn column(text: &str, place: usize) -> usize {
    text[line_start(text, place)..place].trim_start_matches('\u{feff}').len()
}

enum Written {
    /// Beside its name.
    Here(String),
    /// On the lines below its name.
    Below(Vec<String>),
}

fn lines(value: &Value, fill: Fill) -> Written {
    let entry = |head: String, value: &Value, all: &mut Vec<String>| match lines(value, fill) {
        Written::Here(value) => all.push(format!("{head} {value}")),

        Written::Below(inner) => {
            all.push(head);
            all.extend(inner.iter().map(|line| format!("{:STEP$}{line}", "")));
        }
    };

    match value {
        Value::Map(entries) if !entries.is_empty() => {
            let mut all = Vec::new();

            for (key, value) in entries {
                entry(format!("{}:", name(key)), value, &mut all);
            }

            Written::Below(all)
        }

        Value::List(items) if !items.is_empty() => {
            let mut all = Vec::new();

            for item in items {
                match lines(item, fill) {
                    Written::Here(item) => all.push(format!("- {item}")),

                    Written::Below(inner) => {
                        let heads = std::iter::once("- ").chain(std::iter::repeat("  "));

                        all.extend(heads.zip(inner).map(|(head, line)| format!("{head}{line}")));
                    }
                }
            }

            Written::Below(all)
        }

        value => Written::Here(in_brackets(value, fill)),
    }
}

/// A value on one line.
fn in_brackets(value: &Value, fill: Fill) -> String {
    let joined = |parts: Vec<String>| parts.join(", ");

    match value {
        Value::List(items) => {
            format!("[{}]", joined(items.iter().map(|item| in_brackets(item, fill)).collect()))
        }

        Value::Map(entries) if entries.is_empty() => "{}".to_owned(),

        Value::Map(entries) => {
            let entry = |(key, value): &(String, Value)| {
                format!("{}: {}", name(key), in_brackets(value, fill))
            };

            format!("{{{}}}", joined(entries.iter().map(entry).collect()))
        }

        value => text_of(value, fill).map_or_else(|| plain(value), |text| quoted(&text)),
    }
}

fn plain(value: &Value) -> String {
    match value {
        Value::Bool(yes) => yes.to_string(),
        Value::Int(number) => number.to_string(),
        Value::Decimal(digits) => digits.clone(),
        _ => String::new(),
    }
}

/// A name without quotes, when it means itself like that.
fn name(key: &str) -> String {
    let is_simple = key.starts_with(|letter: char| letter.is_ascii_alphabetic() || letter == '_')
        && key.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        && matches!(meaning(key), Kind::Text(_));

    if is_simple { key.to_owned() } else { quoted(key) }
}

/// A text as JSON has it, which YAML reads, too, except for some letters that no file in it can have.
fn quoted(text: &str) -> String {
    let mut whole = String::new();

    for letter in serde_json::Value::from(text).to_string().chars() {
        match letter {
            '\u{7f}'..='\u{9f}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{feff}'
            | '\u{fffe}'

            | '\u{ffff}' => {
                whole.push_str(&format!("\\u{:04x}", u32::from(letter)));
            }

            letter => whole.push(letter),
        }
    }

    whole
}
