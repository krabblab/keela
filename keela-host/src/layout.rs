//! The places of values in a file, and changes that keep everything around them.

use std::ops::Range;

use keela_target::record_in;

use crate::shared::SharedError;

/// What means nothing between two values. Other spaces are only in texts and comments.
pub(crate) const BLANKS: [char; 4] = [' ', '\t', '\r', '\n'];

pub(crate) struct Node {
    pub(crate) span: Range<usize>,
    pub(crate) kind: Kind,
}

impl Node {
    /// Whether it is an object or a list without anything in it, also without a comment.
    pub(crate) fn is_bare(&self, text: &str) -> bool {
        match &self.kind {
            Kind::Object(parts) | Kind::Array(parts) => {
                let inside = &text[self.span.start + 1..self.span.end - 1];

                parts.is_empty() && inside.trim_matches(BLANKS).is_empty()
            }

            Kind::Text(_) | Kind::Plain => false,
        }
    }

    fn is_record(&self, id: &str) -> bool {
        let is_id = |part: &Part| {
            part.key == "id" && matches!(&part.value.kind, Kind::Text(text) if text == id)
        };

        matches!(&self.kind, Kind::Object(entries) if entries.iter().any(is_id))
    }
}

pub(crate) enum Kind {
    Object(Vec<Part>),
    Array(Vec<Part>),
    Text(String),
    /// A number, `true`, `false`, or `null`, which stands in the text as it is.
    Plain,
}

/// An entry of an object, or an item of a list.
pub(crate) struct Part {
    /// Empty for an item.
    pub(crate) key: String,
    /// From the key to the end of the value.
    pub(crate) span: Range<usize>,
    pub(crate) value: Node,
    /// Where the comma behind it is.
    pub(crate) comma: Option<usize>,
}

/// Adds a part behind the last one.
pub(crate) fn insert(text: &str, node: &Node, parts: &[Part], part: &str, style: &Style) -> String {
    let close = node.span.end - 1;
    let inside = &text[node.span.start + 1..close];
    let mut end = node.span.start + 1 + inside.trim_end_matches(BLANKS).len();

    let behind = parts.last().map_or(node.span.start + 1, |last| last.span.end);

    // Spaces at the end of a comment are of the comment.
    if end > behind {
        end += text[end..close].find(|c| c != ' ' && c != '\t').unwrap_or(0);
    }

    let Some(last) = parts.last() else {
        if style.is_short && !inside.contains('\n') {
            return format!("{}{part}{}", &text[..end], &text[close..]);
        }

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
pub(crate) fn without(text: &str, parts: &[Part], index: usize) -> String {
    let part = &parts[index];
    let is_space = |c: char| c == ' ' || c == '\t';
    let is_blank = |text: &str| text.trim_matches(BLANKS).is_empty();

    let is_last = index + 1 == parts.len();
    let above = index.checked_sub(1).and_then(|above| parts[above].comma);

    // A comment can stand before the comma, and stays.
    let (end, comment) = match part.comma {
        Some(comma) if is_blank(&text[part.span.end..comma]) => (comma + 1, ""),
        Some(comma) => (comma + 1, &text[part.span.end..comma]),
        None => (part.span.end, ""),
    };

    let mut before = text[..part.span.start].to_owned();
    let after = format!("{comment}{}", &text[end..]);
    let rest = after.trim_start_matches(is_space);

    if is_last && let Some(above) = above {
        let is_kept = usize::from(part.comma.is_some());

        // Without a comment before or behind it, everything up to the one before goes away.
        if is_blank(&text[above + 1..part.span.start]) && !rest.starts_with(['/', '#']) {
            return format!("{}{after}", &text[..above + is_kept]);
        }

        // That comma would lead nowhere now.
        if part.comma.is_none() {
            before.remove(above);
        }
    }

    let line = before.trim_end_matches(is_space);
    let next = rest.strip_prefix("\r\n").or_else(|| rest.strip_prefix('\n'));

    match next {
        Some(next) if line.is_empty() || line.ends_with('\n') => {
            // The last one came with the end of the line before it, and the two can be different.
            match line.strip_suffix("\r\n").or_else(|| line.strip_suffix('\n')) {
                Some(line) if is_last => format!("{line}{rest}"),
                _ => format!("{line}{next}"),
            }
        }

        // On one line, the space before the next one is enough.
        _ if part.comma.is_some() && comment.is_empty() => format!("{before}{rest}"),
        _ => format!("{line}{after}"),
    }
}

pub(crate) fn at<'n>(root: &'n Node, key: &[String]) -> Result<Option<&'n Node>, SharedError> {
    let mut node = root;

    for depth in 0..key.len() {
        match step(node, key, depth)? {
            Some(part) => node = &part.value,
            None => return Ok(None),
        }
    }

    Ok(Some(node))
}

/// The part that one name of a key leads to: an entry of an object, or the record with an id in a list.
pub(crate) fn step<'n>(
    node: &'n Node,
    key: &[String],
    depth: usize,
) -> Result<Option<&'n Part>, SharedError> {
    let name = &key[depth];

    match (&node.kind, record_in(name)) {
        (Kind::Object(entries), None) => Ok(entries.iter().find(|entry| entry.key == *name)),

        (Kind::Array(items), Some(id)) => {
            let mut records = items.iter().filter(|item| item.value.is_record(id));
            let record = records.next();

            // Nobody could say which of them is meant.
            if records.next().is_some() {
                return Err(SharedError::Twice(id.to_owned()));
            }

            Ok(record)
        }

        (_, Some(_)) => Err(SharedError::NoList(key[..depth].join("."))),
        _ => Err(SharedError::NoTable(key[..depth].join("."))),
    }
}

/// How a file is laid out.
pub(crate) struct Style {
    pub(crate) line: &'static str,
    pub(crate) step: String,
    /// Whether the first value goes on the line of its list, as in TOML.
    pub(crate) is_short: bool,
}

impl Style {
    pub(crate) fn of(text: &str) -> Self {
        let line = if text.contains("\r\n") { "\r\n" } else { "\n" };

        let step = text.lines().find_map(|line| {
            let blank = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];

            (!blank.is_empty() && line[blank.len()..].starts_with('"')).then(|| blank.to_owned())
        });

        Self {
            line,
            step: step.filter(|step| step.len() <= 8).unwrap_or_else(|| "  ".to_owned()),
            is_short: false,
        }
    }

    /// What the line of a place begins with.
    pub(crate) fn indent(&self, text: &str, place: usize) -> String {
        let start = text[..place].rfind('\n').map_or(0, |end| end + 1);

        text[start..].chars().take_while(|c| matches!(c, ' ' | '\t')).collect()
    }

    /// A value as this file would have it. No line of it begins inside of a text.
    pub(crate) fn laid_out(&self, value: &str, indent: &str) -> String {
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
