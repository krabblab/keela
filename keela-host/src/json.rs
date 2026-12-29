//! Changes one entry in a JSON file, and leaves every other byte of it as it is.
//!
//! Agents also read files with comments and with a comma after the last entry, so those are fine here.

use keela_target::record_in;

use crate::layout::{BLANKS, Kind, Node, Part, Style, at, insert, step, without};
use crate::shared::{SharedError, Tree};

/// More than what a plugin may propose, and far from the end of the stack.
const DEEPEST: usize = 128;

/// Reads the whole file. One without any value is an empty object.
pub(crate) fn tree(text: &str) -> Result<Tree, SharedError> {
    Ok(parse(text)?.map_or_else(|| Tree::Map(Vec::new()), |root| tree_of(&root, text)))
}

/// Puts a value at a key, which is written in JSON with two spaces for each step.
pub(crate) fn put(text: &str, key: &[String], value: &str) -> Result<String, SharedError> {
    change(text, key, value, |text, node, style| {
        let mut text = text.to_owned();
        let value = style.laid_out(value, &style.indent(&text, node.span.start));

        text.replace_range(node.span.clone(), &value);

        Ok(text)
    })
}

/// Adds an item at the end of the list at a key.
pub(crate) fn add(text: &str, key: &[String], value: &str) -> Result<String, SharedError> {
    let list = format!("[\n  {}\n]", value.replace('\n', "\n  "));

    change(text, key, &list, |text, node, style| match &node.kind {
        Kind::Array(items) => Ok(insert(text, node, items, value, style)),
        _ => Err(SharedError::NoList(key.join("."))),
    })
}

/// Takes away the entry at a key.
pub(crate) fn remove(text: &str, key: &[String]) -> Result<String, SharedError> {
    let (Some((_, above)), Some(root)) = (key.split_last(), parse(text)?) else {
        return Ok(text.to_owned());
    };

    let Some(node) = at(&root, above)? else { return Ok(text.to_owned()) };

    let Some(gone) = step(node, key, above.len())? else { return Ok(text.to_owned()) };

    let (Kind::Object(parts) | Kind::Array(parts)) = &node.kind else {
        return Ok(text.to_owned());
    };

    let index = parts.iter().position(|part| part.span == gone.span);

    Ok(index.map_or_else(|| text.to_owned(), |index| without(text, parts, index)))
}

/// Takes one item out of the list at a key.
pub(crate) fn take(text: &str, key: &[String], index: usize) -> Result<String, SharedError> {
    let Some(root) = parse(text)? else { return Ok(text.to_owned()) };

    match at(&root, key)? {
        Some(Node { kind: Kind::Array(items), .. }) if index < items.len() => {
            Ok(without(text, items, index))
        }

        _ => Ok(text.to_owned()),
    }
}

/// Whether the object or list at a key has nothing in it, also no comment.
pub(crate) fn is_bare(text: &str, key: &[String]) -> Result<bool, SharedError> {
    let Some(root) = parse(text)? else { return Ok(key.is_empty() && is_blank(text)) };

    let around = [&text[..root.span.start], &text[root.span.end..]];
    let is_alone = !key.is_empty() || around.into_iter().all(is_blank);

    Ok(is_alone && at(&root, key)?.is_some_and(|node| node.is_bare(text)))
}

fn is_blank(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').trim_matches(BLANKS).is_empty()
}

/// Goes to a key as far as it is there. `found` changes what stands there, or the rest is made around
/// `value`.
fn change(
    text: &str,
    key: &[String],
    value: &str,
    found: impl FnOnce(&str, &Node, &Style) -> Result<String, SharedError>,
) -> Result<String, SharedError> {
    let style = Style::of(text);

    let Some(root) = parse(text)? else {
        let whole = format!("{}{}", style.laid_out(&around(key, value), ""), style.line);

        // Nothing can stand behind a comment on its line.
        let is_open = !matches!(text.chars().next_back(), None | Some('\n' | '\u{feff}'));
        let gap = if is_open { style.line } else { "" };

        return Ok(format!("{text}{gap}{whole}"));
    };

    let mut node = &root;

    for (depth, name) in key.iter().enumerate() {
        if let Some(part) = step(node, key, depth)? {
            node = &part.value;
            continue;
        }

        let inside = around(&key[depth + 1..], value);

        let (parts, part) = match &node.kind {
            Kind::Object(entries) => (entries, format!("{}: {inside}", quoted(name))),
            Kind::Array(items) => (items, with_id(name, &inside)),
            Kind::Text(_) | Kind::Plain => continue,
        };

        return Ok(insert(text, node, parts, &part, &style));
    }

    found(text, node, &style)
}

/// Objects and lists that lead to a value.
fn around(key: &[String], value: &str) -> String {
    key.iter().rev().fold(value.to_owned(), |inside, name| {
        if record_in(name).is_some() {
            return format!("[\n  {}\n]", with_id(name, &inside).replace('\n', "\n  "));
        }

        format!("{{\n  {}: {}\n}}", quoted(name), inside.replace('\n', "\n  "))
    })
}

/// An object with fields as the record that a part of a key names.
fn with_id(name: &str, object: &str) -> String {
    let id = quoted(record_in(name).unwrap_or_default());

    object.replacen('{', &format!("{{\n  \"id\": {id},"), 1)
}

fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

fn tree_of(node: &Node, text: &str) -> Tree {
    match &node.kind {
        Kind::Text(text) => Tree::Text(text.clone()),
        Kind::Plain => Tree::Plain(short(&text[node.span.clone()]).to_owned()),

        Kind::Array(items) => {
            Tree::List(items.iter().map(|item| tree_of(&item.value, text)).collect())
        }

        Kind::Object(entries) => Tree::Map(
            entries.iter().map(|entry| (entry.key.clone(), tree_of(&entry.value, text))).collect(),
        ),
    }
}

/// Programs that write JSON do not keep the zeros at the end of 1.50.
fn short(number: &str) -> &str {
    if number.contains('.') && !number.contains(['e', 'E']) {
        number.trim_end_matches('0').trim_end_matches('.')
    } else {
        number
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
        SharedError::broken(self.text, self.at, what)
    }

    /// Goes behind spaces and comments.
    fn skip(&mut self) -> Result<(), SharedError> {
        loop {
            let rest = self.rest();
            let blank = rest.len() - rest.trim_start_matches(BLANKS).len();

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
