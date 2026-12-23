//! Changes one entry in a JSON file, and leaves every other byte of it as it is.
//!
//! Agents also read files with comments and with a comma after the last entry, so those are fine here.

use std::ops::Range;

use crate::shared::{Edited, SharedError, Tree};

/// Deeper than any configuration, and far from the end of the stack.
const DEEPEST: usize = 64;

struct Node {
    span: Range<usize>,
    kind: Kind,
}

enum Kind {
    Object(Vec<Part>),
    Array(Vec<Part>),
    Text(String),
    /// A number, `true`, `false`, or `null`, which stands in the text as it is.
    Plain,
}

/// An entry of an object, or an item of a list.
struct Part {
    /// Empty for an item.
    key: String,
    /// From the key to the end of the value.
    span: Range<usize>,
    value: Node,
    /// Where the comma behind it is.
    comma: Option<usize>,
}

/// Finds what stands at a key.
pub(crate) fn find(text: &str, key: &[String]) -> Result<Option<Tree>, SharedError> {
    let Some(root) = parse(text)? else { return Ok(None) };

    Ok(at(&root, key)?.map(|node| tree(node, text)))
}

/// A value that Keela wrote itself.
pub(crate) fn whole(text: &str) -> Tree {
    match parse(text) {
        Ok(Some(root)) => tree(&root, text),
        _ => Tree::Plain(text.to_owned()),
    }
}

/// Puts a value at a key, which is written in JSON with two spaces for each step.
pub(crate) fn put(text: &str, key: &[String], value: &str) -> Result<Edited, SharedError> {
    change(text, key, value, |text, node, style| {
        let mut text = text.to_owned();

        text.replace_range(
            node.span.clone(),
            &style.laid_out(value, &style.indent(&text, node.span.start)),
        );

        Ok(text)
    })
}

/// Adds an item at the end of the list at a key.
pub(crate) fn add(text: &str, key: &[String], value: &str) -> Result<Edited, SharedError> {
    let list = format!("[\n  {}\n]", value.replace('\n', "\n  "));
    let mut is_there = false;

    let edited = change(text, key, &list, |text, node, style| {
        is_there = true;

        match &node.kind {
            Kind::Array(items) => Ok(insert(text, node, items, value, style)),
            _ => Err(SharedError::NoList(key.join("."))),
        }
    })?;

    // The list is around it, too.
    Ok(Edited { made: edited.made + usize::from(!is_there), ..edited })
}

/// Takes away the entry at a key, and up to `made` of what is around it once that is empty.
pub(crate) fn remove(text: &str, key: &[String], made: usize) -> Result<String, SharedError> {
    let Some((last, above)) = key.split_last() else {
        return Ok(text.to_owned());
    };

    let Some(root) = parse(text)? else { return Ok(text.to_owned()) };

    let text = match at(&root, above)? {
        Some(Node { kind: Kind::Object(entries), .. }) => {
            match entries.iter().position(|entry| entry.key == *last) {
                Some(index) => without(text, entries, index),
                None => return Ok(text.to_owned()),
            }
        }

        _ => return Ok(text.to_owned()),
    };

    tidy(text, above, made)
}

/// Takes one item out of the list at a key, and up to `made` of what is around it once that is empty.
pub(crate) fn take(
    text: &str,
    key: &[String],
    index: usize,
    made: usize,
) -> Result<String, SharedError> {
    let Some(root) = parse(text)? else { return Ok(text.to_owned()) };

    match at(&root, key)? {
        Some(Node { kind: Kind::Array(items), .. }) if index < items.len() => {
            tidy(without(text, items, index), key, made)
        }

        _ => Ok(text.to_owned()),
    }
}

/// Removes what Keela made around an entry when nothing is in it any more.
fn tidy(text: String, key: &[String], made: usize) -> Result<String, SharedError> {
    if made == 0 || key.is_empty() {
        return Ok(text);
    }

    let is_empty = match parse(&text)? {
        Some(root) => at(&root, key)?.is_some_and(|node| match &node.kind {
            Kind::Object(parts) | Kind::Array(parts) => {
                // A comment in it is of somebody.
                parts.is_empty() && text[node.span.start + 1..node.span.end - 1].trim().is_empty()
            }

            _ => false,
        }),

        None => false,
    };

    if is_empty { remove(&text, key, made - 1) } else { Ok(text) }
}

/// Goes to a key as far as it is there. `found` changes what stands there, or the rest is made around
/// `value`.
fn change(
    text: &str,
    key: &[String],
    value: &str,
    found: impl FnOnce(&str, &Node, &Style) -> Result<String, SharedError>,
) -> Result<Edited, SharedError> {
    let style = Style::of(text);

    let Some(root) = parse(text)? else {
        let whole = format!("{}{}", style.laid_out(&around(key, value), ""), style.line);

        // Nothing can stand behind a comment on its line.
        let is_open = !matches!(text.chars().next_back(), None | Some('\n' | '\u{feff}'));
        let gap = if is_open { style.line } else { "" };

        return Ok(Edited {
            text: format!("{text}{gap}{whole}"),
            made: key.len().saturating_sub(1),
        });
    };

    let mut node = &root;

    for (depth, name) in key.iter().enumerate() {
        let Kind::Object(entries) = &node.kind else {
            return Err(SharedError::NoTable(key[..depth].join(".")));
        };

        match entries.iter().find(|entry| entry.key == *name) {
            Some(entry) => node = &entry.value,

            None => {
                let entry = format!("{}: {}", quoted(name), around(&key[depth + 1..], value));

                return Ok(Edited {
                    text: insert(text, node, entries, &entry, &style),
                    made: key.len() - depth - 1,
                });
            }
        }
    }

    Ok(Edited { text: found(text, node, &style)?, made: 0 })
}

/// Objects that lead to a value.
fn around(key: &[String], value: &str) -> String {
    key.iter().rev().fold(value.to_owned(), |inside, name| {
        format!("{{\n  {}: {}\n}}", quoted(name), inside.replace('\n', "\n  "))
    })
}

fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// Adds a part behind the last one.
fn insert(text: &str, node: &Node, parts: &[Part], part: &str, style: &Style) -> String {
    let close = node.span.end - 1;
    let inside = &text[node.span.start + 1..close];
    let end = node.span.start + 1 + inside.trim_end().len();

    let Some(last) = parts.last() else {
        let outer = style.indent(text, node.span.start);
        let inner = format!("{outer}{}", style.step);
        let part = style.laid_out(part, &inner);
        let line = style.line;

        return format!("{}{line}{inner}{part}{line}{outer}{}", &text[..end], &text[close..]);
    };

    // Each on a line of its own, or all of them in one.
    let is_long = text[node.span.start..last.span.start].contains('\n');
    let inner = style.indent(text, last.span.start);
    let part = style.laid_out(part, &inner);

    let comma = if last.comma.is_some() { "" } else { "," };

    let gap = if is_long { format!("{}{inner}", style.line) } else { " ".to_owned() };

    let after = if last.comma.is_some() { "," } else { "" };

    // A comment to the end of a line would swallow what comes behind it.
    let gap = if !is_long && text[last.span.end..close].contains('\n') {
        format!("{}{inner}", style.line)
    } else {
        gap
    };

    let (value, rest) = (&text[..last.span.end], &text[last.span.end..end]);

    format!("{value}{comma}{rest}{gap}{part}{after}{}", &text[end..])
}

/// The text without one part, its comma, and its line when nothing else is on it.
fn without(text: &str, parts: &[Part], index: usize) -> String {
    let part = &parts[index];
    let is_blank = |c: char| c == ' ' || c == '\t';

    let (mut start, mut end) = (part.span.start, part.span.end);
    let mut before = text[..start].to_owned();

    match part.comma {
        // A comment can stand before the comma, and stays.
        Some(comma) if text[end..comma].trim().is_empty() => end = comma + 1,
        Some(comma) => return without_far_comma(text, start, end, comma),

        // Without this one, the comma before it would lead nowhere.
        None => {
            if let Some(comma) = index.checked_sub(1).and_then(|before| parts[before].comma) {
                before.remove(comma);
                start -= 1;
            }
        }
    }

    let after = &text[end..];
    let line = before.trim_end_matches(is_blank);
    let rest = after.trim_start_matches(is_blank);

    let is_alone = line.is_empty() || line.ends_with('\n');

    if is_alone && let Some(rest) = rest.strip_prefix("\r\n").or_else(|| rest.strip_prefix('\n')) {
        return format!("{line}{rest}");
    }

    debug_assert!(before.len() == start);

    // On one line, the space before the next one is enough.
    if part.comma.is_some() { format!("{before}{rest}") } else { format!("{line}{after}") }
}

fn without_far_comma(text: &str, start: usize, end: usize, comma: usize) -> String {
    format!("{}{}{}", &text[..start], &text[end..comma], &text[comma + 1..])
}

fn at<'n>(root: &'n Node, key: &[String]) -> Result<Option<&'n Node>, SharedError> {
    let mut node = root;

    for (depth, name) in key.iter().enumerate() {
        let Kind::Object(entries) = &node.kind else {
            return Err(SharedError::NoTable(key[..depth].join(".")));
        };

        match entries.iter().find(|entry| entry.key == *name) {
            Some(entry) => node = &entry.value,
            None => return Ok(None),
        }
    }

    Ok(Some(node))
}

fn tree(node: &Node, text: &str) -> Tree {
    match &node.kind {
        Kind::Text(text) => Tree::Text(text.clone()),
        Kind::Plain => Tree::Plain(text[node.span.clone()].to_owned()),

        Kind::Array(items) => {
            Tree::List(items.iter().map(|item| tree(&item.value, text)).collect())
        }

        Kind::Object(entries) => Tree::Map(
            entries.iter().map(|entry| (entry.key.clone(), tree(&entry.value, text))).collect(),
        ),
    }
}

/// How a file is laid out.
struct Style {
    line: &'static str,
    step: String,
}

impl Style {
    fn of(text: &str) -> Self {
        let line = if text.contains("\r\n") { "\r\n" } else { "\n" };

        let step = text.lines().find_map(|line| {
            let blank = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];

            (!blank.is_empty() && line[blank.len()..].starts_with('"')).then(|| blank.to_owned())
        });

        Self { line, step: step.filter(|step| step.len() <= 8).unwrap_or_else(|| "  ".to_owned()) }
    }

    /// What the line of a place begins with.
    fn indent(&self, text: &str, place: usize) -> String {
        let start = text[..place].rfind('\n').map_or(0, |end| end + 1);

        text[start..].chars().take_while(|c| matches!(c, ' ' | '\t')).collect()
    }

    /// A value as this file would have it. No line of it begins inside of a text.
    fn laid_out(&self, value: &str, indent: &str) -> String {
        let mut lines = value.split('\n');
        let mut whole = lines.next().unwrap_or_default().to_owned();

        for line in lines {
            let rest = line.trim_start_matches(' ');
            let steps = (line.len() - rest.len()) / 2;

            whole.push_str(self.line);
            whole.push_str(indent);
            whole.push_str(&self.step.repeat(steps));
            whole.push_str(rest);
        }

        whole
    }
}

/// Reads a whole file. One without anything in it has no value.
fn parse(text: &str) -> Result<Option<Node>, SharedError> {
    let start = if text.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };

    let mut parser = Parser { text, at: start };

    parser.skip()?;

    if parser.at == text.len() {
        return Ok(None);
    }

    let root = parser.value(DEEPEST)?;

    parser.skip()?;

    if parser.at < text.len() {
        return Err(parser.wrong("nothing can follow the value of the file"));
    }

    Ok(Some(root))
}

/// By its form alone, because a number can be larger than this machine can count.
fn is_number(text: &str) -> bool {
    let is_digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());

    let (number, exponent) = match text.split_once(['e', 'E']) {
        Some((number, exponent)) => (number, Some(exponent)),
        None => (text, None),
    };

    let number = number.strip_prefix('-').unwrap_or(number);

    let (whole, part) = match number.split_once('.') {
        Some((whole, part)) => (whole, Some(part)),
        None => (number, None),
    };

    is_digits(whole)
        && (whole == "0" || !whole.starts_with('0'))
        && part.is_none_or(is_digits)
        && exponent.is_none_or(|text| is_digits(text.strip_prefix(['+', '-']).unwrap_or(text)))
}

struct Parser<'t> {
    text: &'t str,
    at: usize,
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn next(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn wrong(&self, what: &'static str) -> SharedError {
        let before = &self.text[..self.at];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().unwrap_or_default().chars().count() + 1;

        SharedError::Broken { line, column, what: what.to_owned() }
    }

    /// Goes behind spaces and comments.
    fn skip(&mut self) -> Result<(), SharedError> {
        loop {
            let rest = self.rest();
            let blank = rest.len() - rest.trim_start_matches([' ', '\t', '\r', '\n']).len();

            self.at += blank;

            let rest = self.rest();

            if rest.starts_with("//") {
                self.at += rest.find('\n').unwrap_or(rest.len());
            } else if rest.starts_with("/*") {
                self.at +=
                    rest.find("*/").ok_or_else(|| self.wrong("this comment has no end"))? + 2;
            } else {
                return Ok(());
            }
        }
    }

    fn value(&mut self, deeper: usize) -> Result<Node, SharedError> {
        let Some(deeper) = deeper.checked_sub(1) else {
            return Err(self.wrong("too many values are inside of each other"));
        };

        let start = self.at;

        let kind = match self.next() {
            Some('{') => Kind::Object(self.parts('}', deeper)?),
            Some('[') => Kind::Array(self.parts(']', deeper)?),
            Some('"') => Kind::Text(self.string()?),

            _ => {
                let ends = |c: char| c.is_whitespace() || ",]}/".contains(c);
                let end = self.rest().find(ends).unwrap_or(self.rest().len());

                let plain = &self.rest()[..end];

                if !matches!(plain, "true" | "false" | "null") && !is_number(plain) {
                    return Err(self.wrong("a value has to be here"));
                }

                self.at += end;
                Kind::Plain
            }
        };

        Ok(Node { span: start..self.at, kind })
    }

    fn string(&mut self) -> Result<String, SharedError> {
        let mut is_escaped = false;

        let end = self.rest().char_indices().skip(1).find_map(|(index, c)| {
            let is_end = c == '"' && !is_escaped;

            is_escaped = c == '\\' && !is_escaped;
            is_end.then_some(index + 1)
        });

        let end = end.ok_or_else(|| self.wrong("this text has no end"))?;

        let text = serde_json::from_str(&self.rest()[..end])
            .map_err(|_| self.wrong("this text has a character that JSON does not allow"))?;

        self.at += end;

        Ok(text)
    }

    fn parts(&mut self, close: char, deeper: usize) -> Result<Vec<Part>, SharedError> {
        let mut parts: Vec<Part> = Vec::new();
        let mut keys = std::collections::HashSet::new();

        self.at += 1;

        loop {
            self.skip()?;

            if self.next() == Some(close) {
                self.at += 1;

                return Ok(parts);
            }

            if parts.last().is_some_and(|part| part.comma.is_none()) {
                return Err(self.wrong("a comma or the end has to be here"));
            }

            let start = self.at;
            let key = if close == '}' { self.key()? } else { String::new() };

            // Nobody could say which of them is meant.
            if close == '}' && !keys.insert(key.clone()) {
                self.at = start;

                return Err(self.wrong("this name is there twice"));
            }

            let value = self.value(deeper)?;
            let span = start..self.at;

            self.skip()?;

            let comma = (self.next() == Some(',')).then_some(self.at);

            self.at += usize::from(comma.is_some());
            parts.push(Part { key, span, value, comma });
        }
    }

    fn key(&mut self) -> Result<String, SharedError> {
        if self.next() != Some('"') {
            return Err(self.wrong("a name in quotes has to be here"));
        }

        let key = self.string()?;

        self.skip()?;

        if self.next() != Some(':') {
            return Err(self.wrong("a colon has to be here"));
        }

        self.at += 1;
        self.skip()?;

        Ok(key)
    }
}
