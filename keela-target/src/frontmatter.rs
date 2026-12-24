//! The fields at the top of a Markdown file, between two lines of `---`.
//!
//! They are YAML. This reads the part of it that people use there, and refuses everything else, so
//! nothing is ever taken for something that it is not.

use std::collections::HashSet;

use crate::names::is_hidden;
use crate::setup::Value;

/// How far lists and maps can be inside of each other. Hooks need six.
const DEEPEST: usize = 20;

const MARK: &str = "---";

const LONE_RETURN: &str = "has a carriage return alone. End each line with a line feed";

/// What helps with a text that YAML could take for something else.
const FIX: &str = "Put the text in quotes, all in one line, or begin it with `|`";

/// More fields than any file needs. Each one that nobody knows is named in the answer.
const MOST_FIELDS: usize = 1_000;

/// Plain words that some versions of YAML take for something else than a text.
const WORDS: [&str; 9] = ["true", "false", "yes", "no", "on", "off", "y", "n", "null"];

#[derive(Debug, Default)]
pub struct Document {
    pub fields: Vec<(String, Value)>,
    pub body: String,
}

/// Reads a file. One that does not begin with `---` has no fields.
///
/// `hints` are the fields at the top whose text can look like a list and more, as in `[file] [format]`.
///
/// # Errors
///
/// Fails with the line of what could mean something else than it seems to.
pub fn read(text: &str, hints: &[&str]) -> Result<Document, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n");

    if text.starts_with("---\r") {
        return Err(format!("line 1 {LONE_RETURN}"));
    }

    let Some((first, rest)) = text.split_once('\n').filter(|(first, _)| first.trim_end() == MARK)
    else {
        return Ok(Document { fields: Vec::new(), body: text });
    };

    let mut size = first.len() + 1;
    let mut lines = Vec::new();

    for line in rest.split('\n') {
        size += line.len() + 1;

        if line.trim_end() == MARK {
            let mut reader = Reader { lines, hints, at: 0, count: 0 };
            let fields = reader.fields()?;
            let body = text.get(size..).unwrap_or_default().to_owned();

            return Ok(Document { fields, body });
        }

        // YAML takes it for the end of a line, so a field behind it would vanish in a text.
        if line.contains('\r') {
            return Err(format!("line {} {LONE_RETURN}", lines.len() + 2));
        }

        lines.push(line.to_owned());
    }

    Err("the fields at the top have no `---` at their end".to_owned())
}

/// Writes a file that says the same when it is read.
pub fn write(fields: &[(String, Value)], body: &str) -> String {
    let mut text = format!("{MARK}\n");

    for (name, value) in fields {
        entry(&mut text, name, value, 0);
    }

    text.push_str(MARK);
    text.push('\n');

    let body = body.trim_matches('\n');

    if !body.is_empty() {
        text.push('\n');
        text.push_str(body);
        text.push('\n');
    }

    text
}

fn entry(text: &mut String, name: &str, value: &Value, indent: usize) {
    text.push_str(&" ".repeat(indent));
    text.push_str(name);
    text.push(':');

    match value {
        Value::List(items) if !items.is_empty() => {
            text.push('\n');

            for item in items {
                self::item(text, item, indent + 2);
            }
        }

        Value::Map(entries) if !entries.is_empty() => {
            text.push('\n');

            for (name, value) in entries {
                entry(text, name, value, indent + 2);
            }
        }

        value => {
            text.push(' ');
            text.push_str(&scalar(value));
            text.push('\n');
        }
    }
}

fn item(text: &mut String, value: &Value, indent: usize) {
    let mut inner = String::new();

    match value {
        Value::Map(entries) if !entries.is_empty() => {
            for (name, value) in entries {
                entry(&mut inner, name, value, indent + 2);
            }
        }

        value => {
            inner = format!("{}{}\n", " ".repeat(indent + 2), scalar(value));
        }
    }

    // The first line of what is inside begins behind the dash.
    text.push_str(&" ".repeat(indent));
    text.push_str("- ");
    text.push_str(inner.trim_start_matches(' '));
}

fn scalar(value: &Value) -> String {
    match value {
        Value::Bool(yes) => yes.to_string(),
        Value::Int(number) => number.to_string(),
        Value::Decimal(digits) => digits.clone(),
        Value::Text(text) if is_plain(text) => text.clone(),
        Value::Text(text) => quoted(text),
        Value::Map(_) => "{}".to_owned(),
        _ => "[]".to_owned(),
    }
}

/// Whether a text means itself without quotes, in every version of YAML.
fn is_plain(text: &str) -> bool {
    let is_easy = |letter: char| letter.is_ascii_alphanumeric() || " _-./,()*$=+;".contains(letter);

    text.starts_with(|first: char| first.is_ascii_alphabetic())
        && !text.ends_with(' ')
        && text.chars().all(is_easy)
        && !WORDS.contains(&text.to_ascii_lowercase().as_str())
}

fn quoted(text: &str) -> String {
    let mut shown = String::from("\"");

    for letter in text.chars() {
        match letter {
            '\n' => shown.push_str("\\n"),
            '\t' => shown.push_str("\\t"),
            '"' | '\\' => shown.extend(['\\', letter]),
            letter if is_hidden(letter) => shown.push_str(&format!("\\U{:08x}", u32::from(letter))),
            letter => shown.push(letter),
        }
    }

    shown.push('"');
    shown
}

struct Reader<'h> {
    lines: Vec<String>,
    hints: &'h [&'h str],
    at: usize,
    /// How many fields there were until now, also inside of others.
    count: usize,
}

impl Reader<'_> {
    fn fields(&mut self) -> Result<Vec<(String, Value)>, String> {
        let Some(indent) = self.next()? else {
            return Ok(Vec::new());
        };

        let fields = self.map(indent, DEEPEST, true)?;

        if self.next()?.is_some() { Err(self.wrong("is not where it belongs")) } else { Ok(fields) }
    }

    /// What nobody could read, without the text of it: that is from the file of a person.
    fn wrong(&self, what: &str) -> String {
        // The first line of the file has the mark.
        format!("line {} {what}", self.at + 2)
    }

    /// Goes to the next line that says something, and gives how far it is indented.
    fn next(&mut self) -> Result<Option<usize>, String> {
        while let Some(line) = self.lines.get(self.at) {
            let text = line.trim_start_matches(' ');

            if text.starts_with('\t') {
                return Err(self.wrong("is indented with a tab"));
            }

            if !text.trim_end().is_empty() && !text.starts_with('#') {
                return Ok(Some(line.len() - text.len()));
            }

            self.at += 1;
        }

        Ok(None)
    }

    fn line(&self) -> &str {
        self.lines[self.at].trim()
    }

    /// The value that begins in the next line that says something. `outer` is how far that is indented which
    /// it belongs to.
    fn node(&mut self, indent: usize, outer: usize, deeper: usize) -> Result<Value, String> {
        let deeper = deeper.checked_sub(1).ok_or_else(|| self.wrong("is too deep inside"))?;

        if is_item(self.line()) {
            return self.list(indent, deeper).map(Value::List);
        }

        if key(self.line()).is_some() {
            return self.map(indent, deeper, false).map(Value::Map);
        }

        let text = self.line().to_owned();

        self.at += 1;
        self.scalar(&text, outer).map(|value| value.unwrap_or(Value::Text(String::new())))
    }

    fn map(
        &mut self,
        indent: usize,
        deeper: usize,
        is_top: bool,
    ) -> Result<Vec<(String, Value)>, String> {
        let mut entries: Vec<(String, Value)> = Vec::new();
        let mut names = HashSet::new();

        while let Some(found) = self.next()? {
            if found < indent {
                break;
            }

            // A list can stand as far left as the name that it belongs to, and was read with it.
            let (name, rest) = key(self.line())
                .filter(|_| found == indent)
                .map(|(name, rest)| (name.to_owned(), rest.to_owned()))
                .ok_or_else(|| self.wrong("is no field that Keela can read"))?;

            self.count += 1;

            if self.count > MOST_FIELDS {
                return Err(format!("it has more than {MOST_FIELDS} fields"));
            }

            if !names.insert(name.clone()) {
                return Err(self.wrong("has a field that is there already"));
            }

            self.at += 1;

            let value = if rest.is_empty() {
                match self.next()? {
                    Some(inner) if inner > indent => Some(self.node(inner, indent, deeper)?),

                    Some(inner) if inner == indent && is_item(self.line()) => {
                        Some(self.node(inner, indent, deeper)?)
                    }

                    _ => None,
                }
            } else if is_top && self.hints.contains(&name.as_str()) && rest.starts_with('[') {
                Some(Value::Text(without_comment(&rest).to_owned()))
            } else if is_top && self.is_sentence(&rest, indent) {
                Some(Value::Text(rest))
            } else {
                self.scalar(&rest, indent)?
            };

            // A field without a value says nothing.
            entries.extend(value.map(|value| (name, value)));
        }

        Ok(entries)
    }

    /// Whether a value is a text with a colon in it, all in one line. YAML has no such text, but many
    /// descriptions have one, and here it cannot be anything else.
    fn is_sentence(&self, text: &str, indent: usize) -> bool {
        let goes_on = self.lines.get(self.at).is_some_and(|line| {
            let next = line.trim_start_matches(' ');

            !next.trim_end().is_empty() && line.len() - next.len() > indent
        });

        text.starts_with(char::is_alphanumeric)
            && (text.contains(": ") || text.ends_with(':'))
            && !text.contains(" #")
            && !goes_on
    }

    fn list(&mut self, indent: usize, deeper: usize) -> Result<Vec<Value>, String> {
        let mut items = Vec::new();

        while let Some(found) = self.next()? {
            if found < indent || found == indent && !is_item(self.line()) {
                break;
            }

            if found > indent {
                return Err(self.wrong("is indented too far"));
            }

            let line = &mut self.lines[self.at];
            let rest = line[indent + 1..].trim_start_matches(' ');

            if without_comment(rest).is_empty() {
                return Err(self.wrong("has an item with nothing in it"));
            }

            // What is behind the dash is a value by itself, which can go on in the next lines.
            let inner = line.len() - rest.len();

            line.replace_range(indent..=indent, " ");
            items.push(self.node(inner, indent, deeper)?);
        }

        Ok(items)
    }

    /// A value in one line, or a text that goes on in the lines below, which are indented further.
    fn scalar(&mut self, text: &str, indent: usize) -> Result<Option<Value>, String> {
        // The line of the value is behind already.
        let wrong = |reader: &Self, what: &str| Err(format!("line {} {what}", reader.at + 1));

        match text.chars().next() {
            Some('|' | '>') => return self.long(text, indent).map(|text| Some(Value::Text(text))),

            Some('"' | '\'') => {
                return match quote(text).filter(|(_, rest)| is_end(rest)) {
                    Some((text, _)) => Ok(Some(Value::Text(text))),
                    None => wrong(self, &format!("has a quote that Keela cannot read. {FIX}")),
                };
            }

            Some('[') => {
                return match flow(text) {
                    Some(items) => Ok(Some(Value::List(items))),
                    None => wrong(self, "has a list that Keela cannot read"),
                };
            }

            Some('{') if without_comment(text) == "{}" => return Ok(Some(Value::Map(Vec::new()))),

            Some('{') => {
                return wrong(self, "has a map in one line. Write it over several lines");
            }

            Some('}' | ']' | ',' | '&' | '*' | '!' | '%' | '@' | '`') => {
                return wrong(
                    self,
                    &format!("begins with a sign that means something else in YAML. {FIX}"),
                );
            }

            _ => {}
        }

        let mut whole = without_comment(text).to_owned();
        let has_comment = whole.len() < text.len();

        // A comment ends a text, so nothing below belongs to it.
        while let Some(line) = self.lines.get(self.at).filter(|_| !has_comment) {
            let next = line.trim_start_matches(' ');

            if next.trim_end().is_empty() || line.len() - next.len() <= indent {
                break;
            }

            if next.starts_with(['#', '\t']) || next.contains(" #") {
                return Err(self.wrong(&format!("has a comment inside of a text. {FIX}")));
            }

            whole.push(' ');
            whole.push_str(next.trim_end());
            self.at += 1;
        }

        if whole.contains(": ") || whole.ends_with(':') || whole.starts_with("? ") {
            return wrong(self, &format!("has a colon in a text without quotes. {FIX}"));
        }

        Ok(plain(whole))
    }

    /// A text behind `|` or `>`, which is all that is indented further.
    fn long(&mut self, header: &str, indent: usize) -> Result<String, String> {
        let is_folded = header.starts_with('>');

        let is_short = match without_comment(&header[1..]) {
            "" => false,
            "-" => true,
            _ => return Err(format!("line {} has a mark that Keela cannot read", self.at + 1)),
        };

        let mut inner = None;
        let mut lines: Vec<&str> = Vec::new();

        while let Some(line) = self.lines.get(self.at) {
            let text = line.trim_start_matches(' ');
            let found = line.len() - text.len();

            if text.is_empty() {
                lines.push("");
            } else if found <= indent {
                break;
            } else {
                let inner = *inner.get_or_insert(found);

                if found < inner || is_folded && found > inner || text.starts_with('\t') {
                    return Err(self.wrong("is indented in a way that Keela cannot read"));
                }

                lines.push(&line[inner..]);
            }

            self.at += 1;
        }

        while lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }

        let mut text = if is_folded { folded(&lines) } else { lines.join("\n") };

        if !is_short && !text.is_empty() {
            text.push('\n');
        }

        Ok(text)
    }
}

/// Puts lines together with spaces. An empty one stands for the end of a line.
fn folded(lines: &[&str]) -> String {
    let mut text = String::new();

    for (index, line) in lines.iter().enumerate() {
        if line.is_empty() {
            text.push('\n');
        } else {
            if index > 0 && !lines[index - 1].is_empty() {
                text.push(' ');
            }

            text.push_str(line);
        }
    }

    text
}

fn is_item(line: &str) -> bool {
    line == "-" || line.starts_with("- ")
}

/// The name of a field, and what is behind it.
fn key(line: &str) -> Option<(&str, &str)> {
    let end =
        line.find(|letter: char| !letter.is_ascii_alphanumeric() && !"_-.".contains(letter))?;

    let (name, rest) = line.split_at(end);
    let rest = rest.strip_prefix(':')?;

    if name.is_empty() || name.starts_with('-') || !rest.is_empty() && !rest.starts_with(' ') {
        return None;
    }

    let rest = rest.trim();

    Some((name, if rest.starts_with('#') { "" } else { rest }))
}

fn without_comment(text: &str) -> &str {
    let text = if text.starts_with('#') { "" } else { text };

    text.split_once(" #").map_or(text, |(text, _)| text).trim_end()
}

fn is_end(rest: &str) -> bool {
    rest.trim().is_empty() || rest.starts_with(' ') && rest.trim_start().starts_with('#')
}

/// A value without quotes. Nothing comes back for one that stands for no value.
fn plain(text: String) -> Option<Value> {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(&text);
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());

    Some(match text.as_str() {
        "" | "~" | "null" | "Null" | "NULL" => return None,
        "true" | "True" | "TRUE" => Value::Bool(true),
        "false" | "False" | "FALSE" => Value::Bool(false),

        _ if is_number(digits) => match text.parse() {
            Ok(number) => Value::Int(number),
            Err(_) => Value::Text(text),
        },

        _ if digits.split_once('.').is_some_and(|(a, b)| is_number(a) && is_number(b)) => {
            Value::Decimal(text)
        }

        _ => Value::Text(text),
    })
}

/// A text in quotes, and what is behind it.
fn quote(text: &str) -> Option<(String, &str)> {
    let mark = text.chars().next()?;

    let mut inner = String::new();
    let mut letters = text.char_indices().skip(1).peekable();

    while let Some((at, letter)) = letters.next() {
        match letter {
            '\'' if mark == '\'' && letters.peek().is_some_and(|(_, next)| *next == '\'') => {
                letters.next();
                inner.push('\'');
            }

            letter if letter == mark => return Some((inner, &text[at + mark.len_utf8()..])),

            '\\' if mark == '"' => {
                let (_, sign) = letters.next()?;

                let digits = match sign {
                    'n' => {
                        inner.push('\n');
                        continue;
                    }

                    't' => {
                        inner.push('\t');
                        continue;
                    }

                    'r' => {
                        inner.push('\r');
                        continue;
                    }

                    '"' | '\\' | '/' | ' ' => {
                        inner.push(sign);
                        continue;
                    }

                    'x' => 2,
                    'u' => 4,
                    'U' => 8,
                    _ => return None,
                };

                let mut number = 0;

                for _ in 0..digits {
                    number = number * 16 + letters.next()?.1.to_digit(16)?;
                }

                inner.push(char::from_u32(number)?);
            }

            letter => inner.push(letter),
        }
    }

    None
}

/// A list in one line, as in `[Read, "Grep"]`.
fn flow(text: &str) -> Option<Vec<Value>> {
    let mut items = Vec::new();
    let mut rest = text.strip_prefix('[')?.trim_start();

    loop {
        if let Some(after) = rest.strip_prefix(']') {
            return is_end(after).then_some(items);
        }

        let (item, after) = if rest.starts_with(['"', '\'']) {
            let (item, after) = quote(rest)?;

            (Value::Text(item), after)
        } else {
            let (item, after) = rest.split_at(rest.find([',', ']'])?);
            let is_odd = item.starts_with(['[', '{', '&', '*', '!', '|', '>', '%', '@', '`', '#']);

            if is_odd
                || item.contains(['[', '{', '}', '"', '\''])
                || item.contains(": ")
                || item.contains(" #")
            {
                return None;
            }

            (plain(item.trim_end().to_owned())?, after)
        };

        items.push(item);
        rest = after.trim_start();

        match rest.strip_prefix(',') {
            Some(after) => rest = after.trim_start(),

            None if rest.starts_with(']') => {}
            None => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(text: &str) -> Result<String, String> {
        let document = read(&format!("---\n{text}\n---\nBody\n"), &["argument-hint"])?;

        assert_eq!(document.body, "Body\n");

        Ok(serde_json::to_string(&Value::Map(document.fields)).unwrap())
    }

    fn json(text: &str) -> String {
        let value = serde_json::from_str(text).unwrap();

        serde_json::to_string(&crate::values::from_json(&value).unwrap()).unwrap()
    }

    #[test]
    fn what_people_write_there_is_read() {
        for (text, wanted) in [
            ("", "{}"),
            ("a: Read, Grep  # why\n# all\nb: 3", r#"{"a":"Read, Grep","b":3}"#),
            ("a: yes\nb: true\nc: 1.5\nd: '1'\ne:", r#"{"a":"yes","b":true,"c":1.5,"d":"1"}"#),
            ("a: \"x: \\\"y\\\" \\u00e9\"\nb: 'it''s'", r#"{"a":"x: \"y\" é","b":"it's"}"#),
            ("a: [Read, \"G,rep\", 'x']", r#"{"a":["Read","G,rep","x"]}"#),
            ("a:\n- x\n- y\nb: z", r#"{"a":["x","y"],"b":"z"}"#),
            ("a:\n  - x: 1\n    y: 2\n  - z", r#"{"a":[{"x":1,"y":2},"z"]}"#),
            ("a: one\n  two\nb: x", r#"{"a":"one two","b":"x"}"#),
            ("a: |\n  one\n    two\n\n  three\nb: x", r#"{"a":"one\n  two\n\nthree\n","b":"x"}"#),
            ("a:\n  - x\n    - y", r#"{"a":["x - y"]}"#),
            ("a: >-\n  one\n  two\n\n  three\n", r#"{"a":"one two\nthree"}"#),
            ("a: Reviews code: use it, e.g.: now", r#"{"a":"Reviews code: use it, e.g.: now"}"#),
            ("a: Do this:\nb: 1", r#"{"a":"Do this:","b":1}"#),
            ("argument-hint: [file] [format]  # why", r#"{"argument-hint":"[file] [format]"}"#),
            ("argument-hint: [a, b]", r#"{"argument-hint":"[a, b]"}"#),
            ("a: http://x.com/#y\nb: {}", r#"{"a":"http://x.com/#y","b":{}}"#),
        ] {
            assert_eq!(fields(text).unwrap(), json(wanted), "{text}");
        }
    }

    #[test]
    fn what_could_mean_something_else_is_refused() {
        for (text, wanted) in [
            (
                "a:\n  b: Use this: now",
                "line 3 has a colon in a text without quotes. Put the text in quotes, all in one line, or begin it with `|`",
            ),
            (
                "a: Use: this # now",
                "line 2 has a colon in a text without quotes. Put the text in quotes, all in one line, or begin it with `|`",
            ),
            (
                "a: one: two\n  three",
                "line 3 has a colon in a text without quotes. Put the text in quotes, all in one line, or begin it with `|`",
            ),
            (
                "a: &x y",
                "line 2 begins with a sign that means something else in YAML. Put the text in quotes, all in one line, or begin it with `|`",
            ),
            ("a: {b: c}", "line 2 has a map in one line. Write it over several lines"),
            ("a: 1\na: 2", "line 3 has a field that is there already"),
            (
                "a: \"x",
                "line 2 has a quote that Keela cannot read. Put the text in quotes, all in one line, or begin it with `|`",
            ),
            ("a: [x, [y]]", "line 2 has a list that Keela cannot read"),
            ("a: [x] y", "line 2 has a list that Keela cannot read"),
            ("\ta: 1", "line 2 is indented with a tab"),
            ("a: |2\n  x", "line 2 has a mark that Keela cannot read"),
            ("some words", "line 2 is no field that Keela can read"),
            (
                "a: 1\n  b: 2",
                "line 3 has a colon in a text without quotes. Put the text in quotes, all in one line, or begin it with `|`",
            ),
            ("a: 1 # why\n  b", "line 3 is no field that Keela can read"),
            (
                "a: 1\n  b # why",
                "line 3 has a comment inside of a text. Put the text in quotes, all in one line, or begin it with `|`",
            ),
        ] {
            assert_eq!(fields(text).unwrap_err(), wanted, "{text}");
        }

        assert_eq!(
            read("---\na: 1\n", &[]).unwrap_err(),
            "the fields at the top have no `---` at their end"
        );

        let deep = format!("a:\n  {}x", "- ".repeat(100_000));

        assert_eq!(fields(&deep).unwrap_err(), "line 3 is too deep inside");
    }

    #[test]
    fn everything_that_is_written_is_read_as_it_was() {
        let texts = [
            "plain",
            "with: colon",
            " space ",
            "",
            "true",
            "No",
            "12",
            "- x",
            "#x",
            "a\nb",
            "\u{85}\u{7}x",
            "é \u{1f600}",
            "\"\\",
            "@x",
            "Read, Grep",
            "null",
            "x #y",
            "'",
            "a\tb\r",
        ];

        for text in texts {
            let value = Value::Text(text.to_owned());

            let fields = vec![
                ("one".to_owned(), value.clone()),
                ("list".to_owned(), Value::List(vec![value.clone(), Value::Int(-3)])),
                ("no-items".to_owned(), Value::List(Vec::new())),
                (
                    "map".to_owned(),
                    Value::Map(vec![(
                        "Inner".to_owned(),
                        Value::List(vec![Value::Map(vec![
                            ("a".to_owned(), value.clone()),
                            (
                                "b".to_owned(),
                                Value::List(vec![Value::Map(vec![("c".to_owned(), value)])]),
                            ),
                            ("d".to_owned(), Value::Bool(true)),
                        ])]),
                    )]),
                ),
            ];

            let written = write(&fields, "\nBody\n\n");
            let document = read(&written, &[]).unwrap_or_else(|why| panic!("{why}: {written}"));

            assert_eq!(document.fields, fields, "{written}");
            assert_eq!(document.body, "\nBody\n");
        }
    }

    #[test]
    fn a_file_without_fields_is_all_text() {
        for text in ["Hello\n---\n", " ---\na: 1\n---\n", ""] {
            let document = read(text, &[]).unwrap();

            assert_eq!(document.fields, []);
            assert_eq!(document.body, text);
        }
    }

    /// The answer names each field that nobody knows, and has to stay small enough to be read.
    #[test]
    fn a_file_with_too_many_fields_is_refused() {
        let file = |count: usize| {
            let many: String = (0..count).map(|number| format!("k{number}: 1\n")).collect();

            read(&format!("---\n{many}---\n"), &[]).map(|document| document.fields.len())
        };

        assert_eq!(file(1_000).unwrap(), 1_000);
        assert_eq!(file(90_000).unwrap_err(), "it has more than 1000 fields");
    }

    #[test]
    fn a_carriage_return_alone_hides_no_field() {
        let wanted = "has a carriage return alone. End each line with a line feed";

        assert_eq!(
            fields("description: Use when: x\rdisallowed-tools: Bash").unwrap_err(),
            format!("line 2 {wanted}")
        );

        assert_eq!(read("---\ra: 1\r---\rx", &[]).unwrap_err(), format!("line 1 {wanted}"));
        assert_eq!(read("---\r\na: 1\r\n---\r\nx", &[]).unwrap().body, "x");
    }
}
